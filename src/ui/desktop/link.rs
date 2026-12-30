//! A momentary shared playhead. Peers look up their own prices by time.
//! Nothing is persisted, and a comparison never moves a window's own pin.
use super::*;
use gpui_kit::{EntityId, Global, ModifiersChangedEvent};

#[derive(Default, Clone, Copy, PartialEq)]
struct Relay(Option<(EntityId, Sample)>);
impl Global for Relay {}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Link {
    pub at: u64,
    pub point: Option<Sample>,
}

impl Relay {
    fn current(cx: &gpui_kit::App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }
    fn release(id: EntityId, cx: &mut gpui_kit::App) {
        if Self::current(cx).0.is_some_and(|(owner, _)| owner == id) {
            cx.set_global(Self::default());
        }
    }
}

impl Desk {
    pub(super) fn subscribe(cx: &mut Context<Self>) {
        cx.observe_global::<Relay>(|this, cx| {
            let next = Relay::current(cx).0.filter(|_| !this.nav && !this.state.lost).map(
                |(id, source)| {
                    let at = source.at;
                    let point = if id == cx.entity_id() {
                        Some(source)
                    } else {
                        this.trace.as_ref().and_then(|t| {
                            this.app.shared().model().tape.linked(&this.id, this.ticket?, t, at)
                        })
                    };
                    Link { at, point }
                },
            );
            if this.link != next {
                this.link = next;
                cx.notify();
            }
        })
        .detach();
        let id = cx.entity_id();
        cx.on_release(move |_, cx| Relay::release(id, cx)).detach();
    }

    pub(super) fn relay(&self, shift: bool, cx: &mut Context<Self>) {
        let id = cx.entity_id();
        if shift && let Some(pt) = self.hover {
            let next = Relay(Some((id, pt)));
            if Relay::current(cx) != next {
                cx.set_global(next);
            }
        } else {
            Relay::release(id, cx);
        }
    }

    pub(super) fn modifiers(
        &mut self,
        e: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !e.modifiers.shift || self.hover.is_some() {
            self.relay(e.modifiers.shift, cx);
        }
    }
}
