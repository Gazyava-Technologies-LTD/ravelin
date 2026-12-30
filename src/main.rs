#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod apo;
mod app;
mod eq;
mod icons;
mod presets;
#[cfg(feature = "preview")]
mod preview;
mod text;
mod tray;
mod ui;
use app::{App as View, Bus, Event};
use gpui::{prelude::*, *};
use std::{borrow::Cow, future::Future, time::Duration};

struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(icons::get(path).map(|svg| Cow::Borrowed(svg.as_bytes())))
    }
    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(vec![])
    }
}
async fn show(cx: &mut AsyncApp, view: Entity<View>, tx: Bus) -> anyhow::Result<WindowHandle<View>> {
    let bounds = cx.update(|cx| Bounds::centered(None, size(px(1090.), px(702.)), cx));
    cx.open_window(
        WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("Ravelin".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(640.), px(520.))),
            app_id: Some("app.ravelin.desktop".into()),
            ..Default::default()
        },
        move |w, cx| {
            w.on_window_should_close(cx, move |_, _| {
                let _ = tx.try_send(Event::Dismiss);
                false
            });
            w.focus(&view.read(cx).focus.clone(), cx);
            view
        },
    )
    .await
}
/// Two copies would overwrite each other's file, so a second one only asks the
/// first to show its window.
fn first() -> Option<std::fs::File> {
    let dir = std::env::temp_dir();
    let lock = std::fs::File::create(dir.join("ravelin.lock")).ok()?;
    if lock.try_lock().is_ok() {
        let _ = std::fs::remove_file(dir.join("ravelin.show"));
        return Some(lock);
    }
    let _ = std::fs::write(dir.join("ravelin.show"), "");
    None
}

fn main() {
    let preview = cfg!(feature = "preview") && std::env::args().any(|s| s == "--preview");
    let trial = std::env::var_os("RAVELIN_CONFIG_DIR").is_some();
    assert!(!preview || trial, "Set RAVELIN_CONFIG_DIR to a copy first");
    let _lock = if trial {
        None
    } else {
        match first() {
            Some(lock) => Some(lock),
            None => return,
        }
    };
    gpui_platform::application().with_assets(Assets).run(move |cx| {
        cx.set_quit_mode(QuitMode::Explicit);
        let (tx, rx) = async_channel::unbounded();
        let view = cx.new(|cx| View::new(tx.clone(), cx));
        cx.spawn(async move |cx: &mut AsyncApp| {
            #[cfg(feature = "preview")]
            if std::env::args().any(|s| s == "--preview") {
                let window = show(cx, view.clone(), tx).await.unwrap();
                preview::run(window, view, cx).await;
                cx.update(|cx| cx.quit());
                return;
            }
            let tray = tray::start(tx.clone()).ok();
            let mut shown = None;
            let mut window: Option<WindowHandle<View>> = None;
            let _ = tx.try_send(Event::Open);
            let asked = std::env::temp_dir().join("ravelin.show");
            loop {
                // Keep the tray menu in step with the window.
                if let Some(tray) = &tray {
                    let state = cx.update(|a| {
                        let v = view.read(a);
                        let on = (v.link == apo::Link::Live).then_some(v.chain().on);
                        (v.presets.clone(), v.title(v.chain()).0, on)
                    });
                    if shown.as_ref() != Some(&state) {
                        if let Ok(menu) = tray::menu(&state.0, &state.1, state.2) {
                            tray.set_menu(Some(Box::new(menu)))
                        }
                        shown = Some(state)
                    }
                }
                let timer = cx.background_executor().timer(Duration::from_secs(1));
                let next = async { rx.recv().await.ok() };
                let tick = async {
                    timer.await;
                    None
                };
                let Some(event) = race(next, tick).await else {
                    if !trial && std::fs::remove_file(&asked).is_ok() {
                        let _ = tx.try_send(Event::Open);
                    }
                    cx.update(|a| view.update(a, |v, cx| v.poll(cx)));
                    continue;
                };
                match event {
                    Event::Open => {
                        if window.is_none() {
                            match show(cx, view.clone(), tx.clone()).await {
                                Ok(h) => window = Some(h),
                                Err(e) => {
                                    eprintln!("Cannot open Ravelin: {e}");
                                    break;
                                }
                            }
                        }
                        let _ = window.unwrap().update(cx, |_, w, _| w.activate_window());
                    }
                    Event::Dismiss => {
                        if tray.is_none() || !cx.update(|a| view.read(a).cfg.tray) {
                            break;
                        }
                        if let Some(h) = window.take() {
                            let _ = h.update(cx, |v, w, cx| {
                                v.commit_field(cx);
                                v.close_panel();
                                w.remove_window()
                            });
                        }
                    }
                    Event::Toggle => cx.update(|a| {
                        view.update(a, |v, cx| v.toggle(cx));
                    }),
                    Event::Preset(path) => cx.update(|a| {
                        view.update(a, |v, cx| {
                            v.use_preset(&path, cx);
                            cx.notify()
                        })
                    }),
                    Event::Quit => break,
                }
            }
            cx.update(|a| {
                view.update(a, |v, cx| {
                    v.commit_field(cx);
                    v.write()
                });
                a.quit()
            });
        })
        .detach();
    });
}
/// Finishes with whichever is ready first. Events win over the timer.
async fn race<T>(a: impl Future<Output = T>, b: impl Future<Output = T>) -> T {
    let (mut a, mut b) = (std::pin::pin!(a), std::pin::pin!(b));
    std::future::poll_fn(|cx| match a.as_mut().poll(cx) {
        std::task::Poll::Pending => b.as_mut().poll(cx),
        ready => ready,
    })
    .await
}
