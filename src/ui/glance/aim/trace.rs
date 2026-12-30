//! Check a proposed alert against locally observed prices, without ever
//! replaying history into the live alert evaluator.
use super::*;
use crate::{tape::Sample, ui::optics::Align};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pick {
    Above,
    Below,
    Nearest,
}

fn compare(data: &[Sample], target: f64, now: f64) -> Option<(Sample, Pick)> {
    if target > now {
        if let Some(hit) = data.iter().rev().find(|s| s.price >= target) {
            return Some((*hit, Pick::Above));
        }
    } else if target < now
        && let Some(hit) = data.iter().rev().find(|s| s.price <= target)
    {
        return Some((*hit, Pick::Below));
    }
    data.iter()
        .rev()
        .min_by(|a, b| (a.price - target).abs().total_cmp(&(b.price - target).abs()))
        .map(|sample| (*sample, Pick::Nearest))
}

pub(super) fn chart(
    row: &Row,
    target: Option<f64>,
    now: Option<f64>,
    p: Palette,
    cx: &mut Context<Glance>,
) -> Div {
    let area = div()
        .mx(px(INSET))
        .flex_1()
        .min_h_0()
        .py(px(10.))
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(4.));
    if !row.has_trail() || now.is_none() {
        let info =
            div().text_color(p.muted).text_size(px(11.)).whitespace_normal().child(t!("aim.rule"));
        if now.is_none() || row.stale {
            return area
                .child(div().text_color(p.amber).text_size(px(11.)).child(format!(
                    "{}   ·   {}",
                    t!("watch.old"),
                    row.stamp()
                )))
                .child(info);
        }
        if let Some(price) = super::super::receipt::publication(row, p) {
            let mut area = area.child(price.w_full().h(px(51.)));
            if let Some(prior) =
                row.quote.map(|q| q.open).filter(|&n| crate::alerts::valid_price(n))
            {
                area = area.child(
                    Button::new("aim-prior")
                        .small()
                        .ghost()
                        .icon(IconName::RotateCcw)
                        .label(t!("aim.usePrior"))
                        .accessibility_label(t!("aim.usePrior"))
                        .on_click(
                            cx.listener(move |this, _, w, cx| this.exact_target(prior, w, cx)),
                        ),
                );
            }
            return area.child(info);
        }
        return area
            .children(
                super::super::receipt::band(row, p)
                    .map(|band| div().w_full().h(px(56.)).child(band)),
            )
            .child(div().text_color(p.muted).text_size(px(11.)).child(row.stamp()))
            .child(info);
    }
    let data = row.samples.clone();
    let count = data.len();
    let captured = target.zip(now).and_then(|(a, b)| compare(&data, a, b));
    let decimals = row.instrument.decimals;
    let message = captured.map_or_else(
        || t!("aim.rule").to_owned(),
        |(sample, kind)| {
            let title = match kind {
                Pick::Above => t!("aim.met", test = "≥"),
                Pick::Below => t!("aim.met", test = "≤"),
                Pick::Nearest => t!("aim.nearest").to_owned(),
            };
            format!(
                "{title}    {}   ·   {}",
                format::clock(sample.at as f64),
                format::quote(sample.price, decimals)
            )
        },
    );
    let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let drawn = bounds.clone();
    let readings = data.clone();
    let line = optics::plate(move |g, cx| {
        drawn.set(g.bounds);
        let first = data[0].at;
        let end = data[count - 1].at;
        let lo = data.iter().map(|s| s.price).chain(target).fold(f64::INFINITY, f64::min);
        let hi = data.iter().map(|s| s.price).chain(target).fold(f64::NEG_INFINITY, f64::max);
        let (w, h) = (g.w - 6., g.h - 24.);
        if h < 7. {
            return;
        }
        let price =
            |v| if hi == lo { 4. + h * 0.5 } else { 4. + h * ((hi - v) / (hi - lo)) as f32 };
        let xy =
            |s: &Sample| (3. + w * ((s.at - first) as f32 / (end - first) as f32), price(s.price));
        for i in 0..=60 {
            let n = if i % 10 == 0 { 4.5 } else { 1.8 };
            g.fill(3. + w * i as f32 / 60., 7. + h - n, 0.68, n, p.input);
        }
        if let Some(n) = target {
            let y = price(n);
            g.fill(1., y, w + 4., 0.88, p.brass.opacity(0.83));
            g.dot((3., y), 2.35, p.brass);
        }
        for run in data.chunk_by(|_, b| !b.gap) {
            let a = xy(&run[0]);
            if run.len() == 1 {
                g.dot(a, 1.45, p.glow);
                continue;
            }
            let b = xy(&run[run.len() - 1]);
            g.shape(
                run.iter().map(xy).chain([(b.0, h + 7.), (a.0, h + 7.)]),
                optics::gradient(180., p.glow.alpha(0.19), p.glow.alpha(0.)),
            );
            g.stroke(run.iter().map(xy), 1.25, p.glow);
        }
        if let Some((mark, _)) = captured {
            let (x, y) = xy(&mark);
            g.fill(x, 1., 0.82, h + 6., p.brass.opacity(0.55));
            g.bloom((x, y), 8., p.brass.alpha(0.45));
            g.dot((x, y), 3.25, p.brass);
            g.dot((x, y), 1.5, p.background);
        }
        let y = g.h - 7.;
        g.label((0., y), format::clock(first as f64), 10., p.muted, Align::Start, cx);
        g.label((g.w, y), format::clock(end as f64), 10., p.muted, Align::End, cx);
        g.fit(
            (g.w * 0.5, y),
            t!("aim.samples", n = count),
            (10.5, g.w - 116.),
            p.muted,
            Align::Center,
            cx,
        );
    });
    let trace = div()
        .id("aim-path")
        .test_support()
        .cursor_pointer()
        .flex_1()
        .min_h_0()
        .tooltip(|w, cx| Tooltip::new(t!("aim.useSample")).build(w, cx))
        .child(line.size_full())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                let rect = bounds.get();
                let u = ((f32::from(e.position.x - rect.left()) - 3.)
                    / (f32::from(rect.size.width) - 6.).max(1.))
                .clamp(0., 1.);
                let start = readings[0].at;
                let at = start + (u * (readings[count - 1].at - start) as f32).round() as u64;
                if let Some(s) = watch::sample_at(&readings, at) {
                    this.exact_target(s.price, w, cx);
                }
            }),
        );
    area.child(trace).child(div().text_size(px(11.)).text_color(p.muted).truncate().child(message))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn choose_observed_prices_without_interpolating_gaps() {
        let data = [99., 103., 99., 102., 98.].map(|price| Sample { price, at: 0, gap: true });
        assert_eq!(compare(&data, 101., 98.), Some((data[3], Pick::Above)));
        assert_eq!(compare(&data, 99., 105.), Some((data[4], Pick::Below)));
        assert_eq!(compare(&data, 104., 98.), Some((data[1], Pick::Nearest)));
        assert_eq!(compare(&[], 104., 98.), None);
    }
}
