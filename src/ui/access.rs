//! Native actions for measurements drawn directly into a GPUI canvas.
//! Keep the accessible step and the physical keyboard step identical,
//! especially when the next observation is separated by a market closure.
use gpui_kit::{AccessibleAction, Context, Orientation, Role, StatefulInteractiveElement, Window};

pub(super) trait Measure: StatefulInteractiveElement {
    fn stepper<V: 'static>(
        self,
        current: f64,
        last: f64,
        cx: &Context<V>,
        step: fn(&mut V, bool, &mut Window, &mut Context<V>),
    ) -> Self {
        let current = current.clamp(0., last.max(0.));
        let mut item = self
            .role(Role::Slider)
            .aria_orientation(Orientation::Horizontal)
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(last.max(0.))
            .aria_numeric_value(current);
        for (action, forward) in
            [(AccessibleAction::Increment, true), (AccessibleAction::Decrement, false)]
        {
            let target = cx.weak_entity();
            item = item.on_a11y_action(action, move |_, w, cx| {
                let _ = target.update(cx, |view, cx| step(view, forward, w, cx));
            });
        }
        item
    }
    /// Canvases often handle down/up separately so a drag does not also
    /// activate a click. Give assistive clients an explicit action.
    fn activate<V: 'static>(
        self,
        cx: &Context<V>,
        action: fn(&mut V, &mut Window, &mut Context<V>),
    ) -> Self {
        let target = cx.weak_entity();
        self.role(Role::Button).on_a11y_action(AccessibleAction::Click, move |_, w, cx| {
            let _ = target.update(cx, |view, cx| action(view, w, cx));
        })
    }
}
impl<T: StatefulInteractiveElement> Measure for T {}
