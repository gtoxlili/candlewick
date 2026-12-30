//! Common clock and pagination for views that reason about completed
//! closes. Intraday keys name interval ends in UTC seconds. Daily keys
//! encode the printed trading date at UTC midnight, not a trade instant.

use crate::{
    api,
    market::{self, AssetClass, Candle, ProviderId},
    model::Instrument,
};

pub const DAY: i64 = 86400;

use super::chart::market::recovery::Reason;

/// Preserve a cause, not a message in the language of the fetch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Disabled(ProviderId),
    Request(Reason),
    Unavailable,
}

impl Problem {
    pub fn label(self) -> String {
        match self {
            Self::Disabled(id) => disconnected(id),
            Self::Request(reason) => reason.label().into(),
            Self::Unavailable => t!("rewind.error").into(),
        }
    }
}

impl From<api::CommandError> for Problem {
    fn from(e: api::CommandError) -> Self {
        match &e {
            api::CommandError::Market(market::Error::Http(_)) => {
                Self::Request(Reason::from_failure(Some(&e)))
            }
            _ => Self::Unavailable,
        }
    }
}

pub fn disconnected(provider: ProviderId) -> String {
    if crate::app::PREVIEW {
        t!("status.preview", source = provider.name())
    } else {
        t!("tray.disconnected", source = provider.name())
    }
}

pub fn source_action() -> &'static str {
    if crate::app::PREVIEW { t!("workspace.search") } else { t!("settings.crypto.page") }
}

pub fn open_source(app: &crate::app::App) -> std::io::Result<()> {
    if crate::app::PREVIEW {
        crate::window::search(app)
    } else {
        crate::window::open_settings_page(app, super::settings::Page::MarketData)
    }
}

/// A user can replace or remove a source without touching the watchlist.
/// Listen only for changes that can invalidate cached close data.
pub fn on_source<V: 'static>(
    app: &crate::app::App,
    cx: &mut gpui_kit::Context<V>,
    mut changed: impl FnMut(&mut V, ProviderId, &mut gpui_kit::Context<V>) + 'static,
) -> gpui_kit::Task<()> {
    const SOURCES: [ProviderId; 3] =
        [ProviderId::Ths, ProviderId::Longbridge, ProviderId::DexScreener];
    let mut control = app.shared().control.subscribe();
    let read = |c: &crate::model::FeedControl| SOURCES.map(|id| c.access(id));
    let mut prior = read(&control.borrow_and_update());
    cx.spawn(async move |weak, cx| {
        while control.changed().await.is_ok() {
            let next = read(&control.borrow_and_update());
            if prior == next {
                continue;
            }
            if weak
                .update(cx, |view, cx| {
                    for (i, id) in SOURCES.iter().enumerate() {
                        if prior[i] != next[i] {
                            changed(view, *id, cx);
                        }
                    }
                })
                .is_err()
            {
                break;
            }
            prior = next;
        }
    })
}

#[derive(Debug, Clone, Copy)]
pub struct Close {
    pub time: i64,
    pub price: f64,
    pub gap: bool,
    pub origin: market::HistorySource,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Days {
    /// Synchronising histories: never take today's bar.
    Prior,
    /// A single instrument can show a NAV already published for today.
    Published,
}

pub fn completed(
    item: &Instrument,
    interval: i64,
    candles: &[Candle],
    now: i64,
    days: Days,
) -> Vec<Close> {
    let daily = interval == DAY;
    let zone = api::chart_spec(item).day_offset;
    let market = (item.provider == ProviderId::Longbridge)
        .then(|| market::longbridge::market_of(&item.symbol))
        .flatten();
    let date = |t: i64| {
        let offset = market.map_or(zone, |m| m.utc_offset(t));
        (t + offset).div_euclid(DAY) * DAY
    };
    let today = date(now);
    let nav = item.metadata().asset_class == AssetClass::Fund;
    let mut values = Vec::with_capacity(candles.len());
    for bar in candles {
        if !(bar.time > 0.
            && bar.time <= (now + 2 * DAY) as f64
            && bar.time.fract() == 0.
            && bar.close > 0.
            && bar.close.is_finite())
        {
            continue;
        }
        let t = bar.time as i64;
        let time = if daily {
            let key = date(t);
            let published = days == Days::Published
                && (nav || bar.origin == market::HistorySource::ShanghaiGold);
            if key > today || key == today && !published {
                continue;
            }
            key
        } else {
            let end = t + interval;
            if end > now || t % interval != 0 {
                continue;
            }
            end
        };
        values.push(Close { time, price: bar.close, gap: false, origin: bar.origin });
    }
    values.sort_by_key(|p| p.time);
    // Repeated pages can contain the cursor twice. Do not choose
    // arbitrarily between two different prices at the same clock key.
    values.dedup_by(|a, b| {
        if a.time != b.time {
            return false;
        }
        if a.price != b.price {
            b.price = f64::NAN;
        }
        true
    });
    values.retain(|p| p.price.is_finite());
    for i in 1..values.len() {
        values[i].gap = values[i].time - values[i - 1].time > interval;
    }
    values
}

/// A fund page contains at most twenty NAVs. Stop at a non-advancing
/// cursor and cap calls even when the server returns a short page.
pub async fn load(item: Instrument, interval: i64, length: usize) -> Result<Vec<Candle>, Problem> {
    let mut candles = Vec::with_capacity(length);
    let mut end = None;
    let pages =
        if item.metadata().asset_class == AssetClass::Fund { length.div_ceil(20) } else { 1 };
    for _ in 0..pages {
        let part =
            api::chart_history(item.clone(), interval as u32, end, length - candles.len()).await?;
        let Some(first) = part.first() else {
            break;
        };
        if end.is_some_and(|before| first.time >= before) {
            break;
        }
        end = Some(first.time);
        candles.extend(part);
        if candles.len() >= length {
            break;
        }
    }
    Ok(candles)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bar(time: i64, value: f64) -> Candle {
        Candle {
            time: time as f64,
            open: value,
            high: value,
            low: value,
            close: value,
            turnover: Default::default(),
            origin: Default::default(),
        }
    }

    #[test]
    fn only_an_already_published_nav_may_have_todays_date() {
        let nav = ProviderId::Eastmoney.provider().bare("150.110022").unwrap();
        let coin = crate::model::Settings::default().watchlist.remove(0);
        let midnight = 1_704_067_200;
        let rows = [bar(midnight - 28_800, 3.42), bar(midnight + DAY - 28_800, 3.46)];
        let at = midnight + 5;
        assert!(completed(&nav, DAY, &rows, at, Days::Prior).is_empty());
        let today = completed(&nav, DAY, &rows, at, Days::Published);
        assert_eq!((today.len(), today[0].time, today[0].price), (1, midnight, 3.42));
        assert!(completed(&coin, DAY, &[bar(midnight, 56.)], at, Days::Published).is_empty());
    }

    #[test]
    fn repeated_pages_never_add_weight_or_fabricate_a_close() {
        let coin = crate::model::Settings::default().watchlist.remove(0);
        let rows = [
            bar(900, 10.),
            bar(900, 10.),
            bar(2700, 20.),
            bar(1800, 9.),
            bar(1800, 8.),
            bar(3600, 33.),
            bar(1000, 34.),
        ];
        let values = completed(&coin, 900, &rows, 3600, Days::Prior);
        assert_eq!(values.len(), 2);
        assert_eq!((values[0].time, values[1].time), (1800, 3600));
        assert!(values[1].gap);
    }
}
