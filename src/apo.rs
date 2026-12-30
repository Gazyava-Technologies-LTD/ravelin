//! Reading and writing Equalizer APO files, and finding the devices it runs on.
use crate::eq::{corner_center, slope_q, width_q, Band, Kind, Side};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub const FILE: &str = "ravelin.txt";
pub const PEACE: &str = "peace.txt";
const PAUSED: &str = "# Paused by Ravelin: ";
/// Marks the lines of a device whose EQ is switched off.
const OFF: &str = "#~ ";
pub const SIDES: [&str; 3] = ["All", "Left", "Right"];
const CHANNELS: [&str; 3] = ["all", "L", "R"];

/// Everything applied to one device.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    /// The pattern after `Device:`.
    pub device: String,
    pub on: bool,
    /// Lower the preamp so that boosts cannot clip.
    pub auto: bool,
    pub preset: Option<String>,
    pub edited: bool,
    pub sides: [Side; 3],
    /// Commands that Ravelin has no controls for. They run after the bands.
    pub extra: Vec<String>,
}
impl Chain {
    pub fn new(device: &str) -> Self {
        Self {
            device: device.into(),
            on: true,
            auto: false,
            preset: None,
            edited: false,
            sides: Default::default(),
            extra: vec![],
        }
    }
    pub fn flat(device: &str) -> Self {
        let mut c = Self::new(device);
        c.sides[0] = Side::flat();
        c
    }
    pub fn is_all(&self) -> bool {
        self.device.trim().eq_ignore_ascii_case("all")
    }
    pub fn untouched(&self) -> bool {
        *self == Self::flat(&self.device) || *self == Self::new(&self.device)
    }
    /// The commands without the `Device:` line, which is also the preset format.
    pub fn body(&self) -> String {
        let mut out = String::new();
        for (i, side) in self.sides.iter().enumerate() {
            if i > 0 && side.is_empty() {
                continue;
            }
            out += &format!("Channel: {}\r\n", CHANNELS[i]);
            if side.preamp != 0. {
                out += &format!("Preamp: {} dB\r\n", num(side.preamp, 2));
            }
            for (n, b) in side.bands.iter().enumerate() {
                out += &format!("Filter {}: {}\r\n", n + 1, write_band(b));
            }
        }
        if !self.extra.is_empty() {
            out += "Channel: all\r\n";
            for line in &self.extra {
                out += &format!("{line}\r\n");
            }
        }
        out
    }
}

/// Formats a number without trailing zeros. Never pass 3 places for a
/// frequency: Equalizer APO reads `1.234 Hz` as 1234 Hz.
pub fn num(v: f64, places: usize) -> String {
    let s = format!("{v:.places$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        &s
    };
    if s == "-0" { "0" } else { s }.to_owned()
}
fn write_band(b: &Band) -> String {
    let gain = if b.kind.has_gain() {
        format!(" Gain {} dB", num(b.gain, 2))
    } else {
        String::new()
    };
    format!(
        "{} {} Fc {} Hz{gain} Q {}",
        if b.on { "ON" } else { "OFF" },
        b.kind.code(),
        num(b.freq, 1),
        num(b.q, 3)
    )
}

/// The number that follows a word, as in `Gain -3 dB`.
fn after(text: &str, word: &str) -> Option<f64> {
    let mut rest = text;
    loop {
        let i = rest.find(word)?;
        let starts = i == 0 || rest[..i].ends_with(char::is_whitespace);
        rest = &rest[i + word.len()..];
        if !starts {
            continue;
        }
        let value = rest.trim_start();
        let end = value
            .find(|c: char| !c.is_ascii_digit() && !"+-.eE".contains(c))
            .unwrap_or(value.len());
        if let Ok(v) = value[..end].parse() {
            return Some(v);
        }
    }
}
fn frequency(text: &str) -> Option<f64> {
    let at = text.find("Fc")?;
    let value = text[at + 2..].trim_start().replace('\u{a0}', "");
    let end = value
        .find(|c: char| !c.is_ascii_digit() && !"+-.eE".contains(c))
        .unwrap_or(value.len());
    let s = &value[..end];
    let v: f64 = s.parse().ok()?;
    // Room EQ Wizard writes a thousands separator, so 1.000 means 1000.
    let thousands = s.len() >= 5 && !s.contains(['e', 'E']) && s.as_bytes()[s.len() - 4] == b'.';
    Some(if thousands { v * 1000. } else { v })
}
/// Reads what follows `Filter 1:`. Returns `Ok(None)` for an empty slot.
fn read_band(text: &str) -> Result<Option<Band>, ()> {
    let text = text.replace(',', ".");
    let mut words = text.split_whitespace();
    let on = match words.next() {
        Some("ON") => true,
        Some("OFF") => false,
        _ => return Err(()),
    };
    let word = words.next().ok_or(())?;
    let kind = match word {
        "PK" | "PEQ" | "Modal" => Kind::Peak,
        "LP" | "LPQ" => Kind::LowPass,
        "HP" | "HPQ" => Kind::HighPass,
        "BP" => Kind::BandPass,
        "NO" => Kind::Notch,
        "AP" => Kind::AllPass,
        // Equalizer APO ignores LSQ and HSQ, but other tools write them for these.
        "LS" | "LSC" | "LSQ" => Kind::LowShelf,
        "HS" | "HSC" | "HSQ" => Kind::HighShelf,
        "None" => return Ok(None),
        _ => return Err(()),
    };
    let mut freq = frequency(&text).ok_or(())?;
    let gain = after(&text, "Gain");
    if kind.has_gain() && gain.is_none() {
        return Err(());
    }
    let gain = if kind.has_gain() { gain.unwrap() } else { 0. };
    let shelf = matches!(kind, Kind::LowShelf | Kind::HighShelf);
    let slope = after(&text, word).filter(|_| shelf);
    let width = after(&text, "BW Oct").filter(|_| !shelf);
    let given = after(&text, "Q").filter(|q| *q > 0.);
    let q = match (slope, width, given) {
        (Some(s), ..) if s > 0. => slope_q(gain, s),
        (_, Some(w), _) if w > 0. => width_q(freq, w),
        (.., Some(q)) => q,
        _ => match kind {
            Kind::Peak | Kind::AllPass => return Err(()),
            Kind::Notch => 30.,
            Kind::LowShelf | Kind::HighShelf => slope_q(gain, 0.9 * 12.),
            _ => std::f64::consts::FRAC_1_SQRT_2,
        },
    };
    if matches!(word, "LS" | "HS") && (slope.is_some() || given.is_some()) {
        freq = corner_center(word == "LS", freq, gain, q);
    }
    let mut band = Band::new(kind, freq, gain, q);
    band.on = on;
    Ok(Some(band))
}

/// Splits a file into its devices. Commands without a control are kept as they are.
pub fn parse(text: &str) -> Vec<Chain> {
    struct Reader {
        chains: Vec<Chain>,
        /// Where bands go now, or the channels that Ravelin has no tab for.
        channel: Result<usize, String>,
        /// The channels that the last kept line applies to.
        kept: String,
        raw: usize,
        rest: bool,
    }
    impl Reader {
        fn chain(&mut self) -> &mut Chain {
            if self.chains.is_empty() {
                self.chains.push(Chain::new("all"))
            }
            self.chains.last_mut().unwrap()
        }
        fn keep(&mut self, line: &str) {
            let now = match &self.channel {
                Ok(i) => CHANNELS[*i].to_owned(),
                Err(other) => other.clone(),
            };
            if self.kept != now {
                self.chain().extra.push(format!("Channel: {now}"));
                self.kept = now;
            }
            self.chain().extra.push(line.into());
        }
    }
    let mut r = Reader {
        chains: vec![],
        channel: Ok(0),
        kept: "all".into(),
        raw: 0,
        rest: false,
    };
    for line in text.trim_start_matches('\u{feff}').lines() {
        let mut line = line.trim();
        if let Some(inner) = line.strip_prefix(OFF.trim_end()) {
            line = inner.trim();
            r.chain().on = false;
        }
        if let Some(note) = line.strip_prefix('#') {
            let note = note.trim();
            if note == "Auto preamp" {
                r.chain().auto = true
            } else if note == "Edited" {
                r.chain().edited = true
            } else if let Some(name) = note.strip_prefix("Preset: ") {
                r.chain().preset = Some(name.into())
            }
            continue;
        }
        let Some((command, value)) = line.split_once(':') else {
            continue;
        };
        let (command, value) = (command.trim(), value.trim());
        if command == "Device" {
            // Several blocks can add to one device.
            let old = r.chains.iter().position(|c| c.device == value);
            let next = match old {
                Some(i) => r.chains.remove(i),
                None => Chain::new(value),
            };
            r.chains.push(next);
            (r.channel, r.kept, r.raw, r.rest) = (Ok(0), "all".into(), 0, false);
            continue;
        }
        // Conditions and stages decide whether the lines inside them run.
        if command == "If" {
            r.raw += 1
        }
        if command == "Stage" {
            r.rest = true
        }
        if r.raw > 0 || r.rest || value.contains('`') {
            r.keep(line);
            if command == "EndIf" {
                r.raw = r.raw.saturating_sub(1)
            }
            continue;
        }
        if command == "Channel" {
            let name = value.to_ascii_uppercase();
            r.channel = match name.as_str() {
                "ALL" => Ok(0),
                "L" | "1" => Ok(1),
                "R" | "2" => Ok(2),
                _ => Err(value.into()),
            };
            continue;
        }
        let Ok(side) = r.channel else {
            r.keep(line);
            continue;
        };
        if command == "Preamp" {
            let value = value.replace(',', ".");
            let v = value.split_whitespace().next().unwrap_or_default();
            if let Ok(v) = v.trim_end_matches("dB").parse::<f64>() {
                r.chain().sides[side].preamp += v;
                continue;
            }
        }
        if command.starts_with("Filter") {
            match read_band(value) {
                Ok(Some(b)) => r.chain().sides[side].bands.push(b),
                Ok(None) => {}
                Err(()) => r.keep(line),
            }
            continue;
        }
        r.keep(line);
    }
    r.chains
}
/// Writes every device. Ones that were never touched are left out.
pub fn write(chains: &[Chain]) -> String {
    let mut out = String::from("# Written by Ravelin. Changes made here are read when it starts.\r\n");
    // Settings for all devices come first, as the specific ones build on them.
    let (all, rest): (Vec<_>, Vec<_>) = chains.iter().partition(|c| c.is_all());
    for c in all.into_iter().chain(rest).filter(|c| !c.untouched()) {
        out += &format!("\r\nDevice: {}\r\n", c.device);
        if c.auto {
            out += "# Auto preamp\r\n";
        }
        if let Some(name) = &c.preset {
            out += &format!("# Preset: {name}\r\n");
        }
        if c.edited {
            out += "# Edited\r\n";
        }
        for line in c.body().lines() {
            out += &format!("{}{line}\r\n", if c.on { "" } else { OFF });
        }
    }
    out
}

/// What `config.txt` loads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Link {
    Live,
    Peace,
    /// Both files are loaded, so both equalizers are applied.
    Both,
    Neither,
}
fn includes(line: &str, file: &str) -> bool {
    line.trim()
        .split_once(':')
        .is_some_and(|(c, v)| c.trim() == "Include" && v.trim().eq_ignore_ascii_case(file))
}
pub fn link(config: &str) -> Link {
    let has = |file| config.lines().any(|l| includes(l, file));
    match (has(FILE), has(PEACE)) {
        (true, false) => Link::Live,
        (true, true) => Link::Both,
        (false, true) => Link::Peace,
        _ => Link::Neither,
    }
}
/// Pauses Peace and loads Ravelin's file. Other lines stay as they are.
pub fn take_over(config: &str) -> String {
    let mut done = config.lines().any(|l| includes(l, FILE));
    let mut out = vec![];
    for line in config.lines() {
        if includes(line, PEACE) {
            if !done {
                out.push(format!("Include: {FILE}"));
                done = true;
            }
            out.push(format!("{PAUSED}{}", line.trim()));
        } else {
            out.push(line.into())
        }
    }
    if !done {
        // First, so that a `Device:` line further down cannot limit it.
        out.insert(0, format!("Include: {FILE}"))
    }
    out.join("\r\n") + "\r\n"
}
/// Undoes `take_over`.
pub fn hand_back(config: &str) -> String {
    let lines: Vec<_> = config
        .lines()
        .filter(|l| !includes(l, FILE))
        .map(|l| l.strip_prefix(PAUSED).unwrap_or(l))
        .collect();
    lines.join("\r\n") + "\r\n"
}

/// Reads UTF-8, or keeps every byte of an older encoding so it can be written back.
fn decode(bytes: Vec<u8>) -> (String, bool) {
    match String::from_utf8(bytes) {
        Ok(s) => (s, true),
        Err(e) => (e.into_bytes().iter().map(|b| *b as char).collect(), false),
    }
}
fn encode(text: &str, utf8: bool) -> Vec<u8> {
    if utf8 {
        text.into()
    } else {
        text.chars().map(|c| c as u8).collect()
    }
}
pub fn read(path: &Path) -> io::Result<String> {
    Ok(decode(fs::read(path)?).0)
}
/// Replaces a file in one step, because Equalizer APO reloads as soon as it changes.
pub fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, bytes)?;
    fs::rename(&temp, path).or_else(|_| {
        // The audio engine may have the file open. Write into it instead.
        let _ = fs::remove_file(&temp);
        fs::write(path, bytes)
    })
}
/// Edits `config.txt`, keeping a copy of how it was before Ravelin.
pub fn edit_config(dir: &Path, change: fn(&str) -> String) -> io::Result<()> {
    let path = dir.join("config.txt");
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(e),
    };
    let backup = dir.join("config.before-ravelin.txt");
    if !backup.exists() {
        fs::write(backup, &bytes)?;
    }
    let (text, utf8) = decode(bytes);
    save(&path, &encode(&change(&text), utf8))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub guid: String,
    /// What Windows calls the connection, such as Headphones.
    pub kind: String,
    pub name: String,
    pub capture: bool,
    pub connected: bool,
}
impl Device {
    pub fn pattern(&self) -> String {
        format!("{} {} {}", self.kind, self.name, self.guid).replace(';', " ")
    }
    /// Follows Equalizer APO: any group between `;` whose words are all in the name.
    pub fn matches(&self, pattern: &str) -> bool {
        let guid = self.guid.to_lowercase();
        let name = format!("{} {}", self.kind, self.name).to_lowercase();
        pattern.to_lowercase().split(';').any(|group| {
            let mut words = group.split_whitespace().peekable();
            words.peek().is_some()
                && words.all(|w| if w.starts_with('{') { w == guid } else { name.contains(w) })
        })
    }
}
pub fn install_dir() -> Option<PathBuf> {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey("SOFTWARE\\EqualizerAPO")
        .ok()?;
    Some(key.get_value::<String, _>("InstallPath").ok()?.into())
}
/// `RAVELIN_CONFIG_DIR` points Ravelin at a copy, to try things without touching the sound.
pub fn config_dir() -> Option<PathBuf> {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    if let Some(dir) = std::env::var_os("RAVELIN_CONFIG_DIR") {
        return Some(dir.into());
    }
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey("SOFTWARE\\EqualizerAPO")
        .ok()?;
    Some(key.get_value::<String, _>("ConfigPath").ok()?.into())
}
/// The devices that Equalizer APO is installed on.
pub fn devices() -> Vec<Device> {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let root = RegKey::predef(HKEY_LOCAL_MACHINE);
    let installed: Vec<String> = root
        .open_subkey("SOFTWARE\\EqualizerAPO\\Child APOs")
        .map(|k| k.enum_keys().flatten().map(|s| s.to_lowercase()).collect())
        .unwrap_or_default();
    let mut found = vec![];
    for (folder, capture) in [("Render", false), ("Capture", true)] {
        let path = format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\MMDevices\\Audio\\{folder}");
        let Ok(list) = root.open_subkey(path) else {
            continue;
        };
        let on = |guid: &String| installed.contains(&guid.to_lowercase());
        for guid in list.enum_keys().flatten().filter(on) {
            let read = || -> io::Result<Device> {
                let key = list.open_subkey(&guid)?;
                let state: u32 = key.get_value("DeviceState")?;
                let props = key.open_subkey("Properties")?;
                Ok(Device {
                    kind: props.get_value("{a45c254e-df1c-4efd-8020-67d146a850e0},2")?,
                    name: props.get_value("{b3f8fa53-0004-438e-9003-51a46e139bfc},6")?,
                    capture,
                    connected: state & 0xf == 1,
                    guid: guid.clone(),
                })
            };
            found.extend(read().ok());
        }
    }
    found.sort_by_key(|d| (d.capture, d.name.clone()));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    const PEACE_FILE: &str = "Device: fifine Microphone Microphone {11111111-2222-3333-4444-555555555555}\r\nChannel: all\r\nFilter 1: ON HPQ Fc 80 Hz Q 0.71\r\nFilter 2: ON PK Fc 140 Hz Gain 1.5 dB Q 1\r\n\r\nDevice: Headphones MOMENTUM 4\r\nChannel: all\r\nPreamp: -6.1 dB\r\nFilter 1: ON PK Fc 32 Hz Gain -1.4 dB Q 0.65\r\nFilter 3: ON LSC Fc 105 Hz Gain -5.8 dB Q 0.71\r\n";

    fn one(filter: &str) -> Band {
        let c = parse(filter);
        assert!(c[0].extra.is_empty(), "{filter} was not understood");
        c[0].sides[0].bands[0]
    }
    #[test]
    fn reads_what_peace_writes() {
        let c = parse(PEACE_FILE);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].sides[0].bands[0], Band::new(Kind::HighPass, 80., 0., 0.71));
        assert_eq!(c[1].sides[0].preamp, -6.1);
        assert_eq!(c[1].sides[0].bands[1], Band::new(Kind::LowShelf, 105., -5.8, 0.71));
    }
    #[test]
    fn writes_what_it_reads() {
        let mut c = parse(PEACE_FILE);
        c[0].on = false;
        c[1].auto = true;
        c[1].preset = Some("momentum 4".into());
        c[1].edited = true;
        c[1].sides[0].bands[0].on = false;
        c[1].sides[1].preamp = 0.5;
        c[1].sides[2].bands.push(Band::new(Kind::Notch, 1234.5, 0., 8.));
        c[1].extra = vec!["Delay: 10 ms".into()];
        let text = write(&c);
        assert_eq!(parse(&text), c);
        assert_eq!(write(&parse(&text)), text);
    }
    #[test]
    fn a_device_that_is_off_has_no_active_commands() {
        let mut c = parse(PEACE_FILE);
        c[1].on = false;
        let text = write(&c);
        let block = text.split("Device: Headphones").nth(1).unwrap();
        assert!(block.lines().skip(1).all(|l| l.is_empty() || l.starts_with('#')));
    }
    #[test]
    fn frequencies_survive_the_thousands_rule() {
        for f in [10.5, 105.3, 1000.5, 12345.6, 20000.] {
            let mut c = Chain::new("all");
            c.sides[0].bands.push(Band::new(Kind::Peak, f, 3., 1.));
            assert_eq!(parse(&write(&[c.clone()]))[0], c);
        }
        assert_eq!(one("Filter 1: ON PK Fc 1.000 Hz Gain 3 dB Q 1").freq, 1000.);
        assert_eq!(one("Filter 1: ON PK Fc 50,0 Hz Gain -10,0 dB Q 2,50").freq, 50.);
    }
    #[test]
    fn reads_other_spellings() {
        assert_eq!(one("Filter: ON HP Fc 30 Hz").q, 0.707);
        assert_eq!(one("Filter 7: ON HSQ Fc 10000 Hz Gain 2.0 dB Q 0.71").kind, Kind::HighShelf);
        assert_eq!(one("Filter 9: ON LSC 12 dB Fc 200 Hz Gain -5 dB").q, 0.707);
        let corner = one("Filter 9: ON LS 12dB Fc 200 Hz Gain -5 dB");
        assert!(corner.freq > 200., "{corner:?}");
        assert_eq!(one("Filter: ON PK Fc 1000 Hz Gain 1 dB BW Oct 1").q, 1.41);
        assert!(!one("Filter: OFF PK Fc 1000 Hz Gain 1 dB Q 1").on);
        assert!(parse("Filter 15: ON None").first().is_none_or(|c| c.extra.is_empty()));
    }
    #[test]
    fn keeps_commands_it_has_no_controls_for() {
        let text = "Device: all\r\nCopy: R=L\r\nChannel: C\r\nFilter: ON PK Fc 50 Hz Gain 1 dB Q 1\r\nChannel: all\r\nFilter: ON PK Fc 60 Hz Gain 1 dB Q 1\r\nIf: outputChannelCount == 2\r\nPreamp: -9 dB\r\nEndIf:\r\nPreamp: `x` dB\r\n";
        let c = parse(text);
        assert_eq!(c[0].sides[0].bands.len(), 1);
        assert_eq!(c[0].sides[0].preamp, 0.);
        assert_eq!(
            c[0].extra,
            [
                "Copy: R=L",
                "Channel: C",
                "Filter: ON PK Fc 50 Hz Gain 1 dB Q 1",
                "Channel: all",
                "If: outputChannelCount == 2",
                "Preamp: -9 dB",
                "EndIf:",
                "Preamp: `x` dB"
            ]
        );
        assert_eq!(parse(&write(&c)), c);
    }
    #[test]
    fn untouched_devices_are_not_written() {
        assert!(!write(&[Chain::flat("x"), Chain::new("y")]).contains("Device"));
    }
    #[test]
    fn taking_over_can_be_undone() {
        for (before, state) in [
            ("Include: peace.txt\r\n", Link::Peace),
            ("Preamp: -3 dB\r\nInclude: Peace.txt\r\nDevice: x\r\n", Link::Peace),
            ("Device: x\r\nPreamp: -3 dB\r\n", Link::Neither),
        ] {
            assert_eq!(link(before), state);
            let after = take_over(before);
            assert_eq!(link(&after), Link::Live, "{after}");
            assert_eq!(take_over(&after), after);
            assert_eq!(hand_back(&after), before);
        }
        // Peace adds itself again when it starts.
        let both = "Include: ravelin.txt\r\nInclude: peace.txt\r\n";
        assert_eq!(link(both), Link::Both);
        assert_eq!(link(&take_over(both)), Link::Live);
    }
    #[test]
    fn editing_the_config_keeps_a_backup_and_old_encodings() {
        let dir = std::env::temp_dir().join(format!("ravelin-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let before = b"# caf\xe9\r\nInclude: peace.txt\r\n";
        fs::write(dir.join("config.txt"), before).unwrap();
        edit_config(&dir, take_over).unwrap();
        assert_ne!(fs::read(dir.join("config.txt")).unwrap(), before);
        edit_config(&dir, hand_back).unwrap();
        assert_eq!(fs::read(dir.join("config.txt")).unwrap(), before);
        assert_eq!(fs::read(dir.join("config.before-ravelin.txt")).unwrap(), before);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn matches_devices_like_equalizer_apo() {
        let d = Device {
            guid: "{66666666-7777-8888-9999-000000000000}".into(),
            kind: "Headphones".into(),
            name: "MOMENTUM 4".into(),
            capture: false,
            connected: true,
        };
        assert!(d.matches("Headphones MOMENTUM 4"));
        assert!(d.matches("speakers; momentum"));
        assert!(d.matches(&d.pattern()));
        assert!(!d.matches("Headset MOMENTUM 4"));
        assert!(!d.matches("MOMENTUM {11111111-2222-3333-4444-555555555555}"));
        assert!(!d.matches(" ; "));
    }
    /// Sends tones through the real engine with the active Peace settings, and
    /// compares what comes out with the graph. Only reads the configuration.
    #[test]
    #[ignore = "needs Equalizer APO with Peace active"]
    fn the_graph_matches_equalizer_apo() {
        let config = config_dir().unwrap();
        assert_eq!(link(&read(&config.join("config.txt")).unwrap()), Link::Peace);
        let chains = parse(&read(&config.join(PEACE)).unwrap());
        let dir = std::env::temp_dir().join(format!("ravelin-engine-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // Half a second per tone. The second half is measured, over whole cycles.
        const HALF: usize = 12000;
        let tones: Vec<f64> = (0..=40)
            .map(|i| (20. * 1000f64.powf(i as f64 / 40.) / 4.).round() * 4.)
            .collect();
        let n = tones.len() * HALF * 2;
        let wave = |f: f64, i: usize| 2. * std::f64::consts::PI * f * i as f64 / 48000.;
        let mut wav: Vec<u8> = vec![];
        let size = (n * 8) as u32;
        wav.extend(b"RIFF");
        wav.extend((36 + size).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        for v in [3u16, 2] {
            wav.extend(v.to_le_bytes())
        }
        for v in [48000u32, 48000 * 8] {
            wav.extend(v.to_le_bytes())
        }
        for v in [8u16, 32] {
            wav.extend(v.to_le_bytes())
        }
        wav.extend(b"data");
        wav.extend(size.to_le_bytes());
        for i in 0..n {
            let x = 0.4 * wave(tones[i / (HALF * 2)], i % (HALF * 2)).sin();
            for _ in 0..2 {
                wav.extend((x as f32).to_le_bytes())
            }
        }
        fs::write(dir.join("in.wav"), wav).unwrap();
        let mut compared = 0;
        for d in devices() {
            let Some(c) = chains.iter().find(|c| d.matches(&c.device)) else {
                continue;
            };
            let out = dir.join("out.wav");
            let run = std::process::Command::new(install_dir().unwrap().join("Benchmark.exe"))
                .args(["--nopause", "--devicename", &d.name, "--connectionname", &d.kind])
                .args(["--guid", &d.guid, "-i"])
                .arg(dir.join("in.wav"))
                .arg("-o")
                .arg(&out)
                .output()
                .unwrap();
            let bytes = fs::read(&out)
                .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&run.stdout)));
            let find = |tag: &[u8]| bytes.windows(4).position(|w| w == tag).unwrap() + 8;
            let (fmt, data) = (find(b"fmt "), find(b"data"));
            let bits = u16::from_le_bytes([bytes[fmt + 14], bytes[fmt + 15]]);
            assert_eq!(bits, 16);
            let left: Vec<f64> = bytes[data..]
                .chunks_exact(4)
                .map(|s| i16::from_le_bytes([s[0], s[1]]) as f64 / 32768.)
                .collect();
            let mut worst = 0f64;
            for (tone, &f) in tones.iter().enumerate() {
                let start = (tone * 2 + 1) * HALF;
                let (mut re, mut im) = (0., 0.);
                for (i, x) in left[start..start + HALF].iter().enumerate() {
                    let (s, c) = wave(f, i).sin_cos();
                    re += x * c;
                    im += x * s
                }
                let real = 20. * (re.hypot(im) / (HALF as f64 / 2.) / 0.4).log10();
                worst = worst.max((real - c.sides[0].db(f)).abs());
            }
            println!("{}: at most {worst:.4} dB apart over {} bands", d.name, c.sides[0].bands.len());
            assert!(worst < 0.05, "{} is {worst} dB off", d.name);
            compared += 1
        }
        fs::remove_dir_all(dir).unwrap();
        assert!(compared > 0, "no device to compare")
    }
}
