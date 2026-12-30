use super::*;
use crate::ui::{optics::Plate, theme::DisplayOptions};
use gpui_kit::{MouseButton, Role, SharedString, prelude::FluentBuilder as _};

pub(in crate::ui) fn cap(code: &'static str) -> String {
    match code {
        "space" if cfg!(windows) => t!("map.space").into(),
        "caps" if cfg!(windows) => "Caps".into(),
        "backspace" if cfg!(windows) => "Bksp".into(),
        "enter" if cfg!(windows) => "Enter".into(),
        "space" => "␣".into(),
        "enter" => "↵".into(),
        "escape" => "Esc".into(),
        "tab" => "Tab".into(),
        "fn" => "fn".into(),
        "caps" => "⇪".into(),
        "backspace" => "⌫".into(),
        "-" => "-".into(),
        _ => code
            .split('-')
            .map(|part| match part {
                "enter" if cfg!(windows) => "Enter".into(),
                "enter" => "↵".into(),
                "up" => "↑".into(),
                "down" => "↓".into(),
                "left" => "←".into(),
                "right" => "→".into(),
                "cmd" => "⌘".into(),
                "alt" if cfg!(target_os = "macos") => "⌥".into(),
                "ctrl" if cfg!(target_os = "macos") => "⌃".into(),
                "ctrl" => "Ctrl".into(),
                "alt" => "Alt".into(),
                "shift" if cfg!(target_os = "macos") => "⇧".into(),
                "shift" => "Shift".into(),
                _ => part.to_ascii_uppercase(),
            })
            .collect::<Vec<String>>()
            .join(if cfg!(windows) { "+" } else { " " }),
    }
}

/// A face has its own hit area: the two halves of an arrow pair must
/// stay independent, including when a modifier changes their widths.
fn face(label: SharedString, passive: bool, p: Palette, t: f32, w: &Window) -> Div {
    let pigment = if passive { p.brass } else { p.glow };
    let ink = if passive { p.brass } else { p.foreground };
    let width = (crate::ui::optics::text_width(w, label.clone(), 12.).ceil() + 13.).max(24.);
    let edge = if p.dark { gpui_kit::white() } else { pigment };
    div()
        .h(px(23.))
        .w(px(width))
        .flex_shrink_0()
        .relative()
        .rounded(px(5.))
        .bg(optics::gradient(153., pigment.opacity(0.31), pigment.opacity(0.06)))
        .child(
            optics::plate(move |g, cx| {
                let w = g.w;
                let x = w * 0.5;
                // The top bevel catches a moving highlight. The bottom edge
                // stays dark, like the second face of a physical key.
                g.stroke(
                    [
                        (0.65, 15.),
                        (0.65, 4.),
                        (1.7, 1.7),
                        (4., 0.65),
                        (w - 4., 0.65),
                        (w - 1.7, 1.7),
                    ],
                    0.86,
                    edge.opacity(0.61),
                );
                g.stroke(
                    [
                        (0.65, 17.),
                        (1.4, 19.4),
                        (3.7, 20.6),
                        (w - 3.7, 20.6),
                        (w - 1.4, 19.4),
                        (w - 0.65, 17.),
                        (w - 0.65, 4.),
                    ],
                    0.75,
                    pigment.opacity(0.65),
                );
                g.fill(4., 21., w - 8., 1.65, pigment.opacity(0.4));
                if t < 1. {
                    g.bloom((3. + (w - 6.) * t, 3.), 10., edge.opacity(0.7 * (1. - t)));
                }
                g.fit((x, 10.95), label, (12., w - 6.), ink, Align::Center, cx);
            })
            .size_full(),
        )
}
pub(super) fn dispatch<V: Host>(this: &mut V, key: &'static str, w: &Window, cx: &mut Context<V>) {
    this.keymap().hide();
    cx.notify();
    send(key, w, cx);
    cx.stop_propagation();
}

/// Run a ray along a fixed, two-joint path to the real control. At rest
/// the only bright marks are the anchor and the key face.
fn wire(g: &mut Plate, cue: Cue, t: f32, p: Palette) {
    if cue.at == cue.anchor {
        return;
    }
    let (x, y) = cue.at;
    let (ax, ay) = cue.anchor;
    let (a, b) = if ax < x || ax > x + cue.width {
        let sx = ax.clamp(x, x + cue.width);
        ((sx, y), (sx + (ax - sx) * 0.48, y))
    } else {
        let h = y + 16. * (ay - y).signum();
        ((ax.clamp(x + 12., x + cue.width - 12.), h), (ax, h + (ay - h) * 0.46))
    };
    let end = (ax, ay);
    let mid = |a: XY, b: XY, t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    let partial = mid(end, b, (t * 1.6).min(1.));
    let l = if t < 0.625 { partial } else { mid(b, a, (t - 0.625) / 0.375) };
    g.stroke([end, partial, l], 0.93, p.glow.opacity(0.71));
    if t < 1. {
        g.sparkle(l, 5., p.foreground.opacity((1. - t) * 1.25));
    }
    g.arc(end, 5.5, (-0.6, 4.82), 0.79, p.glow.opacity(0.63));
    g.bloom(end, 9., p.glow.opacity(0.87));
    g.dot(end, 2.05, p.glow);
    g.dot(end, 1.08, p.foreground);
}

impl Cue {
    pub(super) fn button<V: Host>(
        self,
        index: usize,
        active: Option<Input>,
        t: f32,
        p: Palette,
        w: &Window,
        cx: &mut Context<V>,
    ) -> impl IntoElement + use<V> {
        use Input::*;
        let passive = matches!(self.input, Hold(_) | Gesture(_));
        let ink = if passive { p.brass } else { p.glow };
        let lit = active == Some(self.input);
        let bg = if lit { crate::ui::mix_color(p.popover, ink, 0.17) } else { p.popover };
        let display = DisplayOptions::current(cx);
        // The set and ordering change with data availability. A held
        // binding must keep its identity as commands appear around it.
        let id: gpui_kit::ElementId = match self.input {
            Hold(key) => gpui_kit::SharedString::from(format!("map-hold-{key}")).into(),
            Tap(key) => gpui_kit::SharedString::from(format!("map-tap-{key}")).into(),
            _ => ("map-key", index).into(),
        };
        let mut button = div()
            .id(id)
            .role(match self.input {
                Pair(..) => Role::Group,
                Tap(_) => Role::Button,
                Hold(_) | Gesture(_) => Role::Label,
            })
            .aria_label(self.text)
            .test_support()
            .absolute()
            .top(px(self.at.1 - 17.))
            .left(px(self.at.0))
            .w(px(self.width))
            .h(px(34.))
            .rounded(px(9.))
            .when(!V::TABS, |b| b.shadow_sm())
            .border_1()
            .border_color(ink.opacity(if display.contrast || lit {
                0.9
            } else if V::TABS {
                0.0
            } else {
                0.38
            }))
            .on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                super::deck::highlight(this, self.input, *inside, cx)
            }))
            .when(!V::TABS || lit || display.contrast, |s| {
                s.bg(optics::gradient(
                    115.,
                    crate::ui::mix_color(bg, ink, 0.07),
                    bg.alpha(if display.solid || display.contrast { 1. } else { 0.965 }),
                ))
            })
            .opacity(t)
            .flex()
            .items_center()
            .pl(px(5.))
            .pr(px(7.));
        match self.input {
            Pair(a, b) => {
                for (n, key) in [a, b].into_iter().enumerate() {
                    button = button.child(
                        div()
                            .id(("map-pair", index * 2 + n))
                            .role(Role::Button)
                            .aria_label(format!("{}  {key}", self.text))
                            .aria_keyshortcuts(key)
                            .test_support()
                            .h_full()
                            .flex()
                            .items_center()
                            .px(px(2.))
                            .cursor_pointer()
                            .rounded(px(5.))
                            .hover(move |s| s.bg(ink.opacity(0.21)))
                            .on_click(cx.listener(move |this, _, w, cx| dispatch(this, key, w, cx)))
                            .child(face(cap(key).into(), false, p, t, w)),
                    )
                }
            }
            Tap(key) => {
                button = button
                    .aria_keyshortcuts(key)
                    .cursor_pointer()
                    .hover(move |s| s.border_color(ink).bg(crate::ui::mix_color(bg, ink, 0.16)))
                    .on_click(cx.listener(move |this, _, w, cx| dispatch(this, key, w, cx)))
                    .child(face(cap(key).into(), false, p, t, w));
            }
            Hold(key) => {
                let label = format!("{} {}", t!("guide.press"), cap(key)).into();
                button = button
                    .aria_description(format!("{} {key}", t!("guide.press")))
                    .when(V::TABS, |s| {
                        s.cursor_pointer().on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, w, cx| audition(this, key, w, cx)),
                        )
                    })
                    .child(face(label, true, p, t, w));
            }
            Gesture(label) => {
                button = button.aria_description(label).child(face(label.into(), true, p, t, w));
            }
        }
        button.child(div().w(px(if V::TABS { 10. } else { 7. })).flex_shrink_0()).child(
            optics::plate(move |g, cx| {
                g.fit(
                    (0., g.h * 0.5),
                    self.text,
                    (if V::TABS { 13. } else { 12. }, g.w),
                    p.foreground,
                    Align::Start,
                    cx,
                );
            })
            .flex_1()
            .min_w_0()
            .h_full(),
        )
    }
}

impl Sheet {
    pub(super) fn render<V: Host>(
        self,
        phase: f32,
        p: Palette,
        w: &Window,
        cx: &mut Context<V>,
    ) -> Div {
        let root = div().relative().absolute().inset_0();
        let t = crate::ui::ease_out(phase);
        let n = self.cues.len().max(1) as f32;
        let at = move |i: usize| ((phase - 0.31 * (i as f32 / n)) / 0.69).clamp(0., 1.);
        let top = self.top;
        let mut body = div()
            .id("keymap")
            .role(Role::Group)
            .aria_label(self.title)
            .aria_description(t!("map.hint"))
            .test_support()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.keymap().hide();
                    cx.notify();
                }),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.keymap().hide();
                cx.notify();
                cx.stop_propagation();
            }))
            .bg(p.background.alpha(
                t * if DisplayOptions::current(cx).contrast {
                    0.85
                } else if p.dark {
                    0.56
                } else {
                    0.63
                },
            ));
        let title = self.title;
        let items = self.cues;
        let points = items.clone();
        body = body.child(
            optics::plate(move |g, cx| {
                for (i, cue) in points.iter().enumerate() {
                    let f = at(i);
                    if f > 0. {
                        wire(g, *cue, crate::ui::ease_out(f), p);
                    }
                }
                g.fill(0., top, g.w, 43., p.popover.opacity(0.92 * t));
                g.fill(14., top + 42., g.w - 28., 0.7, p.input.opacity(t));
                g.label((17., top + 21.), title, 13., p.foreground.opacity(t), Align::Start, cx);
                g.label(
                    (g.w - 18., top + 21.),
                    t!("map.hint"),
                    11.,
                    p.muted.opacity(t),
                    Align::End,
                    cx,
                );
            })
            .absolute()
            .inset_0(),
        );
        for (i, cue) in items.into_iter().enumerate() {
            let t = crate::ui::ease_out(((at(i) - 0.25) / 0.75).max(0.));
            body = body.child(cue.button(i, None, t, p, w, cx));
        }
        root.child(body)
    }
}
