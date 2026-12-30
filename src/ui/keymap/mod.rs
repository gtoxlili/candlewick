//! A local keyboard legend. A tap latches it; a hold only exposes it
//! while the key is down. Neither path takes focus away from the view.
mod deck;
mod paint;
use super::{
    optics::{self, Align, Reveal, XY},
    theme::Palette,
};
pub use deck::Deck;
use gpui_kit::Subscription;
use gpui_kit::{
    App, Context, Div, InteractiveElement, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke,
    ParentElement, PlatformInput, StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    Window, div, px,
};
pub(super) use paint::cap;
use std::time::{Duration, Instant};

const LATCH: Duration = Duration::from_millis(270);

#[derive(Default)]
pub struct State {
    shown: Option<Layer>,
}

struct Layer {
    opened: Reveal,
    pressed: Option<Instant>,
    global: bool,
    tab_down: bool,
    audition: Option<Audition>,
    active: Option<Input>,
    texture: crate::ui::prism::Prism,
    _keys: Subscription,
}

impl State {
    pub fn visible(&self) -> bool {
        self.shown.is_some()
    }
    pub fn hide(&mut self) {
        self.shown = None;
    }

    pub fn toggle<V: Host>(&mut self, w: &Window, cx: &mut Context<V>) {
        if self.visible() {
            self.hide();
        } else {
            // GPUI resolves native action bindings before capture_key_down.
            // Protect the drawing under the veil from Esc, Delete and Undo.
            // Only this window listens, and only while its legend is open.
            let view = cx.weak_entity();
            let host = w.window_handle();
            let keys = cx.intercept_keystrokes(move |event, w, cx| {
                let key = &event.keystroke;
                if host != w.window_handle()
                    || slash(key)
                    || matches!(
                        key.key.as_str(),
                        "control" | "alt" | "shift" | "platform" | "function"
                    )
                {
                    return;
                }
                let _ = view.update(cx, |this, cx| {
                    let state = this.keymap();
                    let Some(layer) = &mut state.shown else {
                        return;
                    };
                    if let Some(audition) = &layer.audition {
                        if key.key == audition.key && !key.modifiers.modified() {
                            return;
                        }
                        release(audition.key, w, cx);
                        layer.audition = None;
                    }
                    let switch = key.key == "tab" && V::TABS;
                    if switch
                        || matches!(key.key.as_str(), "escape" | "delete" | "backspace")
                        || key.key == "z" && (key.modifiers.control || key.modifiers.platform)
                        || key.key == "y" && key.modifiers.control
                    {
                        w.prevent_default();
                        cx.stop_propagation();
                    }
                    if switch {
                        if !layer.tab_down {
                            layer.change(!layer.global);
                            layer.tab_down = true;
                        }
                    } else {
                        state.hide();
                    }
                    cx.notify();
                });
            });
            self.shown = Some(Layer {
                opened: Reveal::start(cx),
                pressed: None,
                global: false,
                tab_down: false,
                audition: None,
                active: None,
                texture: Default::default(),
                _keys: keys,
            });
        }
        cx.notify();
    }
}
impl Layer {
    fn change(&mut self, global: bool) {
        if self.global != global {
            self.active = None;
            self.global = global;
        }
    }
}
pub enum Legend {
    Callouts(Sheet),
    Keys(Deck),
}
pub trait Host: Sized + 'static {
    fn keymap(&mut self) -> &mut State;
    const TABS: bool = false;
    fn legend(&self, w: &Window, cx: &App, global: bool) -> Legend;
    fn allowed(&self, _: &Window, _: &App) -> bool {
        true
    }
}

fn slash(key: &Keystroke) -> bool {
    let m = key.modifiers;
    !m.control && !m.platform && !m.alt && matches!(key.key.as_str(), "/" | "?" | "／" | "？")
}

fn key<V: Host>(this: &mut V, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<V>) {
    if slash(&e.keystroke) && this.allowed(w, cx) {
        if !e.is_held {
            let state = this.keymap();
            if let Some(demo) = state.shown.as_ref().and_then(|l| l.audition.as_ref()) {
                release(demo.key, w, cx);
            }
            state.toggle(w, cx);
            if let Some(l) = &mut state.shown {
                l.pressed = Some(cx.background_executor().now());
            }
        }
        w.prevent_default();
        cx.stop_propagation();
    }
}
fn up<V: Host>(this: &mut V, e: &KeyUpEvent, _: &mut Window, cx: &mut Context<V>) {
    let Some(layer) = &mut this.keymap().shown else {
        return;
    };
    if e.keystroke.key == "tab" {
        layer.tab_down = false;
    }
    if matches!(e.keystroke.key.as_str(), "/" | "?" | "／" | "？")
        && let Some(down) = layer.pressed.take()
        && cx.background_executor().now().saturating_duration_since(down) >= LATCH
    {
        if let Some(audition) = &mut layer.audition {
            audition.close_after = true;
        } else {
            this.keymap().hide();
        }
        cx.notify();
        cx.stop_propagation();
    }
}

struct Audition {
    key: &'static str,
    close_after: bool,
}

/// A mouse hold on a workspace key temporarily exposes the real view.
/// Only momentary, reversible projections are offered for rehearsal.
fn audition<V: Host>(this: &mut V, key: &'static str, w: &Window, cx: &mut Context<V>) {
    if !V::TABS || !matches!(key, "space" | "h" | "l") || !this.allowed(w, cx) {
        return;
    }
    let Some(layer) = &mut this.keymap().shown else {
        return;
    };
    layer.audition = Some(Audition { key, close_after: false });
    layer.active = Some(Input::Hold(key));
    cx.notify();
    cx.stop_propagation();
    send(key, w, cx);
}
fn release(key: &'static str, w: &Window, cx: &mut App) {
    let Ok(mut keystroke) = Keystroke::parse(key) else {
        return;
    };
    keystroke.key_char = None;
    let focus = w.focused(cx);
    w.defer(cx, move |w, cx| {
        if w.focused(cx) == focus {
            w.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
        }
    });
}
fn finish<V: Host>(this: &mut V, w: &Window, cx: &mut Context<V>) {
    let Some(layer) = &mut this.keymap().shown else {
        return;
    };
    if let Some(take) = layer.audition.take() {
        release(take.key, w, cx);
        layer.active = None;
        if take.close_after {
            this.keymap().hide();
        }
        cx.notify();
        cx.stop_propagation();
    }
}

fn live<V: Host>(key: &'static str, p: Palette, cx: &mut Context<V>) -> impl IntoElement + use<V> {
    use gpui_kit::MouseButton;
    let name = if key == "space" { t!("map.space").to_string() } else { paint::cap(key) };
    div()
        .id("key-audition")
        .test_support()
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_up(MouseButton::Left, cx.listener(|this, _, w, cx| finish(this, w, cx)))
        .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, w, cx| finish(this, w, cx)))
        .on_mouse_move(cx.listener(|this, e: &gpui_kit::MouseMoveEvent, w, cx| {
            if e.pressed_button != Some(MouseButton::Left) {
                finish(this, w, cx);
            }
        }))
        .child(
            div().absolute().top(px(5.)).left_0().right_0().flex().justify_center().child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(25.))
                    .px(px(12.))
                    .rounded(px(10.))
                    .bg(p.popover)
                    .border_1()
                    .border_color(p.brass.opacity(0.56))
                    .text_size(px(12.))
                    .child(div().text_color(p.brass).child(name))
                    .child(div().text_color(p.foreground).child(t!("map.lift"))),
            ),
        )
}

/// A cap is a local command, not text entry. Use the focused view's
/// command path, never the system event queue or the input method.
fn send(key: &'static str, w: &Window, cx: &mut App) {
    let Ok(mut keystroke) = Keystroke::parse(key) else {
        return;
    };
    keystroke.key_char = None;
    let focus = w.focused(cx);
    w.defer(cx, move |w, cx| {
        if w.focused(cx) != focus {
            return;
        }
        w.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke,
                is_held: false,
                prefer_character_input: false,
            }),
            cx,
        );
    });
}

pub fn attach<V: Host, E: InteractiveElement + ParentElement>(
    this: &mut V,
    root: E,
    p: Palette,
    w: &Window,
    cx: &mut Context<V>,
) -> E {
    let root = root.capture_key_down(cx.listener(key)).capture_key_up(cx.listener(up));
    let Some(layer) = &this.keymap().shown else {
        return root;
    };
    if let Some(audition) = &layer.audition {
        return root.child(live(audition.key, p, cx));
    }
    let (start, global, active, texture) =
        (layer.opened, layer.global, layer.active, layer.texture.clone());
    match this.legend(w, cx, global) {
        Legend::Callouts(sheet) => root.child(sheet.render(start.phase(282., w, cx), p, w, cx)),
        Legend::Keys(deck) => root.child(deck.render(
            deck::Pose { progress: start.phase(454., w, cx), global, active, texture },
            p,
            w,
            cx,
        )),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Input {
    Tap(&'static str),
    Pair(&'static str, &'static str),
    Hold(&'static str),
    Gesture(&'static str),
}

#[derive(Clone, Copy)]
pub struct Cue {
    pub input: Input,
    pub text: &'static str,
    /// Left edge and vertical centre of the key and caption.
    pub at: XY,
    pub width: f32,
    pub anchor: XY,
}

pub struct Sheet {
    pub title: &'static str,
    pub cues: Vec<Cue>,
    pub top: f32,
}

impl Sheet {
    pub fn new(title: &'static str) -> Self {
        Self { title, cues: Vec::new(), top: 0. }
    }
    pub fn cue(&mut self, input: Input, text: &'static str, at: XY, width: f32, anchor: XY) {
        self.cues.push(Cue { input, text, at, width, anchor });
    }

    /// Keep each callout near its own control. Only overlapping columns
    /// constrain one another. Both passes give a feasible placement so
    /// their midpoint also respects every clearance. Preserve insertion
    /// order for keyboard dispatch and the reveal.
    pub fn arrange(&mut self) {
        let cues = &self.cues;
        let mut order: Vec<_> = (0..cues.len()).collect();
        order.sort_by(|&i, &j| cues[i].at.1.total_cmp(&cues[j].at.1));
        let intersects =
            |a: &Cue, b: &Cue| a.at.0 < b.at.0 + b.width + 4. && b.at.0 < a.at.0 + a.width + 4.;
        let lo = 22.;
        let hi = (self.top - 22.).max(lo);
        let sweep = |ascending: bool, positions: &mut [f32]| {
            for k in 0..order.len() {
                let i = if ascending { k } else { order.len() - 1 - k };
                let id = order[i];
                positions[id] = positions[id].clamp(lo, hi);
                for &other in if ascending { &order[..i] } else { &order[i + 1..] } {
                    if intersects(&cues[id], &cues[other]) {
                        positions[id] = if ascending {
                            positions[id].max(positions[other] + 39.)
                        } else {
                            positions[id].min(positions[other] - 39.)
                        };
                    }
                }
            }
        };
        let mut below: Vec<_> = cues.iter().map(|v| v.at.1).collect();
        let mut above = below.clone();
        sweep(true, &mut below);
        sweep(false, &mut below);
        sweep(false, &mut above);
        sweep(true, &mut above);
        for (i, cue) in self.cues.iter_mut().enumerate() {
            let attached = cue.at == cue.anchor;
            cue.at.1 = (above[i] + below[i]) * 0.5;
            if attached {
                cue.anchor = cue.at;
            }
        }
        #[cfg(feature = "test-support")]
        for (i, cue) in self.cues.iter().enumerate() {
            assert!(
                (17.0..=self.top - 17.).contains(&cue.at.1),
                "keymap {}: {:?}",
                cue.text,
                cue.at
            );
            for b in &self.cues[..i] {
                assert!(
                    !intersects(cue, b) || (cue.at.1 - b.at.1).abs() >= 38.9,
                    "keymap collision: {} {:?} / {} {:?}",
                    cue.text,
                    cue.at,
                    b.text,
                    b.at
                );
            }
        }
    }
}
