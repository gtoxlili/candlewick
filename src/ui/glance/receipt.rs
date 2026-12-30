//! A day range and a pair of NAVs have different units. Neither needs an
//! invented time series during the first seconds after launch.
use super::*;
use crate::market::PriceKind;
use gpui_kit::component::tooltip::Tooltip;
use optics::Align::{Center, End, Start};

pub(super) fn publication(row: &Row, p: Palette) -> Option<impl IntoElement + Styled + use<>> {
    let quote = row.quote?;
    let kind @ PriceKind::Nav { .. } = row.instrument.metadata().price_kind else {
        return None;
    };
    let dated = |ms: Option<f64>, fallback: &'static str| {
        watch::nav_date(kind, ms).unwrap_or_else(|| fallback.to_owned())
    };
    let before = dated(quote.time.previous_nav, t!("chart.overview.previousValue"));
    let after = dated(quote.time.source, t!("chart.overview.navDate"));
    let price = |v| format::quote(v, row.instrument.decimals);
    let prev = if quote.open > 0. { price(quote.open) } else { "—".into() };
    let last = price(quote.last);
    let pct = row.movement(false);
    let ink = row.color(false, p);
    let label = pct.map(format::change_signed).unwrap_or_else(|| "—".into());
    let title = t!("watch.navPair");
    let row_faded = row.stale;
    let glass = optics::plate(move |g, cx| {
        let y = g.h * 0.5;
        let center = g.w * 0.5;
        let dx = g.w * 0.364;
        let available = g.w * 0.25;
        let left = center - dx;
        let right = center + dx;
        let tone = if row_faded { p.muted } else { p.foreground };
        for (x, date, price, color) in [(left, before, prev, p.muted), (right, after, last, tone)] {
            g.fit((x, y - 9.), date, (11., available), p.muted, Center, cx);
            g.numeral((x, y + 9.), price, (14., available), color, Center, cx);
        }
        g.fit((center, y - 9.), title, (11., 99.), p.muted, Center, cx);
        g.numeral((center, y + 9.), label, (14., 99.), ink, Center, cx);
        // The two facing tabs connect two publications, with no slope
        // or inferred price between them.
        for sign in [-1., 1.] {
            let a = center + sign * (dx - 46.);
            let b = center + sign * 54.;
            let span = (a - b).abs();
            g.fill(a.min(b), y - 0.36, span, 0.72, p.border);
            let x = (a + b) * 0.5;
            if span > 9. {
                g.stroke([(x - 2., y - 3.), (x + 1., y), (x - 2., y + 3.)], 1.15, p.muted);
            }
        }
    });
    Some(glass)
}

pub(super) fn band(row: &Row, p: Palette) -> Option<impl IntoElement + use<>> {
    let q = row.quote.filter(|_| !row.stale)?;
    let range = row.live_range()?;
    let now = range.fraction(q.last)?;
    let start = range.fraction(q.open);
    let places = format::decimals(q.last, row.instrument.decimals);
    let low = format::price(range.low, places);
    let high = format::price(range.high, places);
    let period = watch::range_caption(row);
    let caption = t!("watch.band", period = period, value = format!("{:.1}", now * 100.));
    let ink = row.color(false, p);
    let meter = optics::plate(move |g, cx| {
        let w = g.w - 12.;
        let mid = g.w * 0.5;
        let cy = (g.h - 16.) * 0.52;
        let x = |t: f64| 6. + w * t as f32;
        let last = x(now);
        let z = cy.min(18.);
        // A transparent physical scale. All tick marks use the same
        // linear mapping, including at both beveled edges.
        for i in 0..=100 {
            let t = f64::from(i) * 0.01;
            let k = if i % 10 == 0 {
                0.64
            } else if i % 5 == 0 {
                0.38
            } else {
                0.16
            };
            let side = if i % 10 == 0 { p.faint } else { p.input };
            g.fill(x(t) - 0.4, cy - z * k, 0.8, z * (k + 0.28), side);
        }
        g.fill(6., cy - 0.35, w, 0.7, p.faint);
        let shine = optics::gradient(180., p.glow.alpha(0.025), p.violet.alpha(0.18));
        g.fill(6., cy, w, z * 0.52, shine);
        g.fill(6., cy + z * 0.52, w, 0.65, p.border);
        if let Some(open) = start.map(x) {
            g.fill(open.min(last), cy - 0.79, (last - open).abs(), 1.58, ink);
            g.fill(open - 0.55, cy - z * 0.92, 1.1, z * 1.61, p.muted);
        }
        g.fill(last - 0.5, cy - z * 0.9, 1., z * 1.6, ink);
        g.bloom((last, cy), 10., ink.opacity(0.8));
        g.dot((last, cy), 4.7, p.background);
        g.dot((last, cy), 3.4, ink);
        g.dot((last, cy), 1.55, p.background);
        let y = g.h - 8.;
        let side = g.w * 0.26;
        g.numeral((0., y), low, (11., side), p.muted, Start, cx);
        g.fit((mid, y), caption, (11., g.w - 2. * side), p.muted, Center, cx);
        g.numeral((g.w, y), high, (11., side), p.muted, End, cx);
    })
    .size_full();
    Some(
        div()
            .id("quick-range")
            .test_support()
            .size_full()
            .tooltip(|w, cx| Tooltip::new(t!("watch.bandInfo")).build(w, cx))
            .child(meter),
    )
}
