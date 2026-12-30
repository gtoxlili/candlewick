use super::*;
use crate::{
    calendar,
    market::{AssetClass, Presentation, PriceKind},
    model::{Instrument, PriceRange, Quote},
    ui::chart::header::price_unit,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Instrument,
    Price,
    Return,
    Unit,
    Basis,
    Base,
    Low,
    High,
    Position,
    Delta,
    Feed,
    State,
    Received,
    Source,
    Symbol,
    Id,
}
impl Field {
    pub const ALL: [Field; 16] = [
        Self::Instrument,
        Self::Price,
        Self::Return,
        Self::Unit,
        Self::Basis,
        Self::Base,
        Self::Low,
        Self::High,
        Self::Position,
        Self::Delta,
        Self::Feed,
        Self::State,
        Self::Received,
        Self::Source,
        Self::Symbol,
        Self::Id,
    ];
    pub fn number(self) -> bool {
        matches!(
            self,
            Self::Price
                | Self::Return
                | Self::Base
                | Self::Low
                | Self::High
                | Self::Position
                | Self::Delta
        )
    }
    pub fn name(self, export: bool) -> &'static str {
        use Field::*;
        match self {
            Instrument => t!("study.instrument"),
            Price => t!("board.price"),
            Return => t!("board.change"),
            Unit => t!("board.unit"),
            Basis => t!("board.reference"),
            Base => t!("breadth.basis"),
            Delta => t!("board.delta"),
            High => t!("breadth.highPrice"),
            Low => t!("breadth.lowPrice"),
            Position => t!("board.position"),
            Feed => t!("chart.sheet.source"),
            State => t!("chart.sheet.state"),
            Received if export => t!("board.receivedUtc"),
            Received => t!("board.received"),
            Source if export => t!("board.sourceUtc"),
            Source => t!("board.source"),
            Symbol => t!("board.symbol"),
            Id => t!("board.id"),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Order {
    #[default]
    Watch,
    Rising,
    Falling,
    Magnitude,
}
impl Order {
    pub const ALL: [Self; 4] = [Self::Watch, Self::Rising, Self::Falling, Self::Magnitude];
    pub fn title(self) -> &'static str {
        match self {
            Self::Watch => t!("board.order"),
            Self::Rising => t!("board.top"),
            Self::Falling => t!("board.bottom"),
            Self::Magnitude => t!("board.distance"),
        }
    }
    pub fn sort(self, rows: &mut [Entry]) {
        rows.sort_by(|a, b| {
            let rank = |e: &Entry| {
                e.reading.map(|m| match self {
                    Self::Watch => 0.,
                    Self::Rising => -m.change,
                    Self::Falling => m.change,
                    Self::Magnitude => -m.change.abs(),
                })
            };
            let by_slot = a.index.cmp(&b.index);
            if self == Self::Watch {
                return by_slot;
            }
            match (rank(a), rank(b)) {
                (Some(x), Some(y)) => x.total_cmp(&y).then(by_slot),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                _ => by_slot,
            }
        });
    }
}

pub(super) struct Entry {
    pub index: usize,
    pub item: Instrument,
    show_source: bool,
    class: AssetClass,
    basis: Basis,
    origin: Origin,
    stale: bool,
    quote: Option<Quote>,
    pub reading: Option<Measure>,
    range: Option<PriceRange>,
}

impl Entry {
    pub fn snapshot(market: &Overview, i: usize) -> Self {
        let row = &market.watch.rows[i];
        let reading = market.measure(i);
        let original = market.section.quotes[i];
        let local = matches!(market.basis, Basis::Cut(..));
        // Never fill a gap in local history with the latest quote.
        Self {
            index: i,
            item: row.instrument.clone(),
            show_source: row.show_source,
            class: row.class,
            basis: market.basis,
            origin: market.section.origin,
            stale: !local && row.stale,
            quote: row.quote.filter(|_| !local),
            reading,
            range: original.and_then(|m| m.prices),
        }
    }
    fn reference(&self) -> &'static str {
        match self.origin {
            Origin::High => t!("breadth.highPrice"),
            Origin::Low => t!("breadth.lowPrice"),
            Origin::Reference => match self.basis {
                Basis::Since => t!("breadth.look"),
                Basis::Cut(..) => t!("study.pinned"),
                Basis::Source => match self.class {
                    AssetClass::Crypto | AssetClass::Token => t!("chart.span_rolling24h"),
                    AssetClass::Fund => t!("watch.fromNav"),
                    _ => t!("watch.fromClose"),
                },
            },
        }
    }
    pub fn status(&self) -> &'static str {
        if self.stale {
            return t!("watch.old");
        }
        if matches!(self.basis, Basis::Cut(..)) {
            return if self.reading.is_some() { t!("breadth.map") } else { t!("watch.noSample") };
        }
        let Some(q) = self.quote else { return t!("watch.waiting") };
        if self.basis == Basis::Since && self.reading.is_none() {
            return if self.class == AssetClass::Fund {
                t!("watch.awaitNav")
            } else {
                t!("watch.awaitNext")
            };
        }
        if let Some(session) = q.session {
            return session.label();
        }
        if self.class == AssetClass::Fund {
            t!("chart.overview.published")
        } else if q.time.intraday {
            t!("watch.intraday")
        } else {
            t!("chart.overview.latestQuote")
        }
    }
    pub fn price(&self) -> Option<f64> {
        self.reading.map(|m| m.price).or_else(|| self.quote.map(|q| q.last))
    }
    pub fn unit(&self) -> String {
        let kind = match self.class {
            AssetClass::Fund => Presentation::NetAssetValue,
            AssetClass::Gold => Presentation::Commodity,
            _ => Presentation::Trading,
        };
        price_unit(&self.item.quote, kind)
    }
    fn received(&self) -> Option<i64> {
        self.reading
            .and_then(|m| m.observed)
            .map(|(_, b)| b as i64)
            .or_else(|| self.quote.map(|q| q.time.received as i64))
            .filter(|&t| t > 0)
    }
    fn source(&self, export: bool) -> Option<String> {
        let at = self.quote?.time.source.filter(|&s| s > 0. && s.is_finite())? as i64;
        if let kind @ PriceKind::Nav { .. } = self.item.metadata().price_kind {
            let d = calendar::civil(kind.nav_day(Some(at as f64))?);
            Some(format!("{:04}-{:02}-{:02}", d.year, d.month, d.day))
        } else {
            Some(stamp(at, export))
        }
    }
    pub fn text(&self, field: Field, export: bool) -> String {
        let price = |v: f64| {
            if export { v.to_string() } else { format::quote(v, self.item.decimals) }
        };
        let r = self.reading;
        use Field::*;
        let value =
            match field {
                Instrument if !export && self.show_source => Some(self.item.quote_label()),
                Instrument => Some(self.item.pair_label()),
                Price => self.price().map(price),
                Return => r.map(|m| {
                    if export { m.change.to_string() } else { format::measured_pct(m.change) }
                }),
                Unit => Some(self.unit()),
                Base => r.map(|m| price(m.base)),
                Basis => r.map(|_| self.reference().to_owned()),
                Delta => r.map(|m| {
                    let d = m.price - m.base;
                    if export {
                        d.to_string()
                    } else {
                        format::measured_delta(d, format::decimals(m.price, self.item.decimals))
                    }
                }),
                High => self.range.map(|p| price(p.high)),
                Low => self.range.map(|p| price(p.low)),
                Position => self.range.and_then(|p| p.fraction(r?.price)).map(|f| {
                    if export { (f * 100.).to_string() } else { format!("{:.2}%", f * 100.) }
                }),
                State => Some(self.status().into()),
                Feed => Some(self.item.provider.name().into()),
                Received => self.received().map(|ms| stamp(ms, export)),
                Source => self.source(export),
                Symbol => Some(self.item.symbol.clone()),
                Id => Some(self.item.id()),
            };
        let Some(value) = value.filter(|s| !s.is_empty()) else {
            return if export { String::new() } else { "—".into() };
        };
        if export && !field.number() { text_cell(value) } else { value }
    }
    pub fn ink(&self, field: Field, p: Palette) -> Hsla {
        if self.stale {
            return if field == Field::State { p.brass } else { p.muted };
        }
        match field {
            Field::Price if self.price().is_some() => p.glow,
            Field::Return | Field::Delta => self.reading.map_or(p.faint, |m| p.measured(m.change)),
            Field::Instrument if self.reading.is_none() => p.muted,
            Field::Instrument | Field::Base | Field::High | Field::Low => p.foreground,
            Field::State if self.reading.is_none() => p.brass,
            _ => p.muted,
        }
    }
}

fn stamp(at: i64, export: bool) -> String {
    if export {
        return calendar::iso8601_ms(at);
    }
    let t = calendar::local(at / 1000);
    format!(
        "{:02}/{:02} {:02}:{:02}:{:02}.{:03}",
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second,
        at % 1000
    )
}

/// Provider and user text stays in a single spreadsheet cell. Only the
/// numerical columns intentionally contain signed, unrounded numbers.
fn text_cell(text: String) -> String {
    let text = text.replace(['\t', '\r', '\n'], " ");
    if text.trim_start().starts_with(['=', '+', '-', '@']) { format!("'{text}") } else { text }
}
