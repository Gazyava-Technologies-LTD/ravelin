//! Saved presets: Ravelin's own text files, and the ones Peace left behind.
use crate::{
    apo::{self, Chain},
    eq::{sections, slope_q, Band, Kind},
};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub path: PathBuf,
    pub peace: bool,
}
fn folder(dir: &Path) -> PathBuf {
    dir.join("Ravelin")
}
pub fn list(dir: &Path) -> Vec<Preset> {
    let read = |dir: PathBuf, ext: &str, peace| {
        let mut v: Vec<_> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)))
            .filter_map(|path| {
                let name = path.file_stem()?.to_str()?.to_owned();
                Some(Preset { name, path, peace })
            })
            .collect();
        v.sort_by_key(|p| p.name.to_lowercase());
        v
    };
    let mut all = read(folder(dir), "txt", false);
    all.extend(read(dir.into(), "peace", true));
    all
}
/// Loads a preset, with a note for anything in it that could not be carried over.
pub fn load(path: &Path) -> io::Result<(Chain, Option<String>)> {
    let text = apo::read(path)?;
    let is_peace = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("peace"));
    if is_peace {
        return Ok(read_peace(&text));
    }
    let mut chains = apo::parse(&text);
    let more = chains.len() > 1;
    let chain = if chains.is_empty() {
        Chain::new("all")
    } else {
        chains.remove(0)
    };
    let note = more.then(|| "Only the first device in the file was used".into());
    Ok((chain, note))
}
/// Checks a name that is about to become a file name.
pub fn valid(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or_default().to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str())
        || (base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")));
    !name.trim().is_empty()
        && name == name.trim()
        && name.len() <= 80
        && !name.ends_with('.')
        && !device
        && !name.contains(|c: char| c.is_control() || "<>:\"/\\|?*".contains(c))
}
pub fn path(dir: &Path, name: &str) -> PathBuf {
    folder(dir).join(format!("{name}.txt"))
}
pub fn save(dir: &Path, name: &str, chain: &Chain) -> io::Result<()> {
    fs::create_dir_all(folder(dir))?;
    apo::save(&path(dir, name), chain.body().as_bytes())
}

/// Reads a `.peace` file, which stores each slider by number in INI sections.
fn read_peace(text: &str) -> (Chain, Option<String>) {
    let mut ini: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut section = String::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.into()
        } else if let Some((k, v)) = line.split_once('=') {
            ini.entry(section.clone())
                .or_default()
                .insert(k.trim().into(), v.trim().into());
        }
    }
    let text = |s: &str, k: &str| ini.get(s).and_then(|m| m.get(k)).map(String::as_str);
    let value = |s: &str, k: &str| text(s, k).and_then(|v| v.replace(',', ".").parse::<f64>().ok());
    let mut chain = Chain::new("all");
    let mut skipped = vec![];
    let mut add_note = |s: &str| {
        if !skipped.iter().any(|x| x == s) {
            skipped.push(s.to_owned())
        }
    };
    if text("General", "Routing").is_some_and(|r| !r.is_empty()) {
        add_note("channel routing")
    }
    for speaker in 0..16 {
        let n = if speaker == 0 {
            String::new()
        } else {
            speaker.to_string()
        };
        let mut bands: Vec<Band> = vec![];
        let mut highest = 0.;
        for i in 1..=100 {
            let Some(freq) = value(&format!("Frequencies{n}"), &format!("Frequency{i}")) else {
                continue;
            };
            let gain = value(&format!("Gains{n}"), &format!("Gain{i}")).unwrap_or(0.);
            let q = value(&format!("Qualities{n}"), &format!("Quality{i}")).unwrap_or(1.41);
            let filter = value(&format!("Filters{n}"), &format!("Filter{i}")).unwrap_or(0.);
            let one = |kind, q| vec![Band::new(kind, freq, gain, q)];
            // The order of the filter window in Peace, as listed in its help file.
            let next = match filter as i64 {
                0 => one(Kind::Peak, q),
                1 => one(Kind::LowPass, q),
                2 => one(Kind::HighPass, q),
                3 => one(Kind::BandPass, q),
                id @ (4 | 5) => {
                    let low = id == 4;
                    let center = apo_center(low, freq, gain, q);
                    let kind = if low { Kind::LowShelf } else { Kind::HighShelf };
                    vec![Band::new(kind, center, gain, q)]
                }
                6 => one(Kind::Notch, q),
                7 => one(Kind::AllPass, q),
                8 => one(Kind::LowShelf, slope_q(gain, q)),
                9 => one(Kind::HighShelf, slope_q(gain, q)),
                id @ 10..=13 => {
                    let kind = if id % 2 == 0 {
                        Kind::LowPass
                    } else {
                        Kind::HighPass
                    };
                    let order = (q.round() as usize).clamp(2, 100) & !1;
                    let cascade = sections(order, id >= 12);
                    cascade.iter().map(|q| Band::new(kind, freq, 0., *q)).collect()
                }
                14 => one(Kind::LowShelf, q),
                15 => one(Kind::HighShelf, q),
                _ => {
                    add_note("an unknown filter");
                    vec![]
                }
            };
            for b in next {
                // Peace also lists its unused sliders. Keep them only where they extend the row.
                if b.works() || (speaker == 0 && freq > highest) {
                    bands.push(b)
                }
            }
            highest = f64::max(highest, freq);
        }
        let preamp = value("General", &format!("PreAmp{n}")).unwrap_or(0.);
        let targets = text("Speakers", &format!("SpeakerTargets{speaker}"));
        let side = match targets.map(str::to_uppercase).as_deref() {
            Some("ALL") => 0,
            Some("L") => 1,
            Some("R") => 2,
            None if speaker == 0 => 0,
            _ => {
                if preamp != 0. || bands.iter().any(Band::works) {
                    add_note("a channel other than left and right")
                }
                continue;
            }
        };
        chain.sides[side].preamp += preamp;
        chain.sides[side].bands.extend(bands);
    }
    let note = (!skipped.is_empty()).then(|| format!("Not carried over: {}", skipped.join(", ")));
    (chain, note)
}
fn apo_center(low: bool, freq: f64, gain: f64, q: f64) -> f64 {
    crate::eq::corner_center(low, freq, gain, q)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_peace_presets() {
        let (c, note) = read_peace(
            "[Frequencies]\r\nFrequency1=32\r\nFrequency3=105\r\nFrequency8=5059\r\nFrequency9=1000\r\nFrequency10=8000\r\n[Gains]\r\nGain1=-1.4\r\nGain3=-5.8\r\nGain8=3.1\r\n[Qualities]\r\nQuality1=0.65\r\nQuality3=0.71\r\nQuality8=1.5\r\n[Filters]\r\nFilter3=14\r\n[Frequencies1]\r\nFrequency1=10\r\nFrequency2=200\r\n[Gains1]\r\nGain2=2\r\n[General]\r\nPreAmp=-6.1\r\n[Speakers]\r\nSpeakerTargets0=all\r\nSpeakerTargets1=L\r\n",
        );
        assert_eq!(note, None);
        assert_eq!(c.sides[0].preamp, -6.1);
        assert_eq!(
            c.sides[0].bands,
            [
                Band::new(Kind::Peak, 32., -1.4, 0.65),
                Band::new(Kind::LowShelf, 105., -5.8, 0.71),
                Band::new(Kind::Peak, 5059., 3.1, 1.5),
                Band::new(Kind::Peak, 8000., 0., 1.41),
            ]
        );
        assert_eq!(c.sides[1].bands, [Band::new(Kind::Peak, 200., 2., 1.41)]);
    }
    #[test]
    fn says_what_it_leaves_out() {
        let (_, note) = read_peace("[General]\r\nRouting=R=1.000*L\r\n");
        assert_eq!(note.unwrap(), "Not carried over: channel routing");
    }
    #[test]
    fn checks_names() {
        for ok in ["Bass Boost", "HD 6XX (v2.1)", "Музыка"] {
            assert!(valid(ok), "{ok}");
        }
        for bad in ["", " ", "a/b", "..", "nul", "COM1.x", " a", "a:b"] {
            assert!(!valid(bad), "{bad}");
        }
    }
    #[test]
    fn saves_and_lists() {
        let dir = std::env::temp_dir().join(format!("ravelin-presets-{}", std::process::id()));
        let mut c = Chain::flat("all");
        c.sides[0].bands[2].gain = 3.;
        save(&dir, "Mine", &c).unwrap();
        fs::write(dir.join("Old.peace"), "").unwrap();
        let found = list(&dir);
        assert_eq!(found.len(), 2);
        assert!(!found[0].peace && found[1].peace);
        assert_eq!(load(&found[0].path).unwrap(), (c, None));
        fs::remove_dir_all(dir).unwrap();
    }
    /// Every preset that Peace installed on this computer, if there are any.
    #[test]
    fn reads_the_installed_presets() {
        let Some(dir) = apo::config_dir() else { return };
        for p in list(&dir) {
            let (c, note) = load(&p.path).unwrap();
            println!("{}: {} bands, {note:?}", p.name, c.sides[0].bands.len());
        }
    }
}
