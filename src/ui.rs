//! Draws the window. The palettes, spacing and components are Redan's.
use crate::{
    apo::{num, Chain, Link, SIDES},
    app::{App, Cmd, Field, Panel, Plot, Slot},
    eq::{Band, Kind, Side},
};
use gpui::{prelude::*, *};

pub const THEMES: [&str; 6] = [
    "Carbon",
    "Graphite",
    "Gruvbox",
    "Catppuccin",
    "Nord",
    "Light",
];
const SIDE: f32 = 236.;

#[derive(Clone, Copy)]
struct Palette {
    base: u32,
    panel: u32,
    line: u32,
    fg: u32,
    muted: u32,
    accent: u32,
    blue: u32,
}
fn palette(theme: &str) -> Palette {
    let [base, panel, line, fg, muted, accent, blue] = match theme {
        "Gruvbox" => [
            0x1d2021, 0x282828, 0x504945, 0xebdbb2, 0xbdae93, 0xfe8019, 0x83a598,
        ],
        "Catppuccin" => [
            0x181825, 0x1e1e2e, 0x45475a, 0xcdd6f4, 0xa6adc8, 0xf5c2e7, 0x89b4fa,
        ],
        "Nord" => [
            0x242933, 0x2e3440, 0x434c5e, 0xeceff4, 0xb8c6d9, 0xebcb8b, 0x88c0d0,
        ],
        "Graphite" => [
            0x111113, 0x202023, 0x37373e, 0xe9eaef, 0xb4b4bd, 0x93c4ff, 0xbcb4ff,
        ],
        "Light" => [
            0xeff1f4, 0xffffff, 0xcfd4db, 0x252932, 0x505967, 0xbc4826, 0x2051a1,
        ],
        _ => [
            0x121417, 0x191c20, 0x30353c, 0xe0e7ee, 0xabb6c3, 0xf8997b, 0x9cc5fb,
        ],
    };
    Palette {
        base,
        panel,
        line,
        fg,
        muted,
        accent,
        blue,
    }
}
fn alpha(color: u32, a: u32) -> Rgba {
    rgba((color << 8) | a)
}
fn row() -> Div {
    div().flex().items_center().flex_none().gap(px(3.))
}
fn col() -> Div {
    div().flex().flex_col()
}
fn space() -> Div {
    div().flex_1()
}
fn icon(name: &'static str) -> Svg {
    svg().path(name).size(px(14.)).flex_none()
}
fn mono() -> Div {
    div().font_family("Consolas")
}
fn separator(p: Palette) -> Div {
    div().bg(rgb(p.line)).h(px(16.)).w(px(1.)).mx(px(5.))
}
fn movable(area: Div) -> Div {
    area.window_control_area(WindowControlArea::Drag)
}
/// Redan's three bars, standing up like faders.
fn logo(unit: f32, p: Palette) -> Div {
    row()
        .items_end()
        .gap(px(unit))
        .children([6., 4.5, 6.].map(|len| {
            div()
                .rounded(px(unit / 3.))
                .w(px(unit))
                .h(px(unit * len))
                .bg(rgb(p.accent))
        }))
}
fn signed(db: f64) -> String {
    let s = num(db, 1);
    if db > 0. && s != "0" {
        format!("+{s}")
    } else {
        s.replace('-', "−")
    }
}
fn short(freq: f64) -> String {
    if freq >= 1000. {
        format!("{}k", num(freq / 1000., 2))
    } else {
        num(freq, 1)
    }
}
fn label(text: &str, color: u32, w: &mut Window) -> ShapedLine {
    let style = w.text_style();
    let run = TextRun {
        len: text.len(),
        font: style.font(),
        color: rgb(color).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = style.font_size.to_pixels(w.rem_size());
    w.text_system().shape_line(text.to_owned().into(), size, &[run], None)
}

impl App {
    #[allow(clippy::too_many_arguments)]
    fn button(
        &self,
        id: impl Into<SharedString>,
        sym: &'static str,
        label: &str,
        hint: &'static str,
        on: bool,
        cmd: Cmd,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = palette(&self.cfg.theme);
        let ink = if on {
            p.accent
        } else if label.is_empty() {
            p.muted
        } else {
            p.fg
        };
        row()
            .id(id.into())
            .justify_center()
            .h(px(25.))
            .gap(px(6.))
            .rounded(px(3.))
            .px(px(if label.is_empty() { 7. } else { 8. }))
            .cursor_pointer()
            .text_color(rgb(ink))
            .when(on, |b| {
                b.bg(rgb(p.base)).border_1().border_color(rgb(p.accent))
            })
            .hover(move |b| b.bg(rgb(p.line)))
            .when(!sym.is_empty(), |b| b.child(icon(sym).text_color(rgb(ink))))
            .when(!label.is_empty(), |b| {
                b.child(div().truncate().child(label.to_owned()))
            })
            .on_hover(cx.listener(move |this, over, _, cx| {
                this.hover = if *over { hint.into() } else { String::new() };
                cx.notify()
            }))
            .on_click(cx.listener(move |this, _, w, cx| this.command(cmd.clone(), w, cx)))
    }
    fn text_field(&self, name: Field, p: Palette, cx: &mut Context<Self>) -> Div {
        const INSET: Pixels = px(8.);
        let editing = self.field == Some(name);
        let caret = self.caret;
        let value = if editing {
            self.draft.clone()
        } else {
            self.value(name)
        };
        let marks = editing.then(|| {
            let r = caret.range();
            [r.start, r.end, caret.head]
        });
        let view = cx.entity();
        let input = canvas(
            {
                let view = view.clone();
                move |b, w, cx| {
                    let line = label(&value, p.fg, w);
                    let marks = marks.map(|m| m.map(|i| line.x_for_index(i)));
                    let scroll = marks.map_or(px(0.), |[_, _, head]| {
                        // Leave room for the cursor itself after the last character.
                        let room = b.size.width - INSET * 2. - px(2.);
                        view.update(cx, |this, _| {
                            this.scroll = this
                                .scroll
                                .min(line.width() - room)
                                .min(head)
                                .max(head - room)
                                .max(px(0.));
                            this.scroll
                        })
                    });
                    let hitbox = w.insert_hitbox(b, HitboxBehavior::Normal);
                    (line, marks, scroll, hitbox)
                }
            },
            move |b, (line, marks, scroll, hitbox), w, cx| {
                w.set_cursor_style(CursorStyle::IBeam, &hitbox);
                let height = w.line_height();
                let origin = point(
                    b.left() + INSET - scroll,
                    b.top() + (b.size.height - height) / 2.,
                );
                let inner = Bounds::from_corners(
                    point(b.left() + INSET, b.top()),
                    point(b.right() - INSET, b.bottom()),
                );
                w.with_content_mask(Some(ContentMask { bounds: inner }), |w| {
                    let bar =
                        |x, width| Bounds::new(origin + point(x, px(0.)), size(width, height));
                    if let Some([start, end, _]) = marks {
                        w.paint_quad(fill(bar(start, end - start), alpha(p.blue, 80)));
                    }
                    let _ = line.paint(origin, height, TextAlign::Left, None, w, cx);
                    if let Some([_, _, head]) = marks {
                        w.paint_quad(fill(bar(head, px(1.)), rgb(p.accent)));
                    }
                });
                let index = move |x: Pixels| line.closest_index_for_x(x - origin.x);
                w.on_mouse_event({
                    let (view, index) = (view.clone(), index.clone());
                    move |e: &MouseDownEvent, phase, w, cx| {
                        if phase.bubble()
                            && e.button == MouseButton::Left
                            && hitbox.is_hovered_at(e.position, w)
                        {
                            // The window closes the open field on any other click.
                            cx.stop_propagation();
                            view.update(cx, |this, cx| {
                                let at = index(e.position.x);
                                this.click_field(name, at, e, cx);
                                cx.notify()
                            })
                        }
                    }
                });
                if editing {
                    w.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                        if phase.bubble() {
                            view.update(cx, |this, cx| {
                                this.selecting &= e.pressed_button == Some(MouseButton::Left);
                                if this.selecting {
                                    this.caret.go(index(e.position.x), true);
                                    cx.notify()
                                }
                            })
                        }
                    });
                }
            },
        );
        mono()
            .flex_none()
            .h(px(25.))
            .rounded(px(3.))
            .bg(rgb(p.base))
            .border_1()
            .border_color(rgb(if editing { p.accent } else { p.base }))
            .child(input.size_full())
    }

    fn graph(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let range = self.plot.range;
        let on = self.chain().on;
        let heard = |side: usize| -> Vec<Side> { self.heard(side).into_iter().cloned().collect() };
        let main = heard(self.side);
        // On the shared tab, show the other channels too if they differ.
        let others: Vec<_> = [1, 2]
            .into_iter()
            .filter(|i| self.side == 0 && !self.chain().sides[*i].is_empty())
            .map(|i| (heard(i), if i == 1 { p.blue } else { p.muted }))
            .collect();
        let bands = self.bands().to_vec();
        let selected = self.band;
        let paint = move |b: Bounds<Pixels>, _: (), w: &mut Window, cx: &mut gpui::App| {
            let area = Bounds::from_corners(
                point(b.left() + px(38.), b.top() + px(14.)),
                point(b.right() - px(16.), b.bottom() - px(24.)),
            );
            let plot = Plot { area, range };
            view.update(cx, |this, _| this.plot.area = area);
            let line = |a: Point<Pixels>, s: Size<Pixels>, c: Rgba| fill(Bounds::new(a, s), c);
            let height = w.line_height();
            for f in [20., 50., 100., 200., 500., 1000., 2000., 5000., 10000., 20000.] {
                let x = plot.x(f);
                let faint = alpha(p.line, 130);
                w.paint_quad(line(point(x, area.top()), size(px(1.), area.size.height), faint));
                let text = label(&short(f), p.muted, w);
                let at = point(x - text.width() / 2., area.bottom() + px(4.));
                let _ = text.paint(at, height, TextAlign::Left, None, w, cx);
            }
            for i in -2..=2 {
                let db = range / 2. * i as f64;
                let y = plot.y(db);
                let c = alpha(p.line, if i == 0 { 255 } else { 130 });
                w.paint_quad(line(point(area.left(), y), size(area.size.width, px(1.)), c));
                let text = label(&signed(db), p.muted, w);
                let at = point(area.left() - px(8.) - text.width(), y - height / 2.);
                let _ = text.paint(at, height, TextAlign::Left, None, w, cx);
            }
            let steps = (f32::from(area.size.width) / 1.5).max(2.) as usize;
            let trace = |level: &dyn Fn(f64) -> f64| -> Vec<Point<Pixels>> {
                (0..=steps)
                    .map(|i| {
                        let x = area.left() + area.size.width * (i as f32 / steps as f32);
                        // Keep steep cuts near the graph, so the line stays precise.
                        let db = level(plot.freq(x)).clamp(-range * 2., range * 2.);
                        point(x, plot.y(db))
                    })
                    .collect()
            };
            let stroke = |points: &[Point<Pixels>], width: f32, c: Rgba, w: &mut Window| {
                let mut path = PathBuilder::stroke(px(width));
                path.add_polygon(points, false);
                if let Ok(path) = path.build() {
                    w.paint_path(path, c)
                }
            };
            let flood = |points: &[Point<Pixels>], c: Rgba, w: &mut Window| {
                let zero = plot.y(0.);
                let mut all = vec![point(area.left(), zero)];
                all.extend(points);
                all.push(point(area.right(), zero));
                let mut path = PathBuilder::fill();
                path.add_polygon(&all, true);
                if let Ok(path) = path.build() {
                    w.paint_path(path, c)
                }
            };
            let ink = if on { p.accent } else { p.muted };
            w.with_content_mask(Some(ContentMask { bounds: area }), |w| {
                if let Some(b) = selected.and_then(|i| bands.get(i)).filter(|b| b.works()) {
                    flood(&trace(&|f| b.db(f)), alpha(p.blue, 34), w)
                }
                for (sides, color) in &others {
                    let points = trace(&|f| sides.iter().map(|s| s.db(f) - s.preamp).sum());
                    stroke(&points, 1.2, alpha(*color, 200), w)
                }
                let preamp: f64 = main.iter().map(|s| s.preamp).sum();
                let shape = |f: f64| main.iter().map(|s| s.db(f)).sum::<f64>() - preamp;
                // The handles sit on the shape. The thin line is what comes out after the preamp.
                if preamp != 0. {
                    stroke(&trace(&|f| shape(f) + preamp), 1., alpha(p.muted, 130), w)
                }
                let points = trace(&shape);
                flood(&points, alpha(ink, 22), w);
                stroke(&points, 2., rgb(ink), w);
            });
            for (i, b) in bands.iter().enumerate() {
                let at = point(plot.x(b.freq.clamp(20., 20000.)), plot.y(b.gain));
                let active = selected == Some(i);
                let r = px(if active { 6. } else { 4.5 });
                let color = match (active, b.on) {
                    (true, _) => p.accent,
                    (_, true) => p.fg,
                    _ => p.muted,
                };
                w.paint_quad(quad(
                    Bounds::new(at - point(r, r), size(r * 2., r * 2.)),
                    px(2.),
                    if active && b.on { rgb(p.accent) } else { rgb(p.panel) },
                    px(1.5),
                    rgb(color),
                    BorderStyle::Solid,
                ));
            }
        };
        mono()
            .text_size(px(11.))
            .flex_1()
            .min_h(px(0.))
            .bg(rgb(p.base))
            .child(canvas(|_, _, _| (), paint).size_full())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    this.commit_field(cx);
                    this.press_graph(e, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    this.commit_field(cx);
                    this.press_graph(e, cx)
                }),
            )
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| this.wheel(e, cx)))
    }

    fn fader(&self, slot: Slot, live: bool, active: bool, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let (range, db) = (self.plot.range, self.level(slot));
        canvas(
            |b, w, _| w.insert_hitbox(b, HitboxBehavior::Normal),
            move |b, hitbox, w, _| {
                // The thumb stops at the ends of the track, inside this area.
                let track = Bounds::from_corners(
                    point(b.left(), b.top() + px(5.)),
                    point(b.right(), b.bottom() - px(5.)),
                );
                let x = track.center().x;
                let plot = Plot { area: track, range };
                let (zero, y) = (plot.y(0.), plot.y(db.clamp(-range, range)));
                let bar = |top: Pixels, bottom: Pixels, width: f32| {
                    Bounds::from_corners(
                        point(x - px(width / 2.), top),
                        point(x + px(width / 2.), bottom),
                    )
                };
                w.paint_quad(fill(bar(track.top(), track.bottom(), 3.), rgb(p.line)).corner_radii(px(1.5)));
                w.paint_quad(fill(bar(zero, zero + px(1.), 13.), rgb(p.line)));
                if live {
                    let ink = if active { p.accent } else { p.blue };
                    w.paint_quad(fill(bar(zero.min(y), zero.max(y), 3.), rgb(ink)));
                    w.paint_quad(quad(
                        bar(y - px(5.), y + px(5.), 22.),
                        px(2.5),
                        rgb(if active { p.accent } else { p.panel }),
                        px(1.),
                        rgb(if active { p.accent } else { p.muted }),
                        BorderStyle::Solid,
                    ));
                }
                w.set_cursor_style(CursorStyle::ResizeUpDown, &hitbox);
                w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                    if phase.bubble()
                        && e.button == MouseButton::Left
                        && hitbox.is_hovered_at(e.position, w)
                    {
                        view.update(cx, |this, cx| {
                            this.commit_field(cx);
                            this.press_fader(slot, track, e, cx)
                        })
                    }
                });
            },
        )
        .w_full()
        .flex_1()
    }
    fn strip(&self, slot: Slot, b: Option<&Band>, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let (id, active, top, bottom, code) = match (slot, b) {
            (Slot::Band(i), Some(b)) => (
                i + 1,
                self.band == Some(i),
                format!("{:02}", i + 1),
                short(b.freq),
                b.kind.code(),
            ),
            _ => (0, false, "PRE".into(), "amp".into(), "dB"),
        };
        let live = b.is_none_or(|b| b.on && b.kind.has_gain());
        let level = match b {
            Some(b) if !b.kind.has_gain() => "–".into(),
            Some(b) if !b.on => "off".into(),
            _ => signed(self.level(slot)),
        };
        col()
            .id(id)
            .flex_none()
            .w(px(47.))
            .h_full()
            .py(px(8.))
            .items_center()
            .rounded(px(3.))
            .when(active, |s| s.bg(alpha(p.accent, 20)))
            .child(mono().text_size(px(11.)).text_color(rgb(p.muted)).child(top))
            .child(
                mono()
                    .text_size(px(12.))
                    .text_color(rgb(if active { p.accent } else { p.fg }))
                    .child(level),
            )
            .child(self.fader(slot, live, active, p, cx))
            .child(mono().text_size(px(12.)).child(bottom))
            .child(mono().text_size(px(11.)).text_color(rgb(p.muted)).child(code))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if let Slot::Band(i) = slot {
                        this.band = Some(i);
                        cx.notify()
                    }
                }),
            )
    }
    fn faders(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let bands = self.bands().to_vec();
        let empty = bands.is_empty();
        row()
            .items_stretch()
            .gap(px(0.))
            .h(px(208.))
            .px(px(7.))
            .bg(rgb(p.panel))
            .border_t_1()
            .border_color(rgb(p.line))
            .child(self.strip(Slot::Preamp, None, p, cx))
            .child(div().w(px(1.)).my(px(12.)).mx(px(4.)).bg(rgb(p.line)))
            .child(
                row()
                    .id("faders")
                    .items_stretch()
                    .gap(px(0.))
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_x_scroll()
                    .children(
                        bands
                            .iter()
                            .enumerate()
                            .map(|(i, b)| self.strip(Slot::Band(i), Some(b), p, cx)),
                    )
                    .when(empty, |r| {
                        r.items_center().justify_center().text_color(rgb(p.muted)).child(
                            if self.side == 0 {
                                "No bands. Double-click the graph to add one."
                            } else {
                                "Nothing extra on this channel. Double-click the graph to add a band."
                            },
                        )
                    }),
            )
    }

    fn device(&self, i: usize, c: &Chain, cx: &mut Context<Self>) -> impl IntoElement {
        let device = self.device_of(c);
        let sym = match device {
            Some(d) if d.capture => "Mic",
            Some(d) if d.kind.starts_with("Head") => "Headphones",
            Some(_) => "Volume",
            None => "Sliders",
        };
        let name = self.title(c).0;
        let hint = if c.on { "Turn off for this device" } else { "Turn on for this device" };
        row()
            .child(
                self.button(format!("device:{i}"), sym, &name, "Edit this device", self.cur == i, Cmd::Device(i), cx)
                    .flex_1()
                    .min_w(px(0.))
                    .justify_start(),
            )
            .child(self.button(format!("power:{i}"), "Power", "", hint, !c.on, Cmd::DevicePower(i), cx))
    }
    fn stepper(&self, title: &'static str, field: Field, by: f64, unit: &'static str, p: Palette, cx: &mut Context<Self>) -> Div {
        row()
            .child(title)
            .child(space())
            .child(self.button(format!("{title}-"), "Minus", "", "Lower", false, Cmd::Nudge(field, -by), cx))
            .child(self.text_field(field, p, cx).w(px(64.)))
            .child(self.button(format!("{title}+"), "Plus", "", "Raise", false, Cmd::Nudge(field, by), cx))
            .child(mono().w(px(16.)).text_size(px(11.)).text_color(rgb(p.muted)).child(unit))
    }
    fn inspector(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let section = || {
            col()
                .p(px(12.))
                .gap(px(8.))
                .border_t_1()
                .border_color(rgb(p.line))
                .flex_none()
        };
        let c = self.chain();
        let count = self.bands().iter().filter(|b| b.works()).count();
        let list = col().gap(px(2.)).children(
            self.chains.iter().enumerate().map(|(i, c)| self.device(i, c, cx)),
        );
        let mut content = col()
            .id("scroll-inspector")
            .overflow_y_scroll()
            .flex_1()
            .min_h(px(0.))
            .child(section().child(list).when(self.devices.is_empty(), |s| {
                s.child(
                    div()
                        .text_color(rgb(p.muted))
                        .child("Equalizer APO is not installed on any device yet."),
                )
            }))
            .child(
                section()
                    .child(
                        row()
                            .gap(px(9.))
                            .child(
                                mono()
                                    .text_size(px(24.))
                                    .line_height(px(30.))
                                    .child(format!("{count:02}")),
                            )
                            .child(icon("MoveUpRight").text_color(rgb(p.accent)))
                            .child(if count == 1 { "band shaping" } else { "bands shaping" }),
                    )
                    .child(self.stepper("Preamp", Field::Preamp, 0.5, "dB", p, cx))
                    .child(row().child("Prevent clipping").child(space()).child(self.button(
                        "auto",
                        "",
                        if c.auto { "On" } else { "Off" },
                        "Lower the preamp to match the highest boost",
                        c.auto,
                        Cmd::Auto,
                        cx,
                    ))),
            );
        if let (Some(b), Some(i)) = (self.selected(), self.band) {
            content = content.child(
                section()
                    .child(
                        row()
                            .child(format!("Band {:02}", i + 1))
                            .child(space())
                            .child(self.button("remove", "Trash2", "", "Remove this band", false, Cmd::Remove, cx))
                            .child(self.button(
                                "band-power",
                                "",
                                if b.on { "On" } else { "Off" },
                                "Turn this band on or off",
                                b.on,
                                Cmd::BandPower,
                                cx,
                            )),
                    )
                    .child(self.stepper("Frequency", Field::Freq, 1. / 12., "Hz", p, cx))
                    .when(b.kind.has_gain(), |s| s.child(self.stepper("Gain", Field::Gain, 0.5, "dB", p, cx)))
                    .child(self.stepper("Quality", Field::Quality, 0.25, "Q", p, cx))
                    .child(col().bg(rgb(p.base)).rounded(px(3.)).children(
                        Kind::ALL.chunks(2).map(|pair| {
                            row().children(pair.iter().map(|k| {
                                self.button(k.name(), "", k.name(), "Change the filter type", b.kind == *k, Cmd::Kind(*k), cx)
                                    .flex_1()
                            }))
                        }),
                    )),
            )
        }
        if !c.extra.is_empty() {
            let n = c.extra.len();
            content = content.child(section().child(div().text_color(rgb(p.muted)).child(format!(
                "{n} other {} kept as written. Not shown in the graph.",
                if n == 1 { "command" } else { "commands" }
            ))))
        }
        col()
            .w(px(SIDE))
            .h_full()
            .flex_none()
            .bg(rgb(p.panel))
            .border_l_1()
            .border_color(rgb(p.line))
            .child(
                row()
                    .h(px(31.))
                    .pl(px(12.))
                    .pr(px(7.))
                    .child("Devices")
                    .child(space())
                    .child(self.button("choose", "Plus", "", "Choose devices in Equalizer APO", false, Cmd::Install, cx)),
            )
            .child(content)
    }

    fn sheet(&self, title: &'static str, width: f32, p: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        col()
            .id(title)
            .gap(px(12.))
            .p(px(18.))
            .bg(rgb(p.panel))
            .border_1()
            .border_color(rgb(p.line))
            .rounded(px(5.))
            .w(px(width))
            .max_h(relative(0.94))
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                row()
                    .child(mono().text_size(px(16.)).child(title))
                    .child(space())
                    .child(self.button("cancel", "X", "", "Close", false, Cmd::Show(Panel::None), cx)),
            )
    }
    fn settings(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let live = matches!(self.link, Link::Live | Link::Both);
        let folder = self.dir.as_ref().map_or("Equalizer APO is not installed".into(), |d| d.display().to_string());
        self.sheet("Settings", 512., p, cx)
            .child(col().gap(px(6.)).child("Theme").child(row().flex_wrap().children(
                THEMES.map(|t| self.button(t, "", t, "Change the theme", self.cfg.theme == t, Cmd::PickTheme(t), cx)),
            )))
            .child(
                row()
                    .child("Keep in the tray when closed")
                    .child(space())
                    .child(self.button(
                        "tray",
                        "",
                        if self.cfg.tray { "On" } else { "Off" },
                        "The equalizer keeps working either way",
                        self.cfg.tray,
                        Cmd::Tray,
                        cx,
                    )),
            )
            .child(
                row()
                    .child("Equalizer APO folder")
                    .child(space())
                    .child(self.button("folder", "FolderOpen", "Open", "Open the folder", false, Cmd::Folder, cx))
                    .child(self.button("devices", "", "Choose devices", "Open the Equalizer APO device selector", false, Cmd::Install, cx)),
            )
            .child(div().truncate().text_color(rgb(p.muted)).child(folder))
            .child(
                row()
                    .child("Control of the sound")
                    .child(space())
                    .child(if live {
                        self.button("back", "Undo2", "Hand back", "Stop loading Ravelin and restore Peace", false, Cmd::HandBack, cx)
                    } else {
                        self.button("take", "Check", "Take over", "Load Ravelin instead of Peace", true, Cmd::TakeOver, cx)
                    }),
            )
            .child(div().text_color(rgb(p.muted)).child(if live {
                "Hand back removes Ravelin from config.txt and turns Peace on again if it was in use."
            } else {
                "Take over adds Ravelin to config.txt and pauses Peace. You can hand back at any time."
            }))
            .when(self.presets.iter().any(|x| x.peace), |s| {
                s.child(row().child("Peace's current settings").child(space()).child(self.button(
                    "copy-peace",
                    "Download",
                    "Copy to Ravelin",
                    "Replace the settings of every device with Peace's",
                    false,
                    Cmd::CopyPeace,
                    cx,
                )))
            })
            .child(
                row()
                    .child(mono().text_color(rgb(p.muted)).child(concat!("Ravelin ", env!("CARGO_PKG_VERSION"))))
                    .child(space())
                    .child(self.button("quit", "", "Quit Ravelin", "The equalizer keeps working", false, Cmd::Quit, cx)),
            )
    }
    fn save_sheet(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let replace = self.confirm.is_some();
        self.sheet("Save preset", 360., p, cx)
            .child(self.text_field(Field::Name, p, cx).w_full())
            .when(self.error, |s| s.child(div().text_color(rgb(p.accent)).child(self.note.clone())))
            .child(row().child(space()).child(self.button(
                "save",
                "Check",
                if replace { "Replace" } else { "Save" },
                "Save this device's settings as a preset",
                true,
                Cmd::SavePreset,
                cx,
            )))
    }
    fn preset_menu(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let current = &self.chain().preset;
        let mut list = col()
            .id("presets")
            .overflow_y_scroll()
            .max_h(px(380.))
            .gap(px(2.));
        for peace in [false, true] {
            let some: Vec<_> = self.presets.iter().filter(|x| x.peace == peace).collect();
            if some.is_empty() {
                continue;
            }
            list = list.child(
                mono()
                    .px(px(8.))
                    .pt(px(4.))
                    .text_size(px(11.))
                    .text_color(rgb(p.muted))
                    .child(if peace { "FROM PEACE" } else { "SAVED" }),
            );
            for x in some {
                let on = current.as_ref() == Some(&x.name);
                let id = format!("preset:{}", x.path.display());
                let sure = self.confirm.as_ref() == Some(&x.path);
                list = list.child(
                    row()
                        .child(
                            self.button(id.clone(), "", &x.name, "Use this preset", on, Cmd::Preset(x.path.clone()), cx)
                                .flex_1()
                                .min_w(px(0.))
                                .justify_start(),
                        )
                        .when(!peace, |r| {
                            let label = if sure { "Delete" } else { "" };
                            r.child(self.button(format!("delete-{id}"), "Trash2", label, "Delete this preset", sure, Cmd::Delete(x.path.clone()), cx))
                        }),
                );
            }
        }
        col()
            .absolute()
            .bottom(px(54.))
            .right(px(14.))
            .w(px(270.))
            .gap(px(4.))
            .bg(rgb(p.panel))
            .p(px(6.))
            .border_1()
            .border_color(rgb(p.line))
            .rounded(px(4.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(list)
            .child(div().h(px(1.)).flex_none().bg(rgb(p.line)))
            .child(self.button("menu-save", "Download", "Save as…", "Save this device's settings as a preset", false, Cmd::Show(Panel::Save), cx).justify_start())
            .child(self.button("menu-import", "FolderOpen", "Import a file…", "Open a .peace or Equalizer APO .txt file", false, Cmd::Import, cx).justify_start())
    }
    /// What the status bar says when nothing else needs saying.
    fn status(&self) -> (&str, bool) {
        if !self.note.is_empty() {
            return (&self.note, self.error);
        }
        if !self.hover.is_empty() {
            return (&self.hover, false);
        }
        if self.dir.is_none() {
            return ("Equalizer APO is not installed", true);
        }
        match self.link {
            Link::Both => ("Peace is applied too, so the sound is equalized twice. Take over to fix it.", true),
            Link::Peace => ("Preview · Peace still controls the sound", false),
            Link::Neither => ("Preview · Equalizer APO does not load Ravelin yet", false),
            Link::Live if !self.chain().on => ("Off for this device", false),
            Link::Live => ("Changes apply as you make them", false),
        }
    }
}

impl Render for App {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(&self.cfg.theme);
        let width = f32::from(w.viewport_size().width);
        let side = self.cfg.panel && width >= 760.;
        let bar = || {
            row()
                .bg(rgb(p.panel))
                .px(px(7.))
                .border_b_1()
                .border_color(rgb(p.line))
        };
        let title = bar()
            .h(px(28.))
            .child(
                movable(row())
                    .flex_1()
                    .gap(px(8.))
                    .h_full()
                    .child(logo(2., p))
                    .child(mono().child("Ravelin"))
                    .child(mono().text_color(rgb(p.muted)).child("/ equalizer")),
            )
            .child(self.button("settings", "Settings", "", "Settings", false, Cmd::Show(Panel::Settings), cx))
            .child(self.button("theme", "SunMoon", "", "Next theme", false, Cmd::Theme, cx))
            .child(self.button("inspector", "PanelRight", "", "Show or hide the side panel", false, Cmd::Inspector, cx))
            .child(self.button("minimize", "Minus", "", "Minimize", false, Cmd::Minimize, cx))
            // `zoom_window` can only maximize on Windows. The system button also restores.
            .child(
                self.button("maximize", "Square", "", "Maximize", false, Cmd::Maximize, cx)
                    .window_control_area(WindowControlArea::Max),
            )
            .child(self.button("close", "X", "", "Close", false, Cmd::Close, cx));
        let mut tools = bar()
            .h(px(32.))
            .child(self.button("undo", "Undo2", "", "Undo · Ctrl Z", false, Cmd::Undo, cx))
            .child(self.button("redo", "Redo2", "", "Redo · Ctrl Y", false, Cmd::Redo, cx))
            .child(separator(p));
        for (i, name) in SIDES.into_iter().enumerate() {
            let hint = ["Bands for every channel", "Extra bands for the left channel", "Extra bands for the right channel"][i];
            tools = tools.child(self.button(name, "", name, hint, self.side == i, Cmd::Side(i), cx));
        }
        let tools = tools
            .child(separator(p))
            .child(self.button("range", "", &format!("±{} dB", self.plot.range), "Change the range of the graph and faders", false, Cmd::Range, cx))
            .child(space())
            .child(self.button("add", "Plus", "Add band", "Add a band · Ctrl N", false, Cmd::Add, cx))
            .child(self.button("flat", "Reset", "Flat", "Start over with flat bands", false, Cmd::Flat, cx))
            .child(self.button("save-as", "Download", "Save", "Save as a preset · Ctrl S", false, Cmd::Show(Panel::Save), cx));
        let peak = self.peak();
        let hot = peak > 0.05 && self.chain().on;
        let (note, alert) = self.status();
        let status = bar()
            .h(px(24.))
            .border_t_1()
            .pl(px(12.))
            .pr(px(12.))
            .gap(px(7.))
            .child(
                div()
                    .size(px(6.))
                    .flex_none()
                    .rounded(px(3.))
                    .bg(rgb(if self.link == Link::Live && self.chain().on { p.accent } else { p.muted })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .when(alert, |b| b.text_color(rgb(p.accent)))
                    .child(note.to_owned()),
            )
            .child(
                mono()
                    .flex_none()
                    .text_color(rgb(if hot { p.accent } else { p.muted }))
                    .child(format!("peak {} dB{}", signed(peak), if hot { " · may clip" } else { "" })),
            );
        let (name, kind) = self.title(self.chain());
        let preset = match (&self.chain().preset, self.chain().edited) {
            (Some(name), true) => format!("{name} · edited"),
            (Some(name), false) => name.clone(),
            _ => "Custom".into(),
        };
        let on = self.chain().on;
        let (sym, action, hint) = match self.link {
            _ if self.dir.is_none() => ("Download", "Get Equalizer APO", "Open equalizerapo.com"),
            Link::Live if on => ("Power", "EQ on", "Turn off for this device"),
            Link::Live => ("Power", "EQ off", "Turn on for this device"),
            _ => ("Check", "Take over", "Pause Peace and apply Ravelin instead"),
        };
        let live = self.link == Link::Live;
        // Switched off, the button loses its tint.
        let tint = if live && !on { p.muted } else { p.blue };
        let footer = row()
            .h(px(60.))
            .px(px(14.))
            .gap(px(10.))
            .child(
                row()
                    .justify_center()
                    .size(px(37.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(rgb(p.line))
                    .bg(rgb(p.panel))
                    .child(logo(3.5, p)),
            )
            .child(
                col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(2.))
                    .child(mono().truncate().text_size(px(14.)).child(name))
                    .child(div().truncate().text_color(rgb(p.muted)).child(kind)),
            )
            .child(
                self.button("preset-menu", "Sliders", &preset, "Choose a preset", false, Cmd::Show(Panel::Presets), cx)
                    .child(icon("ChevronDown").text_color(rgb(p.muted)))
                    .border_1()
                    .border_color(rgb(p.line))
                    .max_w(px(260.))
                    .h(px(32.))
                    .px(px(12.)),
            )
            .child(
                self.button("primary", sym, action, hint, false, Cmd::Primary, cx)
                    .text_size(px(14.))
                    .bg(alpha(tint, 29))
                    .border_1()
                    .border_color(alpha(tint, 96))
                    .h(px(32.))
                    .px(px(12.))
                    .when(live, |b| {
                        b.child(
                            mono()
                                .px(px(4.))
                                .rounded(px(2.))
                                .border_1()
                                .border_color(alpha(tint, 96))
                                .text_size(px(11.))
                                .child("Ctrl B"),
                        )
                    }),
            );
        let mut root = col()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .relative()
            .bg(rgb(p.base))
            .text_size(px(13.))
            .line_height(px(18.))
            .text_color(rgb(p.fg))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.field.is_some() {
                        this.commit_field(cx);
                        cx.notify()
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if this.drag.is_some() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.motion(e.position, e.modifiers, cx)
                    } else {
                        // The button was let go outside the window.
                        this.release(cx)
                    }
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.release(cx)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(path) = paths.paths().first() {
                    this.use_preset(path, cx);
                    cx.notify()
                }
            }))
            .child(title)
            .child(
                row()
                    .items_stretch()
                    .gap(px(0.))
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        col()
                            .flex_1()
                            .min_w(px(0.))
                            .child(tools)
                            .child(self.graph(p, cx))
                            .child(self.faders(p, cx)),
                    )
                    .when(side, |b| b.child(self.inspector(p, cx))),
            )
            .child(status)
            .child(footer);
        if self.panel != Panel::None {
            let menu = self.panel == Panel::Presets;
            let shade = div()
                .absolute()
                .inset_0()
                // Presets are for listening and comparing, so keep the graph clear.
                .when(!menu, |s| s.bg(rgba(0x00000072)))
                .flex()
                .items_center()
                .justify_center()
                .occlude()
                .child(
                    movable(div())
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(px(28.)),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.close_panel();
                        cx.notify()
                    }),
                );
            root = root.child(match self.panel {
                Panel::Settings => shade.child(self.settings(p, cx)),
                Panel::Save => shade.child(self.save_sheet(p, cx)),
                _ => shade.child(self.preset_menu(p, cx)),
            });
        }
        root
    }
}
