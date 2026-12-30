//! Local, one-shot price alerts. Save transitions before publishing their
//! subscriptions or posting notifications.

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};

use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

use crate::{
    app::App,
    format,
    model::{Instrument, Model, Quote, Shared},
};

const MAX_ALERTS: usize = 100;
const TAG_PREFIX: &str = "alert/";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Alert {
    pub id: String,
    pub instrument: Instrument,
    pub target: f64,
    pub direction: Direction,
    /// None while armed.
    pub triggered: Option<Trigger>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    Above,
    Below,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trigger {
    pub price: f64,
    /// Time Candlewick recorded the crossing, in epoch milliseconds.
    pub fired_at: f64,
    /// The quote's source time, when supplied, in epoch milliseconds.
    pub source_time: Option<f64>,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    InvalidInstrument(String),
    #[error("{}", t!("alerts.invalidPrice"))]
    InvalidPrice,
    #[error("{}", t!("alerts.noQuote"))]
    NoQuote,
    #[error("{}", t!("alerts.equalPrice"))]
    EqualPrice,
    #[error("{}", t!("alerts.changedSide"))]
    ChangedSide,
    #[error("{}", t!("alerts.limit", max = MAX_ALERTS))]
    Limit,
    #[error("{}", t!("alerts.notFound"))]
    NotFound,
    #[error("{0}")]
    Unavailable(String),
    #[error("{}", t!("alerts.saveFailed", error = .0))]
    Io(#[from] io::Error),
}

#[derive(Debug, Default)]
pub(crate) struct Store {
    entries: Vec<Alert>,
    error: Option<String>,
    pub(crate) armed: HashMap<String, Instrument>,
}

impl Store {
    pub(crate) fn load(path: &Path) -> Self {
        match Self::read(path) {
            Ok(entries) => {
                let mut store = Self { entries, ..Self::default() };
                store.index();
                store
            }
            Err(error) => {
                log::warn!("cannot read {}: {error}", path.display());
                Self { error: Some(t!("alerts.loadFailed", error = error)), ..Self::default() }
            }
        }
    }

    fn read(path: &Path) -> io::Result<Vec<Alert>> {
        let entries: Vec<Alert> = match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return match fs::symlink_metadata(path) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
                    _ => Err(error),
                };
            }
            Err(error) => return Err(error),
        };
        if entries.len() > MAX_ALERTS {
            return Err(io::Error::other("too many price alerts"));
        }
        let mut ids = HashSet::new();
        for alert in &entries {
            let mut instrument = alert.instrument.clone();
            if alert.id.is_empty()
                || !ids.insert(&alert.id)
                || !valid_price(alert.target)
                || instrument.provider.provider().validate(&mut instrument).is_err()
                || instrument != alert.instrument
                || alert.triggered.is_some_and(|trigger| {
                    !valid_price(trigger.price)
                        || !valid_price(trigger.fired_at)
                        || trigger.source_time.is_some_and(|time| !valid_price(time))
                        || !alert.reached(trigger.price)
                })
            {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid price alert"));
            }
        }
        Ok(entries)
    }

    fn index(&mut self) {
        self.armed.clear();
        for alert in self.entries.iter().filter(|alert| alert.triggered.is_none()) {
            self.armed.insert(alert.instrument.id(), alert.instrument.clone());
        }
    }

    pub(crate) fn instrument(&self, id: &str) -> Option<&Instrument> {
        self.entries.iter().find(|alert| alert.instrument.id() == id).map(|alert| &alert.instrument)
    }

    pub(crate) fn all(&self) -> Result<&[Alert], Error> {
        self.available()?;
        Ok(&self.entries)
    }

    fn available(&self) -> Result<(), Error> {
        match &self.error {
            Some(error) => Err(Error::Unavailable(error.clone())),
            None => Ok(()),
        }
    }

    fn commit(&mut self, path: &Path, next: Vec<Alert>) -> Result<(), Error> {
        self.available()?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(&next).map_err(io::Error::from)?)?;
        fs::rename(&tmp, path)?;
        self.entries = next;
        self.index();
        Ok(())
    }

    pub(crate) fn crossings<'a>(
        &'a self,
        id: &'a str,
        quote: Quote,
    ) -> impl Iterator<Item = (&'a str, Trigger)> {
        let instrument = &self.armed[id];
        self.entries
            .iter()
            .filter(move |alert| {
                alert.triggered.is_none()
                    && alert.instrument.provider == instrument.provider
                    && alert.instrument.symbol == instrument.symbol
                    && alert.reached(quote.last)
            })
            .map(move |alert| {
                (
                    alert.id.as_str(),
                    Trigger {
                        price: quote.last,
                        fired_at: quote.time.received,
                        source_time: quote.time.source.filter(|time| valid_price(*time)),
                    },
                )
            })
    }

    pub(crate) fn fire(
        &mut self,
        path: &Path,
        crossings: HashMap<String, Trigger>,
    ) -> Result<Vec<Alert>, Error> {
        let mut next = self.entries.clone();
        let mut fired = Vec::with_capacity(crossings.len());
        for alert in &mut next {
            if let Some(trigger) = crossings.get(&alert.id) {
                alert.triggered = Some(*trigger);
                fired.push(alert.clone());
            }
        }
        self.commit(path, next)?;
        Ok(fired)
    }
}

impl Alert {
    pub(crate) fn reached(&self, price: f64) -> bool {
        match self.direction {
            Direction::Above => price >= self.target,
            Direction::Below => price <= self.target,
        }
    }
}

pub(crate) fn valid_price(price: f64) -> bool {
    price.is_finite() && price > 0.
}

pub(crate) fn path(shared: &Shared) -> PathBuf {
    shared.settings_path.with_file_name("alerts.json")
}

/// The price a new or re-armed alert is measured against: the shared feed's
/// quote when it is current, else `live`, the last price of a chart's own
/// stream, which the chart passes only while that stream is live. Neither
/// counts while streaming is paused (sleep, a locked screen).
pub(crate) fn baseline(
    shared: &Shared,
    model: &Model,
    instrument: &Instrument,
    live: Option<f64>,
) -> Option<f64> {
    let control = shared.control.borrow();
    if control.paused != 0 || !control.enabled(instrument.provider) {
        return None;
    }
    model
        .current_quote(instrument, &instrument.id())
        .map(|quote| quote.last)
        .or(live.filter(|price| valid_price(*price)))
}

fn direction(
    shared: &Shared,
    model: &Model,
    instrument: &Instrument,
    target: f64,
    live: Option<f64>,
) -> Result<Direction, Error> {
    if !valid_price(target) {
        return Err(Error::InvalidPrice);
    }
    let last = baseline(shared, model, instrument, live).ok_or(Error::NoQuote)?;
    if target > last {
        Ok(Direction::Above)
    } else if target < last {
        Ok(Direction::Below)
    } else {
        Err(Error::EqualPrice)
    }
}

pub(crate) fn list(shared: &Shared, instrument_id: Option<&str>) -> Result<Vec<Alert>, Error> {
    let model = shared.model();
    Ok(model
        .alerts
        .all()?
        .iter()
        .filter(|alert| instrument_id.is_none_or(|id| alert.instrument.id() == id))
        .cloned()
        .collect())
}

/// The quote the user saw when confirming a threshold. A plain absolute
/// threshold has no rendered direction to protect.
pub(crate) struct Target {
    pub price: f64,
    pub displayed: Option<f64>,
}

impl From<f64> for Target {
    fn from(price: f64) -> Self {
        Self { price, displayed: None }
    }
}

pub(crate) fn create(
    shared: &Shared,
    mut instrument: Instrument,
    Target { price: target, displayed }: Target,
    live: Option<f64>,
) -> Result<Alert, Error> {
    shared.update_instruments(|model| {
        model.alerts.available()?;
        if model.alerts.entries.len() >= MAX_ALERTS {
            return Err(Error::Limit);
        }
        instrument
            .provider
            .provider()
            .validate(&mut instrument)
            .map_err(Error::InvalidInstrument)?;
        let direction = direction(shared, model, &instrument, target, live)?;
        // Check inside the same critical section as reading the current
        // quote, saving the rule and publishing its subscription. A feed
        // update cannot reverse a displayed direction between these steps.
        if let Some(shown) = displayed
            && (shown == target || (shown < target) != (direction == Direction::Above))
        {
            return Err(Error::ChangedSide);
        }
        let mut bytes = [0u8; 16];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| io::Error::other("system random number generator unavailable"))?;
        let id = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let alert = Alert { id, instrument, target, direction, triggered: None };
        let mut next = model.alerts.entries.clone();
        next.push(alert.clone());
        model.alerts.commit(&path(shared), next)?;
        Ok(alert)
    })
}

pub(crate) fn remove(shared: &Shared, id: &str) -> Result<(), Error> {
    shared.update_instruments(|model| {
        model.alerts.available()?;
        let mut next = model.alerts.entries.clone();
        let index = next.iter().position(|alert| alert.id == id).ok_or(Error::NotFound)?;
        next.remove(index);
        model.alerts.commit(&path(shared), next)
    })
}

pub(crate) fn rearm(shared: &Shared, id: &str, live: Option<f64>) -> Result<Alert, Error> {
    shared.update_instruments(|model| {
        model.alerts.available()?;
        let mut next = model.alerts.entries.clone();
        let alert = next.iter_mut().find(|alert| alert.id == id).ok_or(Error::NotFound)?;
        alert.direction = direction(shared, model, &alert.instrument, alert.target, live)?;
        alert.triggered = None;
        let alert = alert.clone();
        model.alerts.commit(&path(shared), next)?;
        Ok(alert)
    })
}

pub(crate) fn post(app: &App, alert: Alert) {
    let Some(trigger) = alert.triggered else { return };
    app.on_gpui(move |cx| {
        let instrument = alert.instrument.quote_label();
        let price = format::threshold(trigger.price, alert.instrument.decimals);
        let target = format::threshold(alert.target, alert.instrument.decimals);
        let title = match alert.direction {
            Direction::Above => t!("alerts.roseTo", instrument = instrument, price = target),
            Direction::Below => t!("alerts.fellTo", instrument = instrument, price = target),
        };
        let time_ms = trigger.source_time.unwrap_or(trigger.fired_at);
        let local = crate::calendar::local((time_ms / 1000.).floor() as i64);
        let time = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            local.year, local.month, local.day, local.hour, local.minute, local.second
        );
        let source = alert.instrument.metadata().price_kind;
        let body = if let Some(day) = source.nav_day(trigger.source_time) {
            let date = crate::calendar::civil(day);
            let date = format!("{:04}-{:02}-{:02}", date.year, date.month, date.day);
            t!("alerts.navDate", price = price, date = date)
        } else if trigger.source_time.is_some() {
            t!("alerts.quoteTime", price = price, time = time)
        } else {
            t!("alerts.receivedTime", price = price, time = time)
        };
        cx.show_system_notification(gpui_kit::SystemNotification {
            tag: format!("{TAG_PREFIX}{}", alert.id).into(),
            title: title.into(),
            body: body.into(),
            actions: vec![],
        });
    });
}

pub(crate) fn init(app: &App, cx: &mut gpui_kit::App) {
    cx.set_app_identity(crate::app::IDENTIFIER, crate::app::NAME);
    let app = app.clone();
    cx.on_system_notification_response(move |response, _| {
        let Some(id) = response.tag.strip_prefix(TAG_PREFIX) else { return };
        let route = app
            .shared()
            .model()
            .alerts
            .entries
            .iter()
            .find(|alert| alert.id == id)
            .map(crate::window::Route::alert);
        if let Some(route) = route
            && let Err(error) = crate::window::show(&app, route)
        {
            log::warn!("cannot open chart for price alert {id}: {error}");
        }
    });
}

#[cfg(test)]
mod tests;
