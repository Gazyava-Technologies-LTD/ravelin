//! The state of the window, and everything that changes it.
use crate::{
    apo::{self, Chain, Device, Link},
    eq::{self, Band, Kind, Side},
    presets::{self, Preset},
    text::Caret,
};
use gpui::{prelude::*, *};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub type Bus = async_channel::Sender<Event>;
pub enum Event {
    Open,
    Dismiss,
    Toggle,
    Preset(PathBuf),
    Quit,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub panel: bool,
    /// Keep running in the tray when the window closes.
    pub tray: bool,
    pub range: f64,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "Carbon".into(),
            panel: true,
            tray: true,
            range: 12.,
        }
    }
}
fn settings_path() -> PathBuf {
    match std::env::var_os("RAVELIN_CONFIG_DIR") {
        Some(dir) => Path::new(&dir).join("ravelin.json"),
        None => dirs::config_dir()
            .unwrap_or_default()
            .join("app.ravelin.desktop")
            .join("preferences.json"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Freq,
    Gain,
    Quality,
    Preamp,
    Name,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    Preamp,
    Band(usize),
}
#[derive(Clone, Copy, Debug)]
pub enum Drag {
    /// A handle on the graph, with the distance from the pointer to its center.
    Handle(usize, Point<Pixels>),
    /// A fader, with its track and the distance from the pointer to the thumb.
    Fader(Slot, Bounds<Pixels>, Pixels),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Panel {
    None,
    Settings,
    Presets,
    Save,
}
#[derive(Clone, Debug)]
pub enum Cmd {
    Undo,
    Redo,
    Side(usize),
    Add,
    Remove,
    Flat,
    Range,
    Import,
    Preset(PathBuf),
    Delete(PathBuf),
    SavePreset,
    Show(Panel),
    Theme,
    PickTheme(&'static str),
    Inspector,
    Minimize,
    Maximize,
    Close,
    Device(usize),
    DevicePower(usize),
    Kind(Kind),
    BandPower,
    Nudge(Field, f64),
    Auto,
    Primary,
    TakeOver,
    HandBack,
    CopyPeace,
    Tray,
    Folder,
    Install,
    Quit,
}

/// Where a graph is on the screen, and what it covers.
#[derive(Clone, Copy, Debug, Default)]
pub struct Plot {
    pub area: Bounds<Pixels>,
    pub range: f64,
}
impl Plot {
    pub fn x(&self, freq: f64) -> Pixels {
        self.area.left() + self.area.size.width * ((freq / 20.).ln() / 1000f64.ln()) as f32
    }
    pub fn y(&self, db: f64) -> Pixels {
        self.area.center().y - self.area.size.height * (db / self.range / 2.) as f32
    }
    pub fn freq(&self, x: Pixels) -> f64 {
        let t = f32::from(x - self.area.left()) / f32::from(self.area.size.width).max(1.);
        20. * 1000f64.powf(t.clamp(0., 1.) as f64)
    }
    pub fn db(&self, y: Pixels) -> f64 {
        let t = f32::from(self.area.center().y - y) / f32::from(self.area.size.height).max(1.);
        t as f64 * 2. * self.range
    }
}

pub struct App {
    pub focus: FocusHandle,
    pub cfg: Settings,
    pub dir: Option<PathBuf>,
    pub devices: Vec<Device>,
    pub chains: Vec<Chain>,
    pub cur: usize,
    pub side: usize,
    pub band: Option<usize>,
    pub history: Vec<Vec<Chain>>,
    pub index: usize,
    pub link: Link,
    pub presets: Vec<Preset>,
    pub panel: Panel,
    pub note: String,
    pub error: bool,
    pub hover: String,
    pub plot: Plot,
    pub drag: Option<Drag>,
    pub field: Option<Field>,
    pub draft: String,
    pub caret: Caret,
    pub scroll: Pixels,
    pub selecting: bool,
    /// A preset waiting for a second click before it is replaced or deleted.
    pub confirm: Option<PathBuf>,
    waiting: bool,
    /// The settings came from Peace, and Ravelin has no file yet.
    fresh: bool,
    /// Peace's file when it was last read.
    seen: Option<String>,
    tx: Bus,
}

/// Gives every device a chain, in the order of the list, and the one for all devices last.
fn arrange(mut chains: Vec<Chain>, devices: &[Device]) -> Vec<Chain> {
    let all = chains
        .iter()
        .position(Chain::is_all)
        .map_or_else(|| Chain::new("all"), |i| chains.remove(i));
    let mut out: Vec<Chain> = vec![];
    for d in devices {
        if let Some(i) = chains.iter().position(|c| d.matches(&c.device)) {
            out.push(chains.remove(i))
        } else if !out.iter().any(|c| d.matches(&c.device)) {
            out.push(Chain::flat(&d.pattern()))
        }
    }
    out.extend(chains);
    out.push(all);
    out
}
/// Reads what someone typed, such as `2.5k`, `-3 dB` or `0,7`.
pub fn number(text: &str) -> Option<f64> {
    let s = text.trim().to_lowercase().replace(',', ".").replace('−', "-");
    let s = s.trim_end_matches("hz").trim_end_matches("db").trim_end();
    let (s, by) = match s.strip_suffix('k') {
        Some(s) => (s.trim_end(), 1000.),
        None => (s, 1.),
    };
    s.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v * by)
}

impl App {
    pub fn new(tx: Bus, cx: &mut Context<Self>) -> Self {
        let dir = apo::config_dir().filter(|d| d.is_dir());
        let cfg = std::fs::read(settings_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut this = Self {
            focus: cx.focus_handle(),
            cfg,
            dir,
            devices: apo::devices(),
            chains: vec![],
            cur: 0,
            side: 0,
            band: None,
            history: vec![],
            index: 0,
            link: Link::Neither,
            presets: vec![],
            panel: Panel::None,
            note: String::new(),
            error: false,
            hover: String::new(),
            plot: Plot::default(),
            drag: None,
            field: None,
            draft: String::new(),
            caret: Caret::default(),
            scroll: px(0.),
            selecting: false,
            confirm: None,
            waiting: false,
            fresh: false,
            seen: None,
            tx,
        };
        this.reload();
        this
    }
    /// Reads the files again. The first time, that is what Peace applies now.
    fn reload(&mut self) {
        let read = |dir: &Path, file: &str| apo::read(&dir.join(file)).ok();
        let mut chains = vec![];
        if let Some(dir) = &self.dir {
            self.link = apo::link(&read(dir, "config.txt").unwrap_or_default());
            self.presets = presets::list(dir);
            self.seen = read(dir, apo::PEACE);
            let own = read(dir, apo::FILE);
            self.fresh = own.is_none() && self.link == Link::Peace;
            let text = if self.fresh { self.seen.clone() } else { own };
            chains = apo::parse(&text.unwrap_or_default());
        }
        self.chains = arrange(chains, &self.devices);
        self.restart()
    }
    /// Starts over at the current state, with nothing to undo.
    fn restart(&mut self) {
        self.cur = self.cur.min(self.chains.len() - 1);
        self.history = vec![self.chains.clone()];
        self.index = 0;
        self.select_first()
    }
    fn select_first(&mut self) {
        self.band = (!self.bands().is_empty()).then_some(0);
        self.plot.range = self.fit()
    }
    pub fn chain(&self) -> &Chain {
        &self.chains[self.cur]
    }
    pub fn bands(&self) -> &[Band] {
        &self.chain().sides[self.side].bands
    }
    pub fn selected(&self) -> Option<&Band> {
        self.band.and_then(|i| self.bands().get(i))
    }
    fn side_mut(&mut self) -> &mut Side {
        &mut self.chains[self.cur].sides[self.side]
    }
    fn band_mut(&mut self) -> Option<&mut Band> {
        let i = self.band?;
        self.side_mut().bands.get_mut(i)
    }
    pub fn device_of(&self, chain: &Chain) -> Option<&Device> {
        if chain.is_all() {
            return None;
        }
        self.devices.iter().find(|d| d.matches(&chain.device))
    }
    /// The name and connection to show for a chain.
    pub fn title(&self, chain: &Chain) -> (String, String) {
        match self.device_of(chain) {
            Some(d) if d.connected => (d.name.clone(), d.kind.clone()),
            Some(d) => (d.name.clone(), format!("{} · not connected", d.kind)),
            None if chain.is_all() => ("All devices".into(), "Added to every device".into()),
            None => (chain.device.clone(), "Not found".into()),
        }
    }
    /// What plays on a side, including what is set for all channels.
    pub fn heard(&self, side: usize) -> Vec<&Side> {
        let s = &self.chain().sides;
        if side == 0 {
            vec![&s[0]]
        } else {
            vec![&s[0], &s[side]]
        }
    }
    /// The loudest point on any channel, in dB.
    pub fn peak(&self) -> f64 {
        [1, 2].map(|i| eq::peak(&self.heard(i))).into_iter().fold(f64::MIN, f64::max)
    }
    /// The smallest range that shows every fader.
    fn fit(&self) -> f64 {
        let side = &self.chain().sides[self.side];
        let most = side.bands.iter().map(|b| b.gain.abs()).fold(side.preamp.abs(), f64::max);
        [12., 18., 24., 30.]
            .into_iter()
            .find(|r| *r >= most && *r >= self.cfg.range)
            .unwrap_or(30.)
    }
    pub fn say(&mut self, note: impl Into<String>) {
        self.note = note.into();
        self.error = false
    }
    fn fail(&mut self, note: impl Into<String>) {
        self.note = note.into();
        self.error = true
    }

    /// Call after every change to a chain.
    fn touch(&mut self, cx: &mut Context<Self>) {
        let c = &mut self.chains[self.cur];
        c.edited = c.preset.is_some();
        self.apply(cx)
    }
    fn apply(&mut self, cx: &mut Context<Self>) {
        if self.chain().auto {
            self.chains[self.cur].sides[0].preamp = 0.;
            let over = self.peak().max(0.);
            let down = -((over * 10. - 1e-6).ceil() / 10.).clamp(0., eq::GAIN);
            self.chains[self.cur].sides[0].preamp = if down == 0. { 0. } else { down };
        }
        // Wait a moment, so that a drag does not make the audio engine reload for every pixel.
        if !self.waiting {
            self.waiting = true;
            cx.spawn(async move |this, cx: &mut AsyncApp| {
                cx.background_executor().timer(Duration::from_millis(60)).await;
                let _ = this.update(cx, |this, cx| {
                    this.waiting = false;
                    this.write();
                    cx.notify()
                });
            })
            .detach()
        }
        cx.notify()
    }
    /// Saves the chains if Equalizer APO is set to load them.
    pub fn write(&mut self) {
        let (Some(dir), Link::Live | Link::Both) = (&self.dir, self.link) else {
            return;
        };
        if let Err(e) = apo::save(&dir.join(apo::FILE), apo::write(&self.chains).as_bytes()) {
            self.fail(format!("Could not save: {e}"))
        }
    }
    /// Makes the current state a step in the undo history.
    fn commit(&mut self) {
        self.plot.range = self.fit();
        if self.history[self.index] != self.chains {
            self.history.truncate(self.index + 1);
            self.history.push(self.chains.clone());
            if self.history.len() > 200 {
                self.history.remove(0);
            }
            self.index = self.history.len() - 1
        }
    }
    fn step(&mut self, to: usize, cx: &mut Context<Self>) {
        self.index = to;
        self.chains = self.history[to].clone();
        let last = self.bands().len().checked_sub(1);
        self.band = self.band.or(Some(0)).zip(last).map(|(i, n)| i.min(n));
        self.plot.range = self.fit();
        self.apply(cx)
    }
    fn save_settings(&mut self) {
        let path = settings_path();
        let _ = std::fs::create_dir_all(path.parent().unwrap());
        let text = serde_json::to_vec_pretty(&self.cfg).unwrap();
        if let Err(e) = apo::save(&path, &text) {
            self.fail(format!("Could not save settings: {e}"))
        }
    }
    /// Looks for changes made elsewhere: new devices, or Peace adding itself back.
    pub fn poll(&mut self, cx: &mut Context<Self>) {
        let devices = apo::devices();
        if devices != self.devices && self.drag.is_none() && self.field.is_none() {
            let name = self.chain().device.clone();
            let kept = self.chains.drain(..).filter(|c| !c.untouched()).collect();
            self.devices = devices;
            self.chains = arrange(kept, &self.devices);
            self.cur = self.chains.iter().position(|c| c.device == name).unwrap_or(0);
            self.restart();
            cx.notify()
        }
        if let Some(text) = self.dir.as_ref().and_then(|d| apo::read(&d.join("config.txt")).ok()) {
            let link = apo::link(&text);
            if link != self.link {
                self.link = link;
                cx.notify()
            }
        }
        // Follow changes made in Peace until something is changed here.
        if self.fresh && self.history.len() == 1 && self.drag.is_none() && self.field.is_none() {
            let now = self.dir.as_ref().and_then(|d| apo::read(&d.join(apo::PEACE)).ok());
            if now != self.seen {
                self.reload();
                cx.notify()
            }
        }
    }

    fn add(&mut self, freq: f64, gain: f64, cx: &mut Context<Self>) {
        let bands = &mut self.side_mut().bands;
        let at = bands.iter().position(|b| b.freq > freq).unwrap_or(bands.len());
        bands.insert(at, Band::new(Kind::Peak, freq, gain, 1.41));
        self.band = Some(at);
        self.touch(cx);
        self.commit()
    }
    /// The middle of the widest gap between bands, for a band added without a position.
    fn gap(&self) -> f64 {
        let mut f: Vec<f64> = self.bands().iter().map(|b| b.freq.clamp(20., 20000.)).collect();
        if f.is_empty() {
            return 1000.;
        }
        f.extend([20., 20000.]);
        f.sort_by(f64::total_cmp);
        let widest = f.windows(2).max_by(|a, b| (a[1] / a[0]).total_cmp(&(b[1] / b[0])));
        widest.map_or(1000., |w| tidy((w[0] * w[1]).sqrt()))
    }
    fn nudge(&mut self, field: Field, by: f64) {
        match field {
            Field::Preamp => {
                self.chains[self.cur].auto &= self.side != 0;
                let s = self.side_mut();
                s.preamp = ((s.preamp + by) * 100.).round().clamp(-3000., 3000.) / 100.
            }
            Field::Name => {}
            _ => {
                if let Some(b) = self.band_mut() {
                    match field {
                        Field::Freq => b.freq = tidy(b.freq * 2f64.powf(by)),
                        Field::Gain if b.kind.has_gain() => b.gain += by,
                        Field::Quality => b.q *= 2f64.powf(by),
                        _ => {}
                    }
                    b.settle()
                }
            }
        }
    }
    pub fn use_preset(&mut self, path: &Path, cx: &mut Context<Self>) {
        let (loaded, note) = match presets::load(path) {
            Ok(v) => v,
            Err(e) => return self.fail(format!("Could not open the preset: {e}")),
        };
        if loaded.sides.iter().all(Side::is_empty) && loaded.extra.is_empty() {
            return self.fail("No equalizer settings in that file");
        }
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let c = &mut self.chains[self.cur];
        c.sides = loaded.sides;
        c.extra = loaded.extra;
        c.preset = Some(name.clone());
        c.edited = false;
        self.say(note.unwrap_or(name));
        self.apply(cx);
        self.commit();
        self.select_first()
    }
    fn save_preset(&mut self, cx: &mut Context<Self>) {
        let name = self.draft.trim().to_owned();
        let Some(dir) = self.dir.clone() else {
            return self.fail("Equalizer APO is not installed");
        };
        if !presets::valid(&name) {
            return self.fail("Choose a name that works as a file name");
        }
        let path = presets::path(&dir, &name);
        if path.exists() && self.confirm.as_ref() != Some(&path) {
            self.confirm = Some(path);
            return self.fail("That preset exists. Save again to replace it.");
        }
        if let Err(e) = presets::save(&dir, &name, self.chain()) {
            return self.fail(format!("Could not save: {e}"));
        }
        let c = &mut self.chains[self.cur];
        c.preset = Some(name.clone());
        c.edited = false;
        self.presets = presets::list(&dir);
        self.close_panel();
        self.apply(cx);
        self.commit();
        self.say(format!("Saved {name}"))
    }
    pub fn close_panel(&mut self) {
        self.panel = Panel::None;
        self.confirm = None;
        self.field = None
    }
    fn config(&mut self, change: fn(&str) -> String) -> bool {
        let Some(dir) = self.dir.clone() else {
            return false;
        };
        if let Err(e) = apo::edit_config(&dir, change) {
            self.fail(format!("Could not change config.txt: {e}"));
            return false;
        }
        self.link = apo::link(&apo::read(&dir.join("config.txt")).unwrap_or_default());
        true
    }
    fn take_over(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        // The file has to be complete before config.txt starts loading it.
        if let Err(e) = apo::save(&dir.join(apo::FILE), apo::write(&self.chains).as_bytes()) {
            return self.fail(format!("Could not save: {e}"));
        }
        self.fresh = false;
        if self.config(apo::take_over) {
            self.say("Ravelin now controls the sound")
        }
    }

    pub fn command(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        self.commit_field(cx);
        if self.error || !matches!(cmd, Cmd::Show(_)) {
            self.say("")
        }
        if !matches!(cmd, Cmd::Delete(_) | Cmd::SavePreset) {
            self.confirm = None
        }
        match cmd {
            Cmd::Undo if self.index > 0 => self.step(self.index - 1, cx),
            Cmd::Redo if self.index + 1 < self.history.len() => self.step(self.index + 1, cx),
            Cmd::Undo => self.say("Nothing to undo"),
            Cmd::Redo => self.say("Nothing to redo"),
            Cmd::Side(i) => {
                self.side = i;
                self.select_first()
            }
            Cmd::Add => self.add(self.gap(), 0., cx),
            Cmd::Remove => {
                if let Some(i) = self.band.filter(|i| *i < self.bands().len()) {
                    self.side_mut().bands.remove(i);
                    let last = self.bands().len().checked_sub(1);
                    self.band = last.map(|n| i.min(n));
                    self.touch(cx);
                    self.commit()
                }
            }
            Cmd::Flat => {
                let c = &mut self.chains[self.cur];
                c.preset = None;
                let side = if self.side == 0 {
                    Side::flat()
                } else {
                    Side::default()
                };
                *self.side_mut() = side;
                self.touch(cx);
                self.commit();
                self.select_first()
            }
            Cmd::Range => {
                let next = if self.plot.range >= 30. { 12. } else { self.plot.range + 6. };
                self.cfg.range = next;
                self.plot.range = self.fit();
                self.save_settings()
            }
            Cmd::Import => self.import(cx),
            Cmd::Preset(path) => self.use_preset(&path, cx),
            Cmd::Delete(path) => {
                if self.confirm.as_ref() != Some(&path) {
                    self.confirm = Some(path);
                    self.say("Click again to delete the preset")
                } else {
                    self.confirm = None;
                    match std::fs::remove_file(&path) {
                        Ok(()) => self.say("Preset deleted"),
                        Err(e) => self.fail(format!("Could not delete: {e}")),
                    }
                    if let Some(dir) = &self.dir {
                        self.presets = presets::list(dir)
                    }
                }
            }
            Cmd::SavePreset => self.save_preset(cx),
            Cmd::Show(panel) => {
                self.close_panel();
                self.panel = panel;
                if let Some(dir) = &self.dir {
                    self.presets = presets::list(dir)
                }
                if panel == Panel::Save {
                    let name = self.chain().preset.clone().unwrap_or_default();
                    self.edit_field(Field::Name, name)
                }
            }
            Cmd::Theme => {
                let all = crate::ui::THEMES;
                let i = all.iter().position(|t| *t == self.cfg.theme).unwrap_or(0);
                self.cfg.theme = all[(i + 1) % all.len()].into();
                self.save_settings()
            }
            Cmd::PickTheme(name) => {
                self.cfg.theme = name.into();
                self.save_settings()
            }
            Cmd::Inspector => {
                self.cfg.panel = !self.cfg.panel;
                self.save_settings()
            }
            Cmd::Minimize => w.minimize_window(),
            Cmd::Maximize => w.zoom_window(),
            Cmd::Close => {
                let _ = self.tx.try_send(Event::Dismiss);
            }
            Cmd::Device(i) => {
                self.cur = i;
                self.side = 0;
                self.select_first()
            }
            Cmd::DevicePower(i) => self.power(i, cx),
            Cmd::Kind(kind) => {
                if let Some(b) = self.band_mut() {
                    b.kind = kind;
                    if !kind.has_gain() {
                        b.gain = 0.
                    }
                    self.touch(cx);
                    self.commit()
                }
            }
            Cmd::BandPower => {
                if let Some(b) = self.band_mut() {
                    b.on = !b.on;
                    self.touch(cx);
                    self.commit()
                }
            }
            Cmd::Nudge(field, by) => {
                self.nudge(field, by);
                self.touch(cx);
                self.commit()
            }
            Cmd::Auto => {
                let c = &mut self.chains[self.cur];
                c.auto = !c.auto;
                self.touch(cx);
                self.commit()
            }
            Cmd::Primary => match self.link {
                _ if self.dir.is_none() => cx.open_url("https://equalizerapo.com/"),
                Link::Live => self.power(self.cur, cx),
                _ => self.take_over(),
            },
            Cmd::TakeOver => self.take_over(),
            Cmd::HandBack => {
                if self.config(apo::hand_back) {
                    self.say("Ravelin no longer changes the sound")
                }
            }
            Cmd::CopyPeace => {
                let file = self.dir.as_ref().map(|d| apo::read(&d.join(apo::PEACE)));
                match file {
                    Some(Ok(text)) => {
                        self.chains = arrange(apo::parse(&text), &self.devices);
                        self.cur = self.cur.min(self.chains.len() - 1);
                        self.apply(cx);
                        self.commit();
                        self.select_first();
                        self.close_panel();
                        self.say("Copied every device from Peace. Undo brings your settings back.")
                    }
                    _ => self.fail("Peace has no settings to copy"),
                }
            }
            Cmd::Tray => {
                self.cfg.tray = !self.cfg.tray;
                self.save_settings()
            }
            Cmd::Folder => {
                if let Some(dir) = &self.dir {
                    cx.open_with_system(dir)
                }
            }
            Cmd::Install => {
                if let Some(dir) = apo::install_dir() {
                    cx.open_with_system(&dir.join("DeviceSelector.exe"))
                }
            }
            Cmd::Quit => {
                let _ = self.tx.try_send(Event::Quit);
            }
        }
        cx.notify()
    }
    fn power(&mut self, i: usize, cx: &mut Context<Self>) {
        self.chains[i].on = !self.chains[i].on;
        self.apply(cx);
        self.commit()
    }
    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        self.power(self.cur, cx)
    }
    fn import(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        self.close_panel();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = this.update(cx, |this, cx| {
                    if let Some(path) = paths.first() {
                        this.use_preset(path, cx)
                    }
                    cx.notify()
                });
            }
        })
        .detach()
    }

    pub fn value(&self, field: Field) -> String {
        use apo::num;
        let band = self.selected();
        match field {
            Field::Freq => band.map(|b| num(b.freq, 1)),
            Field::Gain => band.map(|b| num(b.gain, 2)),
            Field::Quality => band.map(|b| num(b.q, 3)),
            Field::Preamp => Some(num(self.chain().sides[self.side].preamp, 2)),
            Field::Name => None,
        }
        .unwrap_or_default()
    }
    fn edit_field(&mut self, field: Field, value: String) {
        self.field = Some(field);
        self.caret = Caret::all(&value);
        self.draft = value;
        self.scroll = px(0.);
        self.selecting = false
    }
    pub fn click_field(&mut self, field: Field, at: usize, e: &MouseDownEvent, cx: &mut Context<Self>) {
        if self.field != Some(field) {
            self.commit_field(cx);
            return self.edit_field(field, self.value(field));
        }
        match e.click_count {
            1 => {
                self.caret.go(at, e.modifiers.shift);
                self.selecting = true
            }
            _ => self.caret = Caret::all(&self.draft),
        }
    }
    /// Uses what was typed. The preset name stays open until it is saved or cancelled.
    pub fn commit_field(&mut self, cx: &mut Context<Self>) {
        let Some(field) = self.field.filter(|f| *f != Field::Name) else {
            return;
        };
        self.field = None;
        if self.draft == self.value(field) {
            return;
        }
        let Some(v) = number(&self.draft) else {
            return self.fail("Type a number");
        };
        if field == Field::Preamp {
            self.chains[self.cur].auto &= self.side != 0;
            self.side_mut().preamp = (v * 100.).round().clamp(-3000., 3000.) / 100.
        } else if let Some(b) = self.band_mut() {
            match field {
                Field::Freq => b.freq = v,
                Field::Gain if b.kind.has_gain() => b.gain = v,
                Field::Quality => b.q = v,
                _ => return,
            }
            b.settle()
        }
        self.touch(cx);
        self.commit()
    }
    pub fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let ctrl = (k.modifiers.control || k.modifiers.platform) && !k.modifiers.alt;
        let shift = k.modifiers.shift;
        if let Some(field) = self.field {
            match k.key.as_str() {
                "enter" if field == Field::Name => return self.command(Cmd::SavePreset, w, cx),
                "enter" => self.commit_field(cx),
                "escape" if field == Field::Name => self.close_panel(),
                "escape" => self.field = None,
                "tab" if field != Field::Name => {
                    let order = [Field::Freq, Field::Gain, Field::Quality, Field::Preamp];
                    let i = order.iter().position(|f| *f == field).unwrap_or(0);
                    let next = order[(i + if shift { 3 } else { 1 }) % 4];
                    self.commit_field(cx);
                    self.edit_field(next, self.value(next))
                }
                "c" | "x" if ctrl => {
                    let r = self.caret.range();
                    if !r.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(self.draft[r].into()));
                        if k.key == "x" {
                            self.caret.insert(&mut self.draft, "")
                        }
                    }
                }
                "v" if ctrl => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        let line = text.lines().next().unwrap_or_default().to_owned();
                        self.caret.insert(&mut self.draft, &line)
                    }
                }
                _ => {
                    self.confirm = None;
                    self.caret.key(&mut self.draft, k, false)
                }
            }
            return cx.notify();
        }
        let fine = if shift { 0.1 } else { 0.5 };
        let cmd = match k.key.as_str() {
            "z" if ctrl && shift => Cmd::Redo,
            "z" if ctrl => Cmd::Undo,
            "y" if ctrl => Cmd::Redo,
            "b" if ctrl && self.link == Link::Live => Cmd::Primary,
            "s" if ctrl => Cmd::Show(Panel::Save),
            "o" if ctrl => Cmd::Import,
            "n" if ctrl => Cmd::Add,
            "escape" if self.panel != Panel::None => Cmd::Show(Panel::None),
            _ if self.panel != Panel::None || ctrl => return,
            "delete" | "backspace" => Cmd::Remove,
            "space" => Cmd::BandPower,
            "up" => Cmd::Nudge(Field::Gain, fine),
            "down" => Cmd::Nudge(Field::Gain, -fine),
            "left" | "right" => {
                if let Some(last) = self.bands().len().checked_sub(1) {
                    let i = self.band.unwrap_or(0);
                    let next = if k.key == "left" { i.saturating_sub(1) } else { i + 1 };
                    self.band = Some(next.min(last));
                    cx.notify()
                }
                return;
            }
            _ => return,
        };
        self.command(cmd, w, cx)
    }

    /// The band whose handle is under the pointer.
    fn hit(&self, at: Point<Pixels>) -> Option<usize> {
        let distance = |b: &Band| {
            let dx = f32::from(self.plot.x(b.freq) - at.x);
            let dy = f32::from(self.plot.y(b.gain) - at.y);
            dx.hypot(dy)
        };
        let all = self.bands().iter().map(distance).enumerate();
        all.filter(|(_, d)| *d < 13.).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }
    pub fn press_graph(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) {
        let hit = self.hit(e.position);
        if e.button == MouseButton::Right {
            if hit.is_some() {
                self.band = hit;
                if let Some(b) = self.band_mut() {
                    b.on = !b.on
                }
                self.touch(cx);
                self.commit()
            }
        } else if let Some(i) = hit {
            self.band = hit;
            let b = self.bands()[i];
            if e.click_count == 2 {
                self.reset(Slot::Band(i), cx)
            } else {
                let center = point(self.plot.x(b.freq), self.plot.y(b.gain));
                self.drag = Some(Drag::Handle(i, center - e.position))
            }
        } else if e.click_count == 2 {
            let gain = (self.plot.db(e.position.y) * 10.).round() / 10.;
            self.add(tidy(self.plot.freq(e.position.x)), gain, cx)
        }
        cx.notify()
    }
    pub fn press_fader(&mut self, slot: Slot, track: Bounds<Pixels>, e: &MouseDownEvent, cx: &mut Context<Self>) {
        if let Slot::Band(i) = slot {
            self.band = Some(i);
            if !self.bands()[i].kind.has_gain() {
                return cx.notify();
            }
        }
        if e.click_count == 2 {
            self.reset(slot, cx);
            return cx.notify();
        }
        let thumb = Plot { area: track, range: self.plot.range }.y(self.level(slot));
        // A click away from the thumb brings it to the pointer.
        let off = thumb - e.position.y;
        let near = f32::from(off).abs() < 8.;
        self.drag = Some(Drag::Fader(slot, track, if near { off } else { px(0.) }));
        if !near {
            self.motion(e.position, e.modifiers, cx)
        }
        cx.notify()
    }
    pub fn level(&self, slot: Slot) -> f64 {
        match slot {
            Slot::Preamp => self.chain().sides[self.side].preamp,
            Slot::Band(i) => self.bands()[i].gain,
        }
    }
    fn set_level(&mut self, slot: Slot, db: f64) {
        let db = (db * 10.).round() / 10.;
        let db = if db == 0. { 0. } else { db };
        match slot {
            Slot::Preamp => {
                self.chains[self.cur].auto &= self.side != 0;
                self.side_mut().preamp = db
            }
            Slot::Band(i) => self.side_mut().bands[i].gain = db,
        }
    }
    fn reset(&mut self, slot: Slot, cx: &mut Context<Self>) {
        self.drag = None;
        self.set_level(slot, 0.);
        self.touch(cx);
        self.commit()
    }
    pub fn motion(&mut self, at: Point<Pixels>, keys: Modifiers, cx: &mut Context<Self>) {
        let range = self.plot.range;
        match self.drag {
            Some(Drag::Fader(slot, track, off)) => {
                let db = Plot { area: track, range }.db(at.y + off);
                self.set_level(slot, db.clamp(-range, range))
            }
            Some(Drag::Handle(i, off)) if i < self.bands().len() => {
                let (to, plot) = (at + off, self.plot);
                if self.bands()[i].kind.has_gain() {
                    self.set_level(Slot::Band(i), plot.db(to.y).clamp(-range, range))
                }
                // Shift changes only the gain.
                if !keys.shift {
                    let b = &mut self.side_mut().bands[i];
                    b.freq = tidy(plot.freq(to.x));
                    b.settle()
                }
            }
            _ => return,
        }
        self.touch(cx)
    }
    pub fn release(&mut self, cx: &mut Context<Self>) {
        self.selecting = false;
        if self.drag.take().is_some() {
            self.commit();
            cx.notify()
        }
    }
    /// Scrolling over the graph changes how wide the selected band is.
    pub fn wheel(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) {
        let up = e.delta.pixel_delta(px(20.)).y;
        if up == px(0.) {
            return;
        }
        if let Some(i) = self.hit(e.position) {
            self.band = Some(i)
        }
        if let Some(b) = self.band_mut() {
            b.q *= if up > px(0.) { 1.1 } else { 1. / 1.1 };
            b.settle();
            self.touch(cx);
            self.commit()
        }
    }
}
/// Rounds a frequency the way people write them: three digits, and no fractions above 100.
fn tidy(freq: f64) -> f64 {
    let step = 10f64.powf(freq.max(1.).log10().floor() - 2.).max(0.1);
    (freq / step).round() * step
}

#[cfg(test)]
mod tests {
    // GPUI has its own `test` attribute, so do not import everything.
    use super::{arrange, number, tidy, Chain, Device, Plot};
    use gpui::{point, px, size, Bounds};
    #[test]
    fn reads_typed_numbers() {
        for (text, v) in [("2.5k", 2500.), ("-3 dB", -3.), ("0,7", 0.7), (" 80 Hz", 80.), ("1 kHz", 1000.), ("−2", -2.)] {
            assert_eq!(number(text), Some(v), "{text}");
        }
        for text in ["", "abc", "inf", "nan", "1 2"] {
            assert_eq!(number(text), None, "{text}");
        }
    }
    #[test]
    fn rounds_frequencies() {
        for (from, to) in [(1234.5, 1230.), (87.66, 87.7), (15678., 15700.), (432.4, 432.)] {
            assert!((tidy(from) - to).abs() < 1e-6, "{from}");
        }
    }
    #[test]
    fn places_devices_first_and_keeps_unknown_ones() {
        let d = |name: &str, guid: &str| Device {
            guid: guid.into(),
            kind: "Headphones".into(),
            name: name.into(),
            capture: false,
            connected: true,
        };
        let devices = [d("New", "{1}"), d("MOMENTUM 4", "{2}")];
        let all = Chain::new("all");
        let mut known = Chain::new("Headphones MOMENTUM 4");
        known.sides[0].preamp = -6.;
        let gone = Chain::new("Old DAC");
        let out = arrange(vec![all.clone(), gone.clone(), known.clone()], &devices);
        assert_eq!(out, [Chain::flat("Headphones New {1}"), known, gone, all]);
    }
    #[test]
    fn plots_both_ways() {
        let p = Plot {
            area: Bounds::new(point(px(10.), px(20.)), size(px(600.), px(240.))),
            range: 12.,
        };
        assert_eq!(p.x(20.), px(10.));
        assert_eq!(p.y(12.), px(20.));
        assert!((p.freq(p.x(1000.)) - 1000.).abs() < 0.1);
        assert!((p.db(p.y(-7.3)) + 7.3).abs() < 1e-3);
    }
}
