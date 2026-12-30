//! One reading of the watchlist, used at each viewing distance.

use gpui_kit::{Hsla, IntoElement, Styled};

use crate::{
    app::App,
    format::{self, Direction},
    market::{AssetClass, PriceKind},
    model::{Instrument, Model, Quote, Session},
    tape::{HOUR, Sample, Samples, Since},
    ui::{chart::labels, optics::plate, theme::Palette},
};

#[derive(Clone)]
pub struct Row {
    pub instrument: Instrument,
    pub id: String,
    pub name: String,
    pub detail: String,
    pub show_source: bool,
    pub price: String,
    pub session: Option<&'static str>,
    pub stale: bool,
    pub pinned: bool,
    pub alerted: bool,
    pub quote: Option<Quote>,
    pub class: AssetClass,
    pub cut: candlewick_prism::Cut,
    pub since: Option<Since>,
    pub samples: Samples,
    pub minute: bool,
}

impl Row {
    pub(super) fn read(model: &Model, item: &Instrument, now: u64) -> Self {
        let id = item.id();
        let quote = model.quotes.get(&id).copied();
        let (name, detail) = item.row_label();
        let meta = item.metadata();
        let class = meta.asset_class;
        let current = model.current_quote(item, &id);
        let samples = if class == AssetClass::Fund {
            // NAVs are dated publications, not an intraday price history.
            Samples::default()
        } else {
            model.tape.samples(&id, now.saturating_sub(HOUR))
        };
        Self {
            name,
            show_source: model.settings.show_source(item),
            detail: detail.trim().trim_start_matches('/').to_owned(),
            price: quote.map_or_else(|| "—".to_owned(), |q| format::quote(q.last, item.decimals)),
            session: quote.and_then(|q| q.session).map(Session::label),
            stale: quote.is_some() && current.is_none(),
            pinned: item.pinned && !model.settings.holdings_in_bar,
            alerted: model.alerts.armed.contains_key(&id),
            instrument: item.clone(),
            quote,
            class,
            cut: super::prism::Gauge::cut(class, &meta.asset_id),
            since: current.and_then(|_| model.tape.since(&id)),
            samples,
            minute: current.is_some() && model.tape.has_minute(&id, now),
            id,
        }
    }

    pub fn movement(&self, since: bool) -> Option<f64> {
        let quote = self.quote?;
        let base =
            if since { self.since.filter(|mark| mark.observed)?.start.price } else { quote.open };
        format::change_pct(quote.last, base).filter(|pct| pct.is_finite())
    }

    pub fn has_trail(&self) -> bool {
        self.samples.len() >= 3
            && self
                .samples
                .first()
                .zip(self.samples.last())
                .is_some_and(|(a, b)| b.at.saturating_sub(a.at) >= 20_000)
    }

    pub fn since_range(&self) -> Option<(f64, f64)> {
        if self.stale || self.class == AssetClass::Fund {
            return None;
        }
        let m = self.since.filter(|m| m.observed)?;
        Some((
            format::change_pct(m.low.price, m.start.price)?,
            format::change_pct(m.high.price, m.start.price)?,
        ))
    }

    pub fn live_range(&self) -> Option<crate::model::PriceRange> {
        let q = self.quote.filter(|_| !self.stale)?;
        let range = q.range?;
        crate::model::PriceRange::new(range.low, q.last, range.high)
    }

    pub fn reported_range(&self) -> Option<(f64, f64)> {
        let q = self.quote.filter(|_| !self.stale)?;
        let r = self.live_range()?;
        Some((format::change_pct(r.low, q.open)?, format::change_pct(r.high, q.open)?))
    }

    pub fn basis(&self) -> &'static str {
        match self.class {
            AssetClass::Crypto | AssetClass::Token => t!("chart.span_rolling24h"),
            AssetClass::Fund => t!("watch.fromNav"),
            _ => t!("watch.fromClose"),
        }
    }

    pub fn stamp(&self) -> String {
        let Some(q) = self.quote else { return String::new() };
        quote_stamp(&self.instrument, q)
    }

    pub fn nav_date(&self) -> Option<String> {
        nav_date(self.instrument.metadata().price_kind, self.quote?.time.source)
    }

    pub fn color(&self, since: bool, p: Palette) -> Hsla {
        if self.stale { p.faint } else { p.movement(self.movement(since)) }
    }

    pub fn change(&self, since: bool) -> String {
        self.movement(since).map(format::change_signed).unwrap_or_else(|| "—".into())
    }

    pub fn trend(&self) -> Option<Direction> {
        if self.stale { None } else { self.movement(false).map(format::direction) }
    }
}

pub fn quote_stamp(item: &Instrument, q: Quote) -> String {
    price_stamp(item, q.time.source, q.time.received, q.time.intraday)
}

/// A NAV day is published in the fund's timezone. Only the formatted
/// date belongs in a compact column or between two price readings.
pub fn nav_date(kind: PriceKind, source: Option<f64>) -> Option<String> {
    kind.nav_day(source).map(|s| labels::candle_label(s as f64, 86_400, 0))
}

pub fn stamp(item: &Instrument, source: Option<f64>, received: f64) -> String {
    price_stamp(item, source, received, false)
}

pub fn price_stamp(
    item: &Instrument,
    source: Option<f64>,
    received: f64,
    intraday: bool,
) -> String {
    match (item.metadata().price_kind, source.filter(|t| t.is_finite() && *t > 0.)) {
        (kind @ PriceKind::Nav { .. }, time) => nav_date(kind, time).map_or_else(
            || t!("chart.overview.published").to_owned(),
            |date| format!("{} {date}", t!("chart.overview.navDate")),
        ),
        (_, Some(ms)) => {
            let clock = if intraday {
                t!("watch.intraday")
            } else if item.provider.is_exchange() {
                t!("watch.tickerTime")
            } else {
                t!("chart.overview.quoteTime")
            };
            format!("{clock} {}", labels::candle_label(ms / 1000., 1, 0))
        }
        (_, None) if received > 0. => {
            t!("watch.received", time = labels::candle_label(received / 1000., 1, 0))
        }
        _ => String::new(),
    }
}

pub struct Watch {
    pub armed: usize,
    pub rows: Vec<Row>,
    pub caption: String,
    pub last_look: Option<u64>,
    pub history_span: u64,
    pub now: u64,
}

impl Watch {
    pub fn read(app: &App) -> Self {
        let model = app.shared().model();
        let now = crate::portfolio::now_ms() as u64;
        let rows: Vec<_> =
            model.settings.watchlist.iter().map(|item| Row::read(&model, item, now)).collect();
        let history_span = rows
            .iter()
            .filter_map(|r| r.samples.first())
            .map(|s| now.saturating_sub(s.at))
            .max()
            .unwrap_or(0)
            .clamp(60_000, HOUR);
        Self {
            armed: model
                .alerts
                .all()
                .map_or(0, |list| list.iter().filter(|row| row.triggered.is_none()).count()),
            rows,
            history_span,
            caption: crate::bar::caption(&model),
            last_look: model.tape.last_look().filter(|&time| time <= now),
            now,
        }
    }
}

fn bar(
    g: &mut super::optics::Plate,
    y: f32,
    position: f64,
    reference: Option<f64>,
    ink: Hsla,
    scale: Hsla,
) {
    let w = (g.w - 8.).max(1.);
    let x = |t: f64| 4. + w * t as f32;
    g.fill(4., y - 0.37, w, 0.74, scale.opacity(0.55));
    let ticks = if w > 88. { 20 } else { 8 };
    for i in 0..=ticks {
        let u = f64::from(i) / f64::from(ticks);
        let h = if i == 0 || i == ticks {
            4.
        } else if 2 * i == ticks {
            2.7
        } else {
            1.5
        };
        g.fill(x(u) - 0.35, y - h, 0.7, 2. * h, scale.opacity(0.59));
    }
    if let Some(start) = reference {
        let a = x(start);
        g.fill(a - 0.5, y - 4.6, 1., 9.2, scale);
        g.fill(a.min(x(position)), y - 0.63, (a - x(position)).abs(), 1.26, ink);
    }
    let center = (x(position), y);
    g.bloom(center, 5.4, ink.opacity(0.59));
    g.dot(center, 2.2, ink);
}

pub fn range_caption(row: &Row) -> &'static str {
    row.session.unwrap_or_else(|| {
        if matches!(row.class, AssetClass::Crypto | AssetClass::Token) {
            t!("chart.span_rolling24h")
        } else {
            t!("watch.session")
        }
    })
}

pub fn compass(row: &Row, p: Palette) -> Option<impl IntoElement + Styled + use<>> {
    let q = row.quote.filter(|_| !row.stale)?;
    caliper(row, row.live_range()?, q.last, q.open, false, p)
}

pub fn caliper(
    row: &Row,
    range: crate::model::PriceRange,
    price: f64,
    reference: f64,
    local: bool,
    p: Palette,
) -> Option<impl IntoElement + Styled + use<>> {
    let now = range.fraction(price)?;
    let start = range.fraction(reference);
    let d = format::decimals(price, row.instrument.decimals);
    let label = |v| format::price(v, d);
    let low = label(range.low);
    let high = label(range.high);
    let caption = if local { t!("breadth.localPeriod") } else { range_caption(row) };
    let ink = p.movement(format::change_pct(price, reference));
    Some(plate(move |g, cx| {
        let edge = g.w * 0.377;
        let muted = p.muted;
        let y = g.h - 7.;
        bar(g, 6., now, start, ink, p.muted);
        g.numeral((0., y), low, (10.5, edge), muted, super::optics::Align::Start, cx);
        g.numeral((g.w, y), high, (10.5, edge), muted, super::optics::Align::End, cx);
        g.fit(
            (g.w * 0.5, y),
            caption,
            (10., g.w - 2. * edge),
            muted,
            super::optics::Align::Center,
            cx,
        );
    }))
}

/// Miniature trail from real observations. A gap, a lone reading, and an
/// unchanged price are three different marks. Every row uses the same clock.
pub fn trail(
    row: &Row,
    now: u64,
    duration: u64,
    color: Hsla,
    cursor: Option<(u64, Hsla, Option<Sample>)>,
) -> impl IntoElement + Styled + use<> {
    let data = row.samples.clone();
    let range = row.quote.filter(|_| !row.stale && cursor.is_none()).and_then(|q| {
        let range = q.range?;
        Some((range.fraction(q.last)?, range.fraction(q.open)))
    });
    let young = !row.has_trail();
    plate(move |g, _| {
        // Before the local trail has enough horizontal extent, a straight
        // caliper locates this price in its reported low/high range.
        if young && let Some((position, reference)) = range {
            bar(g, g.h * 0.5, position, reference, color, color);
            return;
        }
        let Some(last) = data.last() else { return };
        let anchor = cursor.and_then(|(_, _, s)| s).filter(|s| s.at >= data[0].at && s.at <= now);
        let (low, high) =
            data.iter().chain(anchor.iter()).fold((last.price, last.price), |(low, high), obs| {
                (low.min(obs.price), high.max(obs.price))
            });
        let span = high - low;
        let (w, h) = (g.w, g.h);
        let at = |s: &Sample| {
            let x = 2. + (w - 5.) * (1. - now.saturating_sub(s.at) as f32 / duration as f32);
            let y =
                if span <= 0. { h * 0.5 } else { 3. + (h - 6.) * ((high - s.price) / span) as f32 };
            (x, y)
        };
        let mut run = Vec::with_capacity(data.len().min(144));
        for obs in &*data {
            if obs.gap && !run.is_empty() {
                g.stroke(run.drain(..), 1.15, color);
            }
            run.push(at(obs));
        }
        if run.len() > 1 {
            g.stroke(run, 1.15, color);
        }
        g.dot(at(last), 1.8, color);
        if let Some((when, ink, _)) = cursor.filter(|(t, _, _)| now.saturating_sub(*t) <= duration)
        {
            let x = 2. + (w - 5.) * (1. - now.saturating_sub(when) as f32 / duration as f32);
            g.fill(x, 0., 0.9, h, ink.opacity(0.66));
            if let Some(mark) = anchor {
                g.dot(at(&mark), 2.1, ink);
            }
        }
    })
}

pub fn price_at(samples: &[Sample], time: u64) -> Option<f64> {
    sample_at(samples, time).map(|s| s.price)
}

pub fn sample_at(samples: &[Sample], time: u64) -> Option<Sample> {
    let i = samples.partition_point(|s| s.at <= time).checked_sub(1)?;
    (time <= through(samples, i)).then_some(samples[i])
}

/// The last millisecond for which the sample can stand. Both the
/// painted intervals and the read head use this inclusive end.
pub fn through(samples: &[Sample], i: usize) -> u64 {
    let at = samples[i].at;
    // A five-second bucket may close just before the pointer. Beyond one
    // further bucket the quote is not identifiable with this instant.
    let end = at.saturating_add(2 * crate::tape::STEP);
    match samples.get(i + 1) {
        Some(next) if next.gap => at,
        Some(next) => end.min(next.at.saturating_sub(1)),
        None => end,
    }
}
