//! One folded engraving for the five sections. The mesh and the sidebar
//! are separate views so orbiting it never touches an editor.

use super::Page;
use crate::{
    app::App,
    ui::{optics::Reveal, prism::Prism, theme::Palette},
};
use candlewick_prism::Glass;
use gpui_kit::{
    Context, CursorStyle, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render, Styled,
    TestSupportExt as _, Window, div,
};

type Weights = [f32; Page::ALL.len()];
type Angles = (f32, f32);

struct Contact {
    key: &'static str,
    press: Reveal,
    lift: Option<Reveal>,
}
impl Contact {
    // 80 ms of down travel on a tap. The spring recovers from the
    // later of contact and release, with one small damped overshoot.
    fn stroke(&self, w: &Window, cx: &gpui_kit::App) -> (f32, f32) {
        let phase = self.press.phase(400., w, cx);
        let depth = crate::ui::ease_out((5. * phase).min(1.));
        let Some(release) = self.lift else {
            return (phase, depth);
        };
        let t = release.phase(320., w, cx).min(((phase - 0.2) / 0.8).max(0.));
        let spring = (1. - t).powi(3) * (t * 6.8).cos();
        (phase, depth * spring)
    }
}

pub(super) struct Seal {
    app: App,
    pose: Page,
    previous: Weights,
    started: Reveal,
    angle: Angles,
    contact: Option<Contact>,
    drag: Option<(Point<Pixels>, Angles)>,
    surface: Prism,
}

const REST: Angles = (-0.14, 0.095);

impl Seal {
    pub fn new(app: App, cx: &gpui_kit::App) -> Self {
        Self {
            app,
            pose: Page::General,
            previous: [1., 0., 0., 0., 0.],
            started: Reveal::start(cx),
            angle: REST,
            contact: None,
            drag: None,
            surface: Prism::default(),
        }
    }

    fn weights(&self, t: f32) -> (Weights, f32) {
        let t = t * t * t * (10. + t * (-15. + t * 6.));
        let mut weights = self.previous.map(|v| v * (1. - t));
        weights[self.pose as usize] += t;
        (weights, t)
    }

    pub fn set(&mut self, page: Page, cx: &mut Context<Self>) {
        self.previous = self.weights(self.started.sample(610., cx)).0;
        self.pose = page;
        self.contact = None;
        self.started = Reveal::start(cx);
        cx.notify();
    }

    pub(super) fn type_key(
        &mut self,
        key: Option<&'static str>,
        held: bool,
        cx: &mut Context<Self>,
    ) {
        let now = Reveal::start(cx);
        self.contact = key.map(|key| Contact { key, press: now, lift: (!held).then_some(now) });
        cx.notify();
    }
    pub(super) fn lift_key(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(c) = &mut self.contact
            && c.lift.is_none()
            && (key.is_empty() || c.key == key)
        {
            c.lift = Some(Reveal::start(cx));
            cx.notify();
        }
    }
    fn down(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.click_count > 1 {
            self.drag = None;
            self.angle = REST;
        } else {
            self.drag = Some((e.position, self.angle));
        }
        cx.notify();
    }
    fn rotate(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some((start, angle)) = self.drag {
            let delta = e.position - start;
            self.angle = (
                angle.0 + f32::from(delta.x) * 0.017,
                (angle.1 - f32::from(delta.y) * 0.016).clamp(-1.4, 1.4),
            );
            cx.notify();
        }
    }
    fn up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.drag = None;
        cx.notify();
    }
}

impl Render for Seal {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let (pose, t) = self.weights(self.started.phase(610., w, cx));
        let pulse = t * (1. - t);
        let angles = (self.angle.0 - 1.37 * pulse, self.angle.1 + 0.51 * pulse);
        let (glass, angles, reveal) = match &self.contact {
            Some(c) => {
                let (u, depth) = c.stroke(w, cx);
                let angles = (angles.0 - 0.22 + 0.62 * (1. - u).powi(3), angles.1 + 0.61);
                (Glass::Switch(c.key, depth), angles, u)
            }
            None => (Glass::Seal(pose), angles, 1.),
        };
        div()
            .id("settings-seal")
            .test_support()
            .size_full()
            .cursor(if self.drag.is_some() {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::down))
            .on_mouse_move(cx.listener(Self::rotate))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::up))
            .child(self.surface.element(glass, p, reveal, angles).size_full())
    }
}
