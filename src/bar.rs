//! The shared view for the macOS menu bar and Windows taskbar. The ticker
//! shows a pinned instrument or the portfolio total. The dropdown lists
//! holdings, the local watchlist and feed status.
//!
//! Other threads call [`request_render`], which collapses any burst of updates
//! into one pass on the thread that owns the bar.

mod indicator;
pub(crate) mod wicks;
use wicks::Wicks;

pub use indicator::{Glyph, Indicator};

use std::sync::atomic::Ordering;

use crate::app::App;

use crate::{
    format::{self, Direction},
    i18n::{self, Locale},
    model::{ColorScheme, Instrument, Model, Session},
    platform,
    portfolio::Portfolio,
    update, window,
};

/// Everything the bar shows, taken from the model in one go.
#[derive(Debug, Clone)]
pub struct View {
    pub watchlist: Vec<Instrument>,
    /// The combined portfolio above the watchlist, if there are holdings.
    pub holdings: Option<Holdings>,
    pub rows: Vec<Row>,
    pub ticker: Option<Ticker>,
    /// Why a feed is not live; empty while all are.
    pub caption: String,
    pub scheme: ColorScheme,
    /// The version of a downloaded update a restart would run.
    pub update: Option<String>,
    /// What all of it is said in; another one rebuilds the menu.
    pub locale: Locale,
}

/// A dropdown row: `BTC` `/USDT` `84,002.01` `−0.24%`.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The portfolio, a pinned quote, or an instrument needing attention.
    pub glyph: Option<Glyph>,
    pub name: String,
    /// Shown dimmed after the name, e.g. `/USDT`.
    pub detail: String,
    /// The main number, in the trend color of its direction when it is a
    /// move itself (a PnL); flat for a price.
    pub value: (String, Direction),
    /// Shown dimmed before the change, e.g. `After-hours`.
    pub session: Option<&'static str>,
    pub change: Option<(String, Direction)>,
}

impl Row {
    fn new(name: impl Into<String>, detail: impl Into<String>, value: String) -> Self {
        Self {
            glyph: None,
            name: name.into(),
            detail: detail.into(),
            value: (value, Direction::Flat),
            session: None,
            change: None,
        }
    }

    fn with_change(mut self, pct: Option<f64>) -> Self {
        self.change = pct.map(|pct| (format::change_signed(pct), format::direction(pct)));
        self
    }
}

/// The holdings row and its submenu: the total, what the day did, each
/// account when there are several, the largest assets and positions.
#[derive(Debug, Clone, PartialEq)]
pub struct Holdings {
    /// `Total USD  12,345.67  +1.24%`; the amount is `—` until the first
    /// refresh.
    pub total: Row,
    /// `24h P&L  +152.30`, once there is a total.
    pub day: Option<Row>,
    /// One per exchange, when there is more than one.
    pub accounts: Vec<Row>,
    /// The most valuable, then `Others (n)` for the rest.
    pub assets: Vec<Row>,
    /// The largest unrealized PnL first.
    pub positions: Vec<Row>,
    /// When the holdings were read, or why they could not be.
    pub caption: String,
}

/// Rows of the submenu beyond this many assets or positions fold into one.
const MENU_ASSETS: usize = 6;
const MENU_POSITIONS: usize = 4;

/// One item of the holdings submenu, top to bottom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Slot<'a> {
    /// `View Holdings…`
    Open,
    Separator,
    Header(Section),
    Row(&'a Row),
    /// The dimmed line at the end.
    Caption(&'a str),
}

/// A titled part of the holdings submenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Accounts,
    Assets,
    Positions,
}

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Self::Accounts => t!("common.holdings.accounts"),
            Self::Assets => t!("common.holdings.assets"),
            Self::Positions => t!("common.holdings.positions"),
        }
    }
}

/// How many rows of each kind a submenu holds; the same shape means the
/// same slots, which a built menu can update in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub day: bool,
    pub accounts: usize,
    pub assets: usize,
    pub positions: usize,
}

impl Holdings {
    pub fn shape(&self) -> Shape {
        Shape {
            day: self.day.is_some(),
            accounts: self.accounts.len(),
            assets: self.assets.len(),
            positions: self.positions.len(),
        }
    }

    /// The submenu, item by item: the way in, what the day did, then a
    /// section per kind of row that exists, and when it was read.
    pub fn slots(&self) -> Vec<Slot<'_>> {
        let mut slots = vec![Slot::Open];
        if let Some(day) = &self.day {
            slots.extend([Slot::Separator, Slot::Row(day)]);
        }
        for (section, rows) in [
            (Section::Accounts, &self.accounts),
            (Section::Assets, &self.assets),
            (Section::Positions, &self.positions),
        ] {
            if !rows.is_empty() {
                slots.extend([Slot::Separator, Slot::Header(section)]);
                slots.extend(rows.iter().map(Slot::Row));
            }
        }
        slots.extend([Slot::Separator, Slot::Caption(&self.caption)]);
        slots
    }
}

/// One leading icon, a name for a pinned instrument, and one or two rows of figures.
#[derive(Debug, Clone, PartialEq)]
pub struct Ticker {
    /// Keep the full label even in numbers-only mode, for VoiceOver and hover.
    name: String,
    pub indicator: Indicator,
    show_symbol: bool,
    portfolio: bool,
    /// `—` until the first quote arrives.
    pub price: String,
    /// The change; set once there is a quote, if the change is shown.
    pub change: Option<(String, Direction)>,
    pub two_rows: bool,
    pub wicks: Option<Wicks>,
}

impl Ticker {
    pub fn glyph(&self) -> Option<Glyph> {
        self.show_symbol.then_some(self.indicator.glyph)
    }

    pub fn symbol(&self) -> Option<&str> {
        (self.show_symbol && !self.portfolio).then_some(&self.name)
    }

    pub fn spoken(&self) -> String {
        let mut text = if self.price.is_empty() {
            String::new()
        } else {
            format!("{} {}", self.name, self.price)
        };
        if let Some((change, _)) = &self.change {
            text.push(' ');
            text.push_str(change);
        }
        if let Some(note) = &self.indicator.note {
            text.push_str(" · ");
            text.push_str(note);
        }
        if let Some(wicks) = &self.wicks {
            if !text.is_empty() {
                text.push_str(" · ");
            }
            text.push_str(&wicks.spoken);
        }
        text
    }
}

/// Which of the two trend colors a move takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hue {
    Green,
    Red,
}

/// The color of a rising or falling number under the user's convention;
/// `None` when it did not move.
pub fn hue(direction: Direction, scheme: ColorScheme) -> Option<Hue> {
    match (direction, scheme) {
        (Direction::Up, ColorScheme::GreenUp) | (Direction::Down, ColorScheme::RedUp) => {
            Some(Hue::Green)
        }
        (Direction::Down, ColorScheme::GreenUp) | (Direction::Up, ColorScheme::RedUp) => {
            Some(Hue::Red)
        }
        (Direction::Flat, _) => None,
    }
}

/// What a click in the dropdown asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// The chart of the instrument with this id.
    Chart(String),
    Market,
    Alerts,
    Holdings,
    /// Find any instrument, in or out of the watchlist.
    Search,
    Settings,
    CheckUpdate,
    /// Restart into the downloaded update.
    Update,
    Quit,
}

pub fn perform(app: &App, action: Action) {
    let result = match action {
        Action::Chart(id) => window::show_instrument(app, &id),
        Action::Holdings => window::show(app, window::Route::Portfolio),
        Action::Market => window::show(app, window::Route::Market),
        Action::Alerts => window::show(app, window::Route::Alerts),
        Action::Search => window::search(app),
        Action::Settings => window::open_settings(app),
        Action::CheckUpdate => window::open_settings(app).map(|()| update::check_now(app)),
        Action::Update => {
            update::restart_now(app);
            Ok(())
        }
        Action::Quit => {
            app.exit();
            Ok(())
        }
    };
    if let Err(e) = result {
        log::error!("menu action failed: {e}");
    }
}

/// The dropdown is opening: holdings getting old refresh, so the total in it
/// is current a moment later.
pub fn menu_opening(app: &App) {
    app.shared().control.send_if_modified(|control| {
        let holdings = !control.credentials.exchanges.is_empty();
        if holdings {
            control.holdings_wanted = control.holdings_wanted.wrapping_add(1);
        }
        holdings
    });
}

/// Schedules a redraw on the bar's thread unless one is already pending.
pub fn request_render(app: &App) {
    let shared = app.shared();
    if shared.render_pending.swap(true, Ordering::AcqRel) {
        return;
    }
    if !platform::bar::schedule_render(app) {
        shared.render_pending.store(false, Ordering::Release);
    }
}

/// The current view, for a render that [`request_render`] scheduled (or the
/// first one). Reading it clears the pending flag, so an update arriving from
/// now on schedules another pass.
pub fn view(app: &App) -> View {
    let shared = app.shared();
    shared.render_pending.store(false, Ordering::Release);
    let update = update::ready(app);
    let model = shared.model();
    let portfolio = public_portfolio(&model);
    let (rows, caption) = rows(&model);
    View {
        watchlist: model.settings.watchlist.clone(),
        holdings: if model.settings.cover_balances && model.has_holdings() {
            Some(covered_holdings())
        } else {
            portfolio
                .as_ref()
                .map(|(p, indicator)| holdings(p, indicator, model.settings.hide_below_usd))
        },
        rows,
        ticker: ticker(&model, portfolio.as_ref()),
        caption,
        scheme: model.settings.color_scheme,
        update,
        locale: i18n::current(),
    }
}

// Apply cover before assembling a menu, tooltip or VoiceOver string.
// This path doesn't even need to aggregate before drawing a covered bar.
fn public_portfolio(model: &Model) -> Option<(Portfolio, Indicator)> {
    (!model.settings.cover_balances && model.has_holdings()).then(|| {
        let funds = model.portfolio();
        let indicator = Indicator::portfolio(model, &funds);
        (funds, indicator)
    })
}

fn covered_holdings() -> Holdings {
    Holdings {
        total: Row {
            glyph: Some(Glyph::Portfolio),
            ..Row::new(t!("workspace.holdings"), "", "••••".into())
        },
        day: None,
        accounts: Vec::new(),
        assets: Vec::new(),
        positions: Vec::new(),
        caption: t!("watch.shielded").to_owned(),
    }
}

pub fn preview(model: &Model) -> Option<Ticker> {
    let portfolio = if model.settings.holdings_in_bar { public_portfolio(model) } else { None };
    ticker(model, portfolio.as_ref())
}

fn ticker(model: &Model, portfolio: Option<&(Portfolio, Indicator)>) -> Option<Ticker> {
    let wicks = Wicks::read(model);
    if let Some(mut ticker) = numbers(model, portfolio) {
        ticker.wicks = wicks;
        return Some(ticker);
    }
    Some(Ticker {
        wicks: Some(wicks?),
        indicator: Indicator { glyph: Glyph::Quote, note: None },
        name: String::new(),
        portfolio: false,
        show_symbol: false,
        price: String::new(),
        change: None,
        two_rows: false,
    })
}

/// Show the portfolio when selected and available, else the pinned entry.
fn numbers(model: &Model, portfolio: Option<&(Portfolio, Indicator)>) -> Option<Ticker> {
    let settings = &model.settings;
    if settings.holdings_in_bar && settings.cover_balances && model.has_holdings() {
        return Some(Ticker {
            wicks: None,
            name: t!("watch.shielded").to_owned(),
            indicator: Indicator { glyph: Glyph::Portfolio, note: None },
            show_symbol: settings.show_symbol,
            portfolio: true,
            price: "••••".into(),
            change: None,
            two_rows: false,
        });
    }
    if let Some((portfolio, indicator)) = portfolio.filter(|_| settings.holdings_in_bar) {
        let valuation = &portfolio.valuation;
        return Some(Ticker {
            wicks: None,
            name: t!("common.holdings.total").into(),
            portfolio: true,
            indicator: indicator.clone(),
            show_symbol: settings.show_symbol,
            price: portfolio.total.map_or_else(
                || "—".to_owned(),
                |total| {
                    format!(
                        "{}{}",
                        valuation.currency.symbol(),
                        format::price(
                            total,
                            format::compact_decimals(
                                total,
                                Some(valuation.currency.decimals() as u8),
                            ),
                        )
                    )
                },
            ),
            change: portfolio
                .movement()
                .pct
                .filter(|_| settings.show_change)
                .map(|pct| (format::change_signed(pct), format::direction(pct))),
            two_rows: settings.show_change,
        });
    }
    let pinned = settings.pinned()?;
    let quote = model.quotes.get(&pinned.id());
    Some(Ticker {
        wicks: None,
        name: pinned.compact_label(&settings.watchlist),
        portfolio: false,
        indicator: Indicator::quote(model, pinned, quote.is_some()),
        show_symbol: settings.show_symbol,
        price: quote.map_or_else(
            || "—".to_owned(),
            |q| format::price(q.last, format::compact_decimals(q.last, pinned.decimals)),
        ),
        change: quote
            .filter(|_| settings.show_change)
            .and_then(|q| format::change_pct(q.last, q.open))
            .map(|pct| (format::change_signed(pct), format::direction(pct))),
        two_rows: settings.show_change,
    })
}

/// A signed monetary amount in the color of its sign: `+152.30`.
fn signed(amount: f64, decimals: usize) -> (String, Direction) {
    let text = format::signed(amount, decimals);
    let direction = if text.starts_with('+') {
        Direction::Up
    } else if text.starts_with('−') {
        Direction::Down
    } else {
        Direction::Flat
    };
    (text, direction)
}

fn holdings(portfolio: &Portfolio, indicator: &Indicator, minimum: u32) -> Holdings {
    let decimals = portfolio.valuation.currency.decimals();
    let movement = portfolio.movement();
    let mut total = Row::new(
        if portfolio.partial && portfolio.total.is_some() {
            t!("watch.subtotal")
        } else {
            t!("common.holdings.total")
        },
        format!(" {}", portfolio.valuation.currency.code()),
        portfolio.total.map_or_else(|| "—".to_owned(), |total| format::price(total, decimals)),
    )
    .with_change(movement.pct);
    total.glyph = Some(indicator.glyph);
    let day = movement.known.map(|change| Row {
        value: signed(change, decimals),
        ..Row::new(
            if movement.complete { t!("common.holdings.dayPnl") } else { t!("capital.knownMove") },
            "",
            String::new(),
        )
    });
    let accounts = if portfolio.accounts.len() > 1 {
        portfolio
            .accounts
            .iter()
            .map(|account| {
                let pct = account.movement().pct;
                Row::new(
                    account.exchange.name(),
                    "",
                    account.total.map_or_else(|| "—".to_owned(), |t| format::price(t, decimals)),
                )
                .with_change(pct)
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut assets = Vec::new();
    let mut rest = 0.;
    let mut count = 0;
    for asset in &portfolio.assets {
        let Some(value) = asset.value else { continue };
        if assets.len() >= MENU_ASSETS || asset.below_usd(minimum, portfolio.valuation.rate) {
            count += 1;
            rest += value;
            continue;
        }
        assets.push(
            Row::new(
                asset.asset.clone(),
                format!("  {}", format::amount(asset.amount)),
                format::price(value, decimals),
            )
            .with_change(asset.change_pct.filter(|_| !asset.stable)),
        );
    }
    if count > 0 {
        assets.push(Row::new(
            t!("tray.otherAssets", count = count),
            "",
            format::price(rest, decimals),
        ));
    }
    let positions = portfolio
        .positions
        .iter()
        .take(MENU_POSITIONS)
        .map(|position| {
            let p = &position.position;
            let side =
                if p.long { t!("common.holdings.long") } else { t!("common.holdings.short") };
            let leverage =
                p.leverage.map(|l| format!(" {}x", format::amount(l))).unwrap_or_default();
            Row {
                value: position.pnl_value.map(|pnl| signed(pnl, decimals)).unwrap_or_else(|| {
                    let (text, direction) = signed(p.pnl, 6);
                    (format!("{text} {}", p.pnl_asset), direction)
                }),
                ..Row::new(p.symbol.clone(), format!("  {side}{leverage}"), String::new())
            }
        })
        .collect();
    let caption = indicator
        .note
        .clone()
        .or_else(|| {
            let latest = portfolio
                .accounts
                .iter()
                .filter_map(|a| a.updated)
                .chain(
                    portfolio.manual_holdings.iter().filter_map(|h| h.received.or(h.price_updated)),
                )
                .fold(0.0, f64::max);
            (latest > 0.0).then(|| t!("common.holdings.updated", time = format::clock(latest)))
        })
        .unwrap_or_else(|| t!("common.holdings.reading").to_owned());
    Holdings { total, day, accounts, assets, positions, caption }
}

/// The first feed that isn't live explains itself; empty while all are.
pub(crate) fn caption(model: &Model) -> String {
    model
        .symbols()
        .into_keys()
        .map(|provider| {
            let status = model.feeds.get(&provider).map(|feed| feed.summary()).unwrap_or_default();
            status.caption(provider.name())
        })
        .find(|caption| !caption.is_empty())
        .unwrap_or_default()
}

// The main menu explains the watchlist. A feed used only for holdings
// already has its own explanation in the holdings submenu.
fn rows(model: &Model) -> (Vec<Row>, String) {
    let mut caption = None;
    let rows = model
        .settings
        .watchlist
        .iter()
        .map(|instrument| {
            let quote = model.quotes.get(&instrument.id());
            let indicator = Indicator::quote(model, instrument, quote.is_some());
            let glyph = (instrument.pinned || indicator.note.is_some()).then_some(indicator.glyph);
            if let Some(note) = indicator.note
                && (instrument.pinned || caption.is_none())
            {
                caption = Some(note);
            }
            let (name, mut detail) = instrument.row_label();
            if model.settings.show_source(instrument) {
                detail.push_str(" · ");
                detail.push_str(&instrument.source_label());
            }
            Row {
                glyph,
                session: quote.and_then(|q| q.session).map(Session::label),
                ..Row::new(
                    name,
                    detail,
                    quote.map_or_else(
                        || "—".to_owned(),
                        |q| format::quote(q.last, instrument.decimals),
                    ),
                )
            }
            .with_change(quote.and_then(|q| format::change_pct(q.last, q.open)))
        })
        .collect();
    (rows, caption.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::{
        currency::{Rates, Snapshot},
        manual,
        market::{Feed, ProviderId},
        model::{Quote, Settings, Shared, Status},
        portfolio::{self, Account, Balance, Wallet},
    };

    fn total(model: &Model) -> Ticker {
        let portfolio = model.portfolio();
        let indicator = Indicator::portfolio(model, &portfolio);
        let menu = holdings(&portfolio, &indicator, model.settings.hide_below_usd);
        let ticker = ticker(model, Some(&(portfolio, indicator))).unwrap();
        assert_eq!(menu.total.glyph, ticker.glyph());
        assert!(ticker.symbol().is_none());
        if let Some(note) = &ticker.indicator.note {
            assert_eq!(menu.caption, *note);
            assert!(ticker.spoken().contains(note));
        }
        ticker
    }

    #[test]
    fn covered_bar_never_formats_the_balance_or_enumerates_the_assets() {
        let settings = Settings {
            holdings_in_bar: true,
            cover_balances: true,
            show_change: true,
            ..Default::default()
        };
        let (shared, _) =
            Shared::new(settings, Default::default(), Default::default(), Default::default());
        let mut m = shared.model();
        let exchange = ProviderId::Binance;
        let mut account = Account::new(exchange);
        account.holdings = Some(portfolio::value(
            exchange,
            &[Balance::new(Wallet::Spot, "USDT", 1234567.)],
            &[],
            &Default::default(),
        ));
        m.accounts.insert(exchange, account);
        assert!(public_portfolio(&m).is_none());
        let ticker = preview(&m).unwrap();
        assert!(ticker.change.is_none());
        assert!(!ticker.spoken().contains(|c: char| c.is_ascii_digit()));
        let protected = covered_holdings();
        assert!(
            protected.assets.is_empty()
                && protected.positions.is_empty()
                && protected.accounts.is_empty()
                && protected.day.is_none()
        );
        m.settings.cover_balances = false;
        assert_eq!(preview(&m).unwrap().price, "$1,234,567");
    }

    #[test]
    fn a_disconnected_source_only_affects_the_prices_that_depend_on_it() {
        let settings = Settings { holdings_in_bar: true, ..Settings::default() };
        let (shared, _) =
            Shared::new(settings, Default::default(), Default::default(), Default::default());
        let mut model = shared.model();
        let exchange = ProviderId::Binance;
        let ths = ProviderId::Ths;
        model
            .feeds
            .insert(ths, Feed { status: Status::NoCredentials, stale: true, ..Default::default() });
        model.accounts.insert(exchange, Account::new(exchange));
        assert_eq!(total(&model).glyph(), Some(Glyph::Loading));
        model.accounts.get_mut(&exchange).unwrap().holdings = Some(portfolio::value(
            exchange,
            &[Balance::new(Wallet::Spot, "USDT", 2000.)],
            &[],
            &Default::default(),
        ));
        assert_eq!(total(&model).glyph(), Some(Glyph::Portfolio));

        let instrument = ths.provider().bare("510300.SH").unwrap();
        let id = instrument.id();
        model.manual.entries.push(manual::Holding {
            id: "etf".into(),
            updated: 1.,
            input: manual::Input {
                platform: "Broker".into(),
                instrument,
                amount: 100.,
                cost: None,
            },
        });
        let subtotal = total(&model);
        assert_eq!(subtotal.glyph(), Some(Glyph::Partial));
        assert!(subtotal.spoken().contains(&t!("tray.excluded", source = ths.name())));
        assert_eq!(subtotal.price, "$2,000");
        assert!(model.portfolio().partial);
        model.accounts.get_mut(&exchange).unwrap().error = Some("timeout".into());
        assert_eq!(total(&model).glyph(), Some(Glyph::Failed));
        model.accounts.clear();
        let offline = total(&model);
        assert_eq!(offline.glyph(), Some(Glyph::Offline));
        assert_eq!(offline.price, "—");

        model.exchange_rates.snapshot = Some(Snapshot {
            date: "2026-12-28".into(),
            usd: Rates { cny: 7., jpy: 150., hkd: 7.8 },
        });
        model.quotes.insert(id, Quote { last: 7., open: 6., ..Default::default() });
        let cached = total(&model);
        assert_eq!(cached.glyph(), Some(Glyph::Delayed));
        assert_eq!(cached.price, "$100.00");
        model.settings.ths_enabled = true;
        model.feeds.insert(ths, Feed { status: Status::Live, ..Default::default() });
        assert_eq!(total(&model).glyph(), Some(Glyph::Portfolio));
        assert!(!model.portfolio().partial);
    }

    #[test]
    fn a_pinned_quote_and_its_row_share_one_state() {
        let (shared, _) = Shared::new(
            Settings::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        let mut model = shared.model();
        let provider = ProviderId::Binance;
        let check = |model: &Model, glyph| {
            let ticker = ticker(model, None).unwrap();
            assert_eq!(ticker.glyph(), Some(glyph));
            let (rows, _) = rows(model);
            assert_eq!(rows[0].glyph, ticker.glyph());
            assert_eq!(ticker.symbol(), Some("BTC"));
        };
        check(&model, Glyph::Loading);
        let retry = Status::Retrying { retry_in_secs: 3 };
        model.feeds.insert(provider, Feed { status: retry, stale: true, ..Default::default() });
        check(&model, Glyph::Offline);
        model.quotes.insert(
            "binance:BTCUSDT".into(),
            Quote { last: 1234., open: 1250., ..Default::default() },
        );
        check(&model, Glyph::Delayed);
        model.feeds.get_mut(&provider).unwrap().status = Status::Paused;
        check(&model, Glyph::Paused);
        model.feeds.insert(provider, Feed { status: Status::Live, ..Default::default() });
        check(&model, Glyph::Quote);
        let resumed = std::time::Instant::now();
        model.feeds.get_mut(&provider).unwrap().live_since = Some(resumed);
        check(&model, Glyph::Delayed);
        model.quotes.get_mut("binance:BTCUSDT").unwrap().time.recorded_at = Some(resumed);
        check(&model, Glyph::Quote);
    }

    // A PnL reads with its sign and takes its direction's color; what rounds
    // to zero is flat and unsigned.
    #[test]
    fn signed_amounts_carry_their_direction() {
        assert_eq!(signed(152.3, 2), ("+152.30".to_owned(), Direction::Up));
        assert_eq!(signed(-0.5, 2), ("\u{2212}0.50".to_owned(), Direction::Down));
        assert_eq!(signed(-0.004, 2), ("0.00".to_owned(), Direction::Flat));
        assert_eq!(signed(-0.4, 0), ("0".to_owned(), Direction::Flat));
        assert_eq!(signed(1.4, 0), ("+1".to_owned(), Direction::Up));
    }
}
