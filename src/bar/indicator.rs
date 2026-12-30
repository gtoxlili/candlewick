//! One slot in the bar. The glyph is its short form, the note explains it
//! in the menu, the tooltip and the screen reader's description.

use crate::{
    market::ProviderId,
    model::{Model, Status},
    portfolio::Portfolio,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Glyph {
    Portfolio,
    Quote,
    Loading,
    Partial,
    Delayed,
    Paused,
    Offline,
    Failed,
}

impl Glyph {
    #[cfg(any(test, all(feature = "test-support", target_os = "macos")))]
    pub const ALL: [Self; 8] = [
        Self::Portfolio,
        Self::Quote,
        Self::Partial,
        Self::Loading,
        Self::Delayed,
        Self::Paused,
        Self::Offline,
        Self::Failed,
    ];

    pub fn svg(self) -> &'static str {
        match self {
            Self::Portfolio => include_str!("../../icons/tray/portfolio.svg"),
            Self::Quote => include_str!("../../icons/tray/quote.svg"),
            Self::Loading => include_str!("../../icons/tray/loading.svg"),
            Self::Partial => include_str!("../../icons/tray/partial.svg"),
            Self::Delayed => include_str!("../../icons/tray/delayed.svg"),
            Self::Paused => include_str!("../../icons/tray/paused.svg"),
            Self::Offline => include_str!("../../icons/tray/offline.svg"),
            Self::Failed => include_str!("../../icons/tray/failed.svg"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Indicator {
    pub glyph: Glyph,
    pub note: Option<String>,
}

impl Indicator {
    fn live(glyph: Glyph) -> Self {
        Self { glyph, note: None }
    }

    fn status(glyph: Glyph, note: impl Into<String>) -> Self {
        Self { glyph, note: Some(note.into()) }
    }

    pub fn quote(model: &Model, item: &crate::model::Instrument, priced: bool) -> Self {
        let provider = item.provider;
        let status = match feed_status(model, provider) {
            Status::Live => model.feeds[&provider].status_for(&item.id()),
            other => other,
        };
        match status {
            Status::Paused => Self::status(Glyph::Paused, t!("status.paused")),
            Status::NoCredentials if priced => {
                Self::status(Glyph::Delayed, t!("tray.lastPrice", source = provider.name()))
            }
            Status::NoCredentials => {
                Self::status(Glyph::Offline, t!("tray.disconnected", source = provider.name()))
            }
            Status::Retrying { .. } | Status::Partial { .. } => Self::status(
                if priced { Glyph::Delayed } else { Glyph::Offline },
                status.caption(provider.name()),
            ),
            Status::Connecting if !priced => {
                Self::status(Glyph::Loading, status.caption(provider.name()))
            }
            _ if !priced => Self::status(Glyph::Loading, t!("holdings.manual.noQuote")),
            _ if model.current_quote(item, &item.id()).is_none() => {
                Self::status(Glyph::Delayed, t!("tray.lastPrice", source = provider.name()))
            }
            _ => Self::live(Glyph::Quote),
        }
    }

    pub fn portfolio(model: &Model, portfolio: &Portfolio) -> Self {
        // A failed read takes precedence even when some instruments are
        // deliberately disconnected. The old total may still be available.
        for account in &portfolio.accounts {
            if let Some(error) = &account.error {
                return Self::status(
                    Glyph::Failed,
                    t!("tray.readFailedBecause", exchange = account.exchange.name(), error = error),
                );
            }
        }
        if let Some(error) = &portfolio.manual_error {
            return Self::status(Glyph::Failed, error);
        }

        if let Some((account, notice)) = portfolio
            .accounts
            .iter()
            .find_map(|a| crate::portfolio::Receipt::issues(&a.receipts).map(|n| (a, n)))
        {
            let excluded =
                portfolio.partial || account.receipts.iter().any(|r| r.received.is_none());
            return Self::status(
                if excluded { Glyph::Partial } else { Glyph::Delayed },
                format!("{}  ·  {notice}", account.exchange.name()),
            );
        }
        let manual = &portfolio.manual_holdings;
        let provider = |h: &crate::manual::Value| h.holding.input.instrument.provider;
        // An omitted holding and a cached price have different consequences:
        // only the former makes the displayed amount a subtotal.
        if portfolio.partial && portfolio.total.is_some() {
            let disconnected = manual.iter().find(|h| {
                h.price.is_none() && feed_status(model, provider(h)) == Status::NoCredentials
            });
            let note = match disconnected {
                Some(h) => t!("tray.excluded", source = provider(h).name()),
                None => t!("tray.partial").to_owned(),
            };
            return Self::status(Glyph::Partial, note);
        }
        if let Some(h) = manual
            .iter()
            .find(|h| h.stale || feed_status(model, provider(h)) == Status::NoCredentials)
        {
            if h.price.is_some()
                && let Some(error) = &h.error
            {
                return Self::status(Glyph::Failed, error);
            }
            let source = &h.holding.input.instrument;
            let quote = Self::quote(model, source, h.price.is_some());
            if quote.glyph != Glyph::Quote {
                return quote;
            }
            // A conversion leg may have expired independently.
            return Self::status(
                Glyph::Delayed,
                t!(
                    "tray.lastPrice",
                    source = h.metadata.usd_conversion.as_ref().unwrap_or(source).provider.name()
                ),
            );
        }
        if portfolio.total.is_none() && !portfolio.assets.is_empty() {
            return Self::status(Glyph::Partial, t!("capital.unvalued"));
        }
        if let Some(account) = portfolio.accounts.iter().find(|view| !view.cached_assets.is_empty())
        {
            return Self::status(
                Glyph::Delayed,
                format!(
                    "{}  ·  {}",
                    account.exchange.name(),
                    t!("capital.cachedParts", count = account.cached_assets.len())
                ),
            );
        }
        if portfolio.total.is_none() {
            return Self::status(Glyph::Loading, t!("common.holdings.reading"));
        }
        Self::live(Glyph::Portfolio)
    }
}

// The setting changes synchronously. The worker publishes NoCredentials a
// little later, and might not even have started on the first render.
fn feed_status(model: &Model, provider: ProviderId) -> Status {
    if provider == ProviderId::Ths && !model.settings.ths_enabled {
        Status::NoCredentials
    } else {
        model.feeds.get(&provider).map(|feed| feed.status).unwrap_or_default()
    }
}
