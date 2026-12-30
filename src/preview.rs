//! Drives the real window with mouse and key events, checks the files it writes, and
//! saves pictures of it. Run on a copy of the configuration:
//! `RAVELIN_CONFIG_DIR=<copy> cargo run --features preview -- --preview`
use crate::{
    apo::{self, Link},
    app::{App, Cmd, Panel},
};
use gpui::{prelude::*, *};
use std::{path::PathBuf, time::Duration};

struct Driver<'a> {
    window: WindowHandle<App>,
    view: Entity<App>,
    cx: &'a mut AsyncApp,
}
impl Driver<'_> {
    async fn wait(&mut self, ms: u64) {
        let timer = self.cx.background_executor().timer(Duration::from_millis(ms));
        timer.await
    }
    async fn send(&mut self, event: impl InputEvent) {
        let event = event.to_platform_input();
        self.window
            .update(self.cx, |_, w, cx| cx.defer({
                let handle = w.window_handle();
                move |cx| {
                    let _ = handle.update(cx, |_, w, cx| w.dispatch_event(event, cx));
                }
            }))
            .unwrap();
        self.wait(35).await
    }
    async fn press(&mut self, at: Point<Pixels>, clicks: usize) {
        self.send(MouseMoveEvent { position: at, ..Default::default() }).await;
        self.send(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            click_count: clicks,
            ..Default::default()
        })
        .await
    }
    async fn lift(&mut self, at: Point<Pixels>, clicks: usize) {
        self.send(MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            click_count: clicks,
            ..Default::default()
        })
        .await
    }
    async fn click(&mut self, at: Point<Pixels>, clicks: usize) {
        self.press(at, clicks).await;
        self.lift(at, clicks).await
    }
    async fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        self.press(from, 1).await;
        for i in 1..=4 {
            let position = from + (to - from) * (i as f32 / 4.);
            self.send(MouseMoveEvent {
                position,
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            })
            .await
        }
        self.lift(to, 1).await
    }
    async fn key(&mut self, key: &'static str) {
        let keystroke = Keystroke::parse(key).unwrap();
        self.send(KeyDownEvent {
            keystroke: if key.chars().count() == 1 {
                Keystroke { key_char: Some(key.into()), ..keystroke }
            } else {
                keystroke
            },
            is_held: false,
            prefer_character_input: false,
        })
        .await
    }
    async fn command(&mut self, cmd: Cmd) {
        self.window.update(self.cx, |v, w, cx| v.command(cmd, w, cx)).unwrap();
        self.wait(60).await
    }
    fn read<T>(&mut self, f: impl FnOnce(&App) -> T) -> T {
        self.cx.update(|cx| f(self.view.read(cx)))
    }
    async fn picture(&mut self, name: &str) {
        self.wait(120).await;
        std::fs::create_dir_all("preview").unwrap();
        let shot = self.window.update(self.cx, |_, w, _| w.render_to_image().unwrap());
        shot.unwrap().save(format!("preview/{name}.png")).unwrap()
    }
}

pub async fn run(window: WindowHandle<App>, view: Entity<App>, cx: &mut AsyncApp) {
    let mut d = Driver { window, view, cx };
    let dir = PathBuf::from(std::env::var_os("RAVELIN_CONFIG_DIR").unwrap());
    let ours = dir.join(apo::FILE);
    d.wait(400).await;

    // Until it takes over, Ravelin shows what Peace applies and writes nothing.
    assert_eq!(d.read(|v| v.link), Link::Peace);
    let headphones = d.read(|v| v.chains.iter().position(|c| c.device.contains("MOMENTUM")));
    d.command(Cmd::Device(headphones.expect("no headphones in this configuration"))).await;
    d.picture("dark").await;
    let before = d.read(|v| v.chain().clone());
    assert_eq!(before.sides[0].bands.len(), 8);
    d.key("up").await;
    d.wait(120).await;
    assert!(!ours.exists(), "wrote a file before taking over");
    d.key("ctrl-z").await;
    assert_eq!(d.read(|v| v.chain().clone()), before);

    // Taking over keeps the sound the same.
    d.command(Cmd::Primary).await;
    assert_eq!(d.read(|v| v.link), Link::Live);
    let saved = |path: &PathBuf| {
        let mut chains = apo::parse(&apo::read(path).unwrap());
        chains.sort_by_key(|c| c.device.clone());
        chains
    };
    let peace = saved(&dir.join("peace.txt"));
    assert_eq!(saved(&ours), peace, "the sound changed on taking over");

    // Drag a handle on the graph.
    let (plot, band) = d.read(|v| (v.plot, v.bands()[4]));
    let from = point(plot.x(band.freq), plot.y(band.gain));
    d.drag(from, point(plot.x(1000.), plot.y(6.))).await;
    d.wait(120).await;
    let moved = d.read(|v| v.bands()[4]);
    assert!((moved.gain - 6.).abs() < 0.2 && (moved.freq - 1000.).abs() < 12., "{moved:?}");
    let on_disk = saved(&ours);
    let chain = on_disk.iter().find(|c| c.device.contains("MOMENTUM")).unwrap();
    assert_eq!(chain.sides[0].bands[4], moved, "the drag was not saved");
    d.picture("dragged").await;
    d.key("ctrl-z").await;
    assert_eq!(d.read(|v| v.bands()[4]), band, "one undo should cover the whole drag");

    // Double-click an empty place to add a band, type its frequency, then delete it.
    let count = d.read(|v| v.bands().len());
    let empty = point(plot.x(12000.), plot.y(-9.));
    d.click(empty, 1).await;
    d.click(empty, 2).await;
    assert_eq!(d.read(|v| v.bands().len()), count + 1);
    d.key("shift-up").await;
    assert!((d.read(|v| v.selected().unwrap().gain) + 8.9).abs() < 0.11);
    d.key("delete").await;
    assert_eq!(d.read(|v| v.bands().len()), count);

    // The first fader is at a known place: bottom left, above the status bar and footer.
    let height = d.window.update(d.cx, |_, w, _| w.viewport_size().height).unwrap();
    let fader = point(px(7. + 47. + 9. + 23.), height - px(84. + 104.));
    let gain = d.read(|v| v.bands()[0].gain);
    d.drag(fader, fader - point(px(0.), px(30.))).await;
    let after = d.read(|v| v.bands()[0].gain);
    assert!(after > gain + 2., "the fader moved from {gain} to {after}");

    // Clipping protection follows the loudest point.
    d.command(Cmd::Auto).await;
    let peak = d.read(App::peak);
    assert!((-0.15..=0.01).contains(&peak), "peak is {peak}");
    d.command(Cmd::Auto).await;

    // Switch the device off with the keyboard. Its commands must not apply.
    d.key("ctrl-b").await;
    d.wait(120).await;
    assert!(!saved(&ours).iter().find(|c| c.device.contains("MOMENTUM")).unwrap().on);
    d.picture("off").await;
    d.key("ctrl-b").await;

    // Presets: open the menu, use one from Peace, then save under a new name.
    d.command(Cmd::Show(Panel::Presets)).await;
    let classic = dir.join("Classic.peace");
    d.command(Cmd::Preset(classic)).await;
    d.command(Cmd::Show(Panel::Presets)).await;
    d.picture("presets").await;
    assert_eq!(d.read(|v| v.chain().preset.clone()).as_deref(), Some("Classic"));
    d.key("escape").await;
    d.key("ctrl-s").await;
    for c in ["m", "i", "n", "e"] {
        d.key(c).await
    }
    d.picture("save").await;
    d.key("enter").await;
    assert!(dir.join("Ravelin").join("mine.txt").exists());

    // Extra bands on one channel.
    d.command(Cmd::Side(1)).await;
    d.command(Cmd::Add).await;
    d.key("down").await;
    d.command(Cmd::Side(0)).await;
    d.wait(120).await;
    assert!(apo::read(&ours).unwrap().contains("Channel: L"));

    // Other looks and the microphone.
    d.command(Cmd::PickTheme("Light")).await;
    let mic = d.read(|v| v.chains.iter().position(|c| c.device.contains("fifine Microphone Mic")));
    d.command(Cmd::Device(mic.unwrap())).await;
    d.picture("light").await;
    d.command(Cmd::PickTheme("Carbon")).await;
    d.command(Cmd::Show(Panel::Settings)).await;
    d.picture("settings").await;
    d.key("escape").await;

    // Handing back restores config.txt exactly.
    d.command(Cmd::HandBack).await;
    let now = std::fs::read(dir.join("config.txt")).unwrap();
    assert_eq!(now, std::fs::read(dir.join("config.before-ravelin.txt")).unwrap());

    // A restart after that must bring back Ravelin's own settings, not Peace's.
    let own = d.read(|v| v.chains.clone());
    let again = d.cx.update(|cx| {
        let (tx, _) = async_channel::unbounded();
        cx.new(|cx| App::new(tx, cx))
    });
    d.cx.update(|cx| assert_eq!(again.read(cx).chains, own));
    d.command(Cmd::CopyPeace).await;
    let copied = d.read(|v| v.chains.iter().find(|c| c.device == before.device).cloned());
    assert_eq!(copied.unwrap(), before);
    d.key("ctrl-z").await;
    assert_eq!(d.read(|v| v.chains.clone()), own);

    // The smallest window.
    d.window.update(d.cx, |_, w, _| w.resize(size(px(640.), px(520.)))).unwrap();
    d.wait(200).await;
    d.picture("small").await;
    println!("Every check passed")
}
