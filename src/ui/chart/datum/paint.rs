//! A second ruler to the left of the plot. Labels aligned with the
//! regular grid are expressed in percent. The gold line fixes zero.
//! The origin remains readable even when the price is out of view.
use super::*;
use crate::ui::optics::{
    self,
    Align::{Center, End},
    Plate,
};
use gpui_kit::App;

pub(in crate::ui::chart) fn paint(
    g: &mut Plate,
    p: Palette,
    model: &ChartModel,
    f: Frame,
    ticks: impl Iterator<Item = (f64, f64, f64)>,
    cx: &mut App,
) {
    let x = f.plot_x as f32 - 7.;
    let height = f.plot_h as f32;
    let top = f.plot_y as f32;
    let bottom = top + height;
    let alpha = ((x - 7.) / inset(f.width) as f32).clamp(0., 1.) * f.settled as f32;
    let ink = p.glow.opacity(alpha);
    let warm = p.brass.opacity(alpha);
    g.fill(0., 0., x, bottom + 5., optics::gradient(90., ink.opacity(0.01), ink.opacity(0.072)));
    g.fill(x, top, 0.84, height, ink.opacity(0.46));
    let Some(datum) = model.datum else { return };
    let map = geometry::dated(&f, model.analysis().candles());
    let reading = |v| format::change_pct(v, datum.price);
    let pos = |price| map.y(price) as f32;
    let zero = pos(datum.price);
    let right = (f.plot_x + f.plot_w) as f32;
    let point = model.analysis().pointer.filter(|&pt| map.plot().contains(pt));
    let tip = point.and_then(|_| model.analysis().snapped.map(|a| a.price)).or_else(|| {
        let s = model.market()?.current();
        let latest = s.live().or_else(|| s.candles().last().copied())?;
        (latest.time <= f.right && latest.time + f.candle_width >= f.left).then_some(latest.close)
    });
    let tick_count = ((height / 6.) as usize / 10).max(2) * 10;
    for i in 0..=tick_count {
        let y = top + height * i as f32 / tick_count as f32;
        let len = if i % 10 == 0 {
            5.
        } else if i % 5 == 0 {
            3.2
        } else {
            1.7
        };
        g.fill(x - len, y - 0.34, len, 0.68, ink.opacity(0.42));
    }
    if (top..=bottom).contains(&zero) {
        g.fill(
            x,
            zero - 0.37,
            right - x,
            0.74,
            optics::gradient(90., warm.opacity(0.91), warm.opacity(0.25)),
        );
        if let Origin::Candle { start, seconds, .. } = datum.origin {
            let xt = map.x(start + f64::from(seconds) * 0.5) as f32;
            if xt >= f.plot_x as f32 && xt <= right {
                g.arc((xt, zero), 4.51, (0., std::f32::consts::TAU), 1.2, warm);
                g.dot((xt, zero), 1.7, warm);
            }
        }
    }
    let mark = zero.clamp(top, bottom);
    let needle = tip.and_then(|value| {
        let y = pos(value);
        let change = reading(value)?;
        (y >= top && y <= bottom).then_some((y, change))
    });
    if let Some((y, v)) = needle {
        let tint = p.measured(v).opacity(alpha);
        g.fill(x - 1., y.min(mark), 2., (y - mark).abs(), tint.opacity(0.76));
        g.bloom((x, y), 5.3, tint);
        g.dot((x, y), 2., tint);
    }
    if x < 51. || height < 52. {
        return;
    }
    let y0 = mark.clamp(top + 9., bottom - 9.);
    let mut pointer = None;
    if let Some((y, v)) = needle.filter(|(_, v)| *v != 0.) {
        let adjusted = if (y0 - y).abs() > 25. {
            y
        } else if y0 > top + 29. && (y <= y0 || y0 + 29. > bottom) {
            y0 - 26.
        } else {
            y0 + 26.
        };
        let tint = p.measured(v).opacity(alpha);
        if (y - adjusted).abs() > 1. {
            g.stroke([(x, y), (x - 4., adjusted)], 0.86, tint.opacity(0.72));
        }
        pointer = Some(adjusted);
        g.numeral((x - 6., adjusted), format::measured_pct(v), (11.5, x - 9.), tint, End, cx);
    }
    let mut previous = top - 21.;
    for (value, py, weight) in ticks {
        let y = py as f32;
        if y < top || y > bottom || weight < 0.01 {
            continue;
        }
        g.fill(x - 5., y - 0.46, 6., 0.92, ink.opacity(weight as f32));
        if y - previous < 14.
            || (y - y0).abs() < 23.
            || pointer.is_some_and(|v| (y - v).abs() < 16.)
        {
            continue;
        }
        if let Some(v) = reading(value).filter(|_| value > 0.) {
            g.numeral(
                (x - 8., y),
                format::measured_pct(v),
                (10.5, x - 11.),
                p.muted.opacity(weight as f32 * alpha),
                End,
                cx,
            );
            previous = y;
        }
    }
    let x0 = (x - 4.) * 0.5;
    let label = if zero < top {
        "↑ 0%"
    } else if zero > bottom {
        "↓ 0%"
    } else {
        "0%"
    };
    let extent = x - 7.;
    g.fill(2., y0 - 16., x - 4., 32., optics::gradient(90., warm.alpha(0.), warm.opacity(0.135)));
    g.shape([(x + 3., mark), (x - 2., mark - 3.), (x - 2., mark + 3.)], warm);
    g.numeral(
        (x0 + 1., y0 - 7.),
        format::measured_value(
            datum.price,
            format::decimals(datum.price, model.instrument().and_then(|v| v.decimals)),
        ),
        (11.5, extent),
        warm,
        Center,
        cx,
    );
    g.label((x0 + 1., y0 + 7.), label, 10., warm, Center, cx);
    g.fit((x0 + 1., f.time_axis() as f32 + 14.), datum.title(), (10.5, extent), warm, Center, cx);
}
