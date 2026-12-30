//! One collision order for the numeric rail. The crosshair owns its
//! reading, followed by the level being moved, unit cost, the remaining
//! levels front to back, then the quote and ordinary grid. Only the
//! legends yield. Every visible price keeps its actual height.
use super::*;
use crate::ui::chart::{geometry, model::Drawing, ruler};

#[derive(Clone, Copy)]
pub(super) struct Flag {
    value: f64,
    pub(super) y: f64,
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    Cursor,
    Selected,
    Cost,
    Level,
}

fn offer(flags: &mut Vec<Flag>, candidate: Flag) {
    if flags.iter().all(|f| (f.y - candidate.y).abs() >= 20.) {
        flags.push(candidate);
    }
}

impl Painter {
    pub(super) fn reserve(&mut self, m: &ChartModel, cx: &GpuiApp) -> [Option<(f64, f64)>; 2] {
        let flags = &mut self.price_flags;
        flags.clear();
        let Some(frame) = self.chart.frame else {
            return [None, None];
        };
        let a = m.analysis();
        let map = geometry::dated(&frame, a.candles());
        let plot = map.plot();
        let mut reserve = |value, kind| {
            let y = map.y(value);
            if (plot.y..=plot.bottom()).contains(&y) {
                offer(flags, Flag { value, y, kind });
            }
        };
        let mut times = [None, None];
        if let Some(link) = ruler::Reading::read(m, cx) {
            times = link.reservations(frame, m);
        } else if !a.panning
            && !a.dragging()
            && let Some(pt) = a.pointer.filter(|&pt| plot.contains(pt))
            && let Some(anchor) = a.snapped
        {
            reserve(anchor.price, Kind::Cursor);
            if let Some(c) = map.hover(pt.x) {
                // Allow enough space for the date prefix and seconds.
                let x = map.x(c.time + frame.candle_width * 0.5);
                let radius = if frame.candle_width >= 86_400. { 46. } else { 55. };
                let center = (x - radius).max(plot.x).min(plot.right() - 2. * radius) + radius;
                times[0] = Some((center, radius + 6.));
            }
        }
        if let Some(id) = &a.selected
            && let Some(Drawing::Level { price, .. }) = a.drawings.iter().find(|v| v.id() == id)
        {
            reserve(*price, Kind::Selected);
        }
        if let Some(cost) = m.cost_basis() {
            reserve(cost, Kind::Cost);
        }
        for d in a.drawings.iter().rev() {
            if let Drawing::Level { price, .. } = d {
                reserve(*price, Kind::Level);
            }
        }
        times
    }
}

pub(super) fn paint(
    plate: &mut Plate,
    frame: Frame,
    flags: &[Flag],
    decimals: usize,
    p: Palette,
    cx: &mut GpuiApp,
) {
    let x = frame.plot_x + frame.plot_w + 3.;
    let width = (frame.width - x - 5.).min(112.);
    if width <= 18. || frame.settled <= 0. {
        return;
    }
    for flag in flags {
        let color = match flag.kind {
            Kind::Cursor => p.foreground,
            Kind::Selected => p.glow,
            Kind::Cost => p.mint,
            Kind::Level => p.violet,
        }
        .opacity(frame.settled as f32);
        square(plate.window, plate.bounds, x, flag.y - 9., width, 18., color, 4.);
        plate.numeral(
            ((x + width * 0.5) as f32, flag.y as f32),
            format::measured_value(flag.value, decimals),
            (11., width as f32 - 8.),
            p.background.opacity(frame.settled as f32),
            Align::Center,
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stacked_tags_leave_room_for_the_pointer_and_the_nearest_legible_level() {
        let mut marks = vec![];
        for y in [20., 19., 24., 1., 39., 40., 2., 80.] {
            offer(&mut marks, Flag { value: y, y, kind: Kind::Cursor });
        }
        assert_eq!(marks.iter().map(|q| q.y).collect::<Vec<_>>(), [20., 40., 80.]);
    }
}
