//! The list has to fit *after* the hero, filters and valuation notes have
//! taken their space. Measure it in the same frame, without guessing the
//! title bar height or doing a second layout on the next tick.
use gpui_kit::{
    App, AvailableSpace, IntoElement, Pixels, Styled, UniformListScrollHandle, Window, canvas, px,
    uniform_list,
};
use std::ops::Range;

#[derive(Clone, Copy)]
pub(in crate::ui) struct Ledger {
    id: &'static str,
    min: f32,
    goal: f32,
    max: f32,
}

/// Fit an integer number of rows, then snap the pitch to device pixels.
pub(in crate::ui) fn row_pitch(space: f32, scale: f32, min: f32, goal: f32) -> (f32, f32) {
    let physical = (space * scale).round();
    let rows = (space / goal).round().min((physical / (min * scale).ceil()).floor()).max(1.);
    let height = (physical / rows).floor().max((min * scale).ceil()) / scale;
    (height, space.min(height * rows))
}

impl Ledger {
    /// Row heights are in logical pixels. The goal is soft, the minimum
    /// keeps both lines of an entry legible on a small screen.
    pub fn new(id: &'static str, minimum: f32, preferred: f32) -> Self {
        Self { id, min: minimum, goal: preferred, max: f32::INFINITY }
    }

    /// A record may be too tall for two to fit, with room to show the
    /// start of the next. Keep related fields within reading distance.
    pub fn max_height(mut self, height: f32) -> Self {
        self.max = height;
        self
    }

    fn fit(self, space: f32, scale: f32) -> (f32, f32) {
        let (line, height) = row_pitch(space, scale, self.min, self.goal);
        (line.min((self.max * scale).floor() / scale), height)
    }

    pub fn list<R, F>(
        self,
        count: usize,
        handle: &UniformListScrollHandle,
        render: F,
    ) -> impl IntoElement + use<R, F>
    where
        R: IntoElement + 'static,
        F: Fn(Range<usize>, Pixels, &mut Window, &mut App) -> Vec<R> + 'static,
    {
        let id = self.id;
        let scroll = handle.clone();
        canvas(
            move |bounds, w, cx| {
                let (line, height) = self.fit(bounds.size.height.into(), w.scale_factor());
                // A resize changes the number of rows and their pitch.
                // Keep the top visible record and its fractional offset.
                {
                    let state = scroll.0.borrow();
                    let base = &state.base_handle;
                    if let Some(first) = base.bounds_for_item(0) {
                        let old = f32::from(first.size.height);
                        if old > 0. && (old - line).abs() > 0.01 {
                            let mut pos = base.offset();
                            pos.y *= line / old;
                            base.set_offset(pos);
                        }
                    }
                }
                let mut list =
                    uniform_list(id, count, move |range, w, cx| render(range, px(line), w, cx))
                        .track_scroll(&scroll)
                        .w(bounds.size.width)
                        .h(px(height))
                        .into_any_element();
                list.prepaint_as_root(
                    bounds.origin,
                    bounds.size.map(AvailableSpace::Definite),
                    w,
                    cx,
                );
                list
            },
            |_, mut list, w, cx| list.paint(w, cx),
        )
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ledger_fits_whole_rows_to_device_pixels() {
        for (min, goal) in [(42., 46.), (46., 50.), (121., 143.), (48., 55.), (36., 38.)] {
            let ledger = Ledger::new("sample", min, goal);
            for scale in [1., 1.25, 1.5, 1.75, 2.] {
                for room in 0..1200 {
                    let h = room as f32 + 0.5;
                    let (line, used) = ledger.fit(h, scale);
                    assert!(
                        line + 0.001 >= min && used <= h && h - used < (h / line).ceil().max(1.)
                    );
                    assert!((line * scale - (line * scale).round()).abs() < 0.001);
                    if line <= h {
                        assert!(((used / line).round() * line - used).abs() <= 0.501);
                    }
                }
            }
        }
    }
}
