//! A keyboard seen through the current scene. Only logical, available
//! commands are illuminated. The two panels share the same command path.
use super::{Input::*, *};
use crate::ui::{optics::Plate, prism::Prism, theme::DisplayOptions};
use candlewick_prism::keyboard::{Camera, KEYS, Keyboard, Keys};
use gpui_kit::{FontWeight, MouseButton, prelude::FluentBuilder as _};

#[derive(Clone)]
pub struct Deck {
    title: &'static str,
    bindings: Vec<(Input, &'static str)>,
}
pub(super) struct Pose {
    pub progress: f32,
    pub global: bool,
    pub active: Option<Input>,
    pub texture: Prism,
}

pub(super) fn highlight<V: Host>(this: &mut V, input: Input, inside: bool, cx: &mut Context<V>) {
    let Some(layer) = &mut this.keymap().shown else {
        return;
    };
    if !V::TABS || layer.audition.is_some() || (!inside && layer.active != Some(input)) {
        return;
    }
    let target = inside.then_some(input);
    if target != layer.active {
        layer.active = target;
        cx.notify();
    }
}

impl Input {
    fn include(self, keys: &mut Keys) {
        match self {
            Tap(k) | Hold(k) => keys.add(k),
            Pair(a, b) => {
                keys.add(a);
                keys.add(b);
            }
            Gesture(_) => {}
        }
    }
    /// A modifier alone has no command. Where a plain key and a modified
    /// key are both in the legend, the unmodified action comes first.
    fn code(self, name: &str) -> Option<&'static str> {
        let key = |k: &&str| k.rsplit('-').next() == Some(name);
        match self {
            Tap(k) | Hold(k) => Some(k).filter(key),
            Pair(a, b) => [a, b].into_iter().find(key),
            Gesture(_) => None,
        }
    }
    fn passive(self) -> bool {
        matches!(self, Hold(_) | Gesture(_))
    }
}

fn dismiss<V: Host>(this: &mut V, cx: &mut Context<V>) {
    this.keymap().hide();
    cx.stop_propagation();
    cx.notify();
}

fn keybed(g: &mut Plate, cx: &mut App, pose: Pose, lights: Keyboard, p: Palette) {
    let phase = pose.progress;
    let camera = Camera::new(g.w, g.h, phase);
    pose.texture.keyboard(g, lights, p.dark, phase);
    let high = DisplayOptions::current(cx).contrast;
    for (i, key) in KEYS.iter().enumerate() {
        let face = camera.face(*key);
        if face.opacity < 0.015 {
            continue;
        }
        let bright = lights.focus.has(i);
        let color = if bright {
            if p.dark { gpui_kit::white() } else { p.foreground }
        } else if lights.hold.has(i) {
            p.brass
        } else if lights.ready.has(i) || high {
            p.foreground
        } else {
            p.muted.opacity(if p.dark { 0.6 } else { 0.71 })
        };
        let text = match key.name {
            "cmd" if !cfg!(target_os = "macos") => "Win".into(),
            "space" => t!("map.space").into(),
            _ => paint::cap(key.name),
        };
        let size = (face.height * 0.427).clamp(9.75, 15.);
        let ink = if bright { size + 0.8 } else { size };
        g.fit(
            (face.x, face.y - face.height * 0.027),
            text,
            (ink, face.width * 0.75),
            color.opacity(face.opacity),
            Align::Center,
            cx,
        );
    }
}

impl Deck {
    pub fn new(title: &'static str) -> Self {
        Self { title, bindings: Vec::with_capacity(12) }
    }
    pub fn add(&mut self, input: Input, label: &'static str) {
        self.bindings.push((input, label));
    }

    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    fn lights(&self, active: Option<Input>) -> Keyboard {
        let mut lights = Keyboard::default();
        for (action, _) in &self.bindings {
            action.include(if action.passive() { &mut lights.hold } else { &mut lights.ready });
            if Some(*action) == active {
                action.include(&mut lights.focus);
            }
        }
        lights
    }
    fn preview(&self, key: &str) -> Option<(Input, &'static str)> {
        self.bindings
            .iter()
            .filter_map(|(i, _)| Some((*i, i.code(key)?)))
            .min_by_key(|(_, k)| k.contains('-'))
    }

    fn board<V: Host>(
        &self,
        pose: Pose,
        p: Palette,
        bounds: XY,
        cx: &mut Context<V>,
    ) -> impl IntoElement + use<V> {
        let camera = Camera::new(bounds.0, bounds.1, pose.progress);
        let lights = self.lights(pose.active);
        let mut board = div()
            .id("keybed")
            .test_support()
            .relative()
            .w(px(bounds.0))
            .h(px(bounds.1))
            .flex_shrink_0()
            .child(optics::plate(move |g, cx| keybed(g, cx, pose, lights, p)).absolute().inset_0());
        for (i, key) in KEYS.iter().enumerate() {
            let Some((input, code)) = self.preview(key.name) else {
                continue;
            };
            let area = camera.face(*key);
            board = board.child(
                div()
                    .id(("keybed-key", i))
                    .test_support()
                    .absolute()
                    .w(px(area.width * 0.94))
                    .h(px(area.height * 0.94))
                    .left(px(area.x - area.width * 0.47))
                    .top(px(area.y - area.height * 0.47))
                    .on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                        highlight(this, input, *inside, cx)
                    }))
                    .when(input.passive(), |s| {
                        s.cursor_pointer().on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, w, cx| audition(this, code, w, cx)),
                        )
                    })
                    .when(!input.passive(), |s| {
                        s.cursor_pointer().on_click(
                            cx.listener(move |this, _, w, cx| paint::dispatch(this, code, w, cx)),
                        )
                    }),
            );
        }
        board
    }

    fn header<V: Host>(&self, global: bool, p: Palette, cx: &mut Context<V>) -> Div {
        let mut head = div()
            .w_full()
            .h(px(47.))
            .px(px(20.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_color(p.foreground)
            .child(optics::mark(22., p))
            .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(self.title))
            .child(div().flex_1())
            .child(div().text_size(px(11.)).text_color(p.faint).child("Tab"));
        for (i, label) in [t!("map.here"), t!("guide.workspace")].into_iter().enumerate() {
            let chosen = (i == 1) == global;
            head = head.child(
                div()
                    .id(("keys-scope", i))
                    .test_support()
                    .text_size(px(12.))
                    .text_color(if chosen { p.glow } else { p.muted })
                    .rounded(px(7.))
                    .py(px(4.))
                    .px(px(9.))
                    .cursor_pointer()
                    .when(chosen, |s| s.bg(p.glow.opacity(0.14)))
                    .hover(move |s| s.bg(p.fill_strong))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(layer) = &mut this.keymap().shown {
                            layer.change(i == 1);
                            cx.notify();
                        }
                        cx.stop_propagation();
                    })),
            );
        }
        head.child(div().w(px(1.)).h(px(14.)).bg(p.border)).child(
            div()
                .id("keys-close")
                .test_support()
                .w(px(28.))
                .h(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(19.))
                .text_color(p.muted)
                .rounded(px(7.))
                .child("×")
                .cursor_pointer()
                .hover(move |s| s.text_color(p.foreground).bg(p.fill_strong))
                .on_click(cx.listener(|this, _, _, cx| dismiss(this, cx))),
        )
    }

    pub(super) fn render<V: Host>(
        self,
        pose: Pose,
        p: Palette,
        w: &Window,
        cx: &mut Context<V>,
    ) -> Div {
        let vw = f32::from(w.viewport_size().width);
        let vh = f32::from(w.viewport_size().height);
        let width = (vw - 44.).min(936.);
        let rows = self.bindings.len().max(1).div_ceil(3);
        let gap = if vh > 620. { 11. } else { 7. };
        let actions_h = rows as f32 * (34. + gap);
        let board_h = (width * 0.289).min(vh - actions_h - 164.).max(132.);
        let pad = if vh > 620. { 20. } else { 12. };
        let height = 47. + board_h + pad * 2. + actions_h + 49.;
        let active = pose.active;
        let progress = pose.progress;
        let t = crate::ui::ease_out((progress * 2.4).min(1.));
        let header = self.header(pose.global, p, cx);
        let board = self.board(pose, p, (width - 2., board_h), cx);
        let mut buttons = div().relative().w_full().h(px(actions_h)).flex_shrink_0().child(
            optics::plate(move |g, _| {
                let cell = (g.w - 48.) / 3.;
                for x in [24. + cell, 24. + cell * 2.] {
                    g.fill(x, 3., 0.8, g.h - gap - 6., p.input.opacity(0.75));
                }
                g.fill(27., g.h - 0.82, g.w - 54., 0.82, p.border);
            })
            .absolute()
            .inset_0(),
        );
        let cell = (width - 2. - 48.) / 3.;
        for (i, (input, text)) in self.bindings.into_iter().enumerate() {
            let at = (31. + (i % 3) as f32 * cell, 17. + (i / 3) as f32 * (34. + gap));
            let cue = Cue { input, text, at, width: cell - 14., anchor: at };
            buttons = buttons.child(cue.button(i, active, 1., p, w, cx));
        }
        let bottom = div()
            .flex()
            .px(px(24.))
            .w_full()
            .items_center()
            .gap_3()
            .text_size(px(11.5))
            .text_color(p.muted)
            .child(div().child(t!("map.keysHint")).flex_1().min_w_0())
            .child(
                div()
                    .id("keys-guide")
                    .test_support()
                    .flex()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |s| s.text_color(p.glow))
                    .child(t!("guide.title"))
                    .child(paint::cap(primary!("/")))
                    .on_click(
                        cx.listener(|this, _, w, cx| paint::dispatch(this, primary!("/"), w, cx)),
                    ),
            );
        let options = DisplayOptions::current(cx);
        let glass = crate::ui::mix_color(p.popover, p.background, 0.48);
        let base = div()
            .id("keymap")
            .test_support()
            .absolute()
            .inset_0()
            .occlude()
            .on_click(cx.listener(|this, _, _, cx| dismiss(this, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| dismiss(this, cx)))
            .bg(p.background.alpha(if options.contrast { 0.85 } else { 0.62 }))
            .child(
                div()
                    .id("keys-panel")
                    .absolute()
                    .left(px(((vw - width) * 0.5).floor()))
                    .top(px(((vh - height) * 0.5 + 10.).floor()))
                    .w(px(width))
                    .h(px(height))
                    .rounded(px(21.))
                    .border_1()
                    .border_color(p.rim)
                    .shadow_lg()
                    .bg(optics::gradient(
                        144.,
                        p.popover,
                        glass.alpha(if options.solid || options.contrast { 1. } else { 0.987 }),
                    ))
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(header)
                    .child(div().h(px(1.)).mx(px(19.)).bg(p.border))
                    .child(board)
                    .child(div().h(px(pad)))
                    .child(buttons)
                    .child(div().h(px(pad)))
                    .child(bottom),
            );
        div().absolute().inset_0().opacity(t).child(base)
    }
}
