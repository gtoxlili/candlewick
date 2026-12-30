//! The current symbol supplies the two instants. A peer can only use
//! what was known at or before each one. The moments we print for a
//! peer are its own, so even a slow poll has an honest time label.

use super::*;
use crate::{
    model::Instrument,
    tape::{Receipt, Receipts, Stamp},
};
use candlewick_prism::minute::{Print, Ribbon};
use std::sync::Arc;

pub(super) struct Track {
    pub id: String,
    pub instrument: Instrument,
    pub values: Receipts,
}

impl Track {
    pub(super) fn name(&self) -> String {
        match self.instrument.metadata().asset_class {
            AssetClass::Fund | AssetClass::Gold => self.instrument.row_label().0,
            _ => self.instrument.pair_label(),
        }
    }
    pub(super) fn price(&self, x: f64) -> String {
        format::quote(x, self.instrument.decimals)
    }
    pub(super) fn read(&self, first: Stamp, last: Stamp) -> Reading {
        let a = self.values.as_of(first);
        let b = self.values.as_of(last);
        Reading {
            a: a.map(|i| self.values.items[i]),
            b: b.map(|i| self.values.items[i]),
            interrupted: a
                .zip(b)
                .is_some_and(|(a, b)| a < b && self.values.items[a + 1..=b].iter().any(|q| q.gap)),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Reading {
    pub a: Option<Receipt>,
    pub b: Option<Receipt>,
    pub interrupted: bool,
}
impl Reading {
    pub fn change(self) -> Option<f64> {
        let (a, b) = (self.a?, self.b?);
        if a.at == b.at {
            return None;
        }
        format::change_pct(b.price, a.price)
    }
}

/// Linear time in milliseconds. Magnification changes the visible interval
/// around the finger, not the geometry of individual price moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct View {
    pub start: f64,
    pub width: f64,
    pub magnification: f64,
}
impl View {
    fn full(data: &[Receipt]) -> Self {
        let start = data[0].at.ms;
        let end = data.last().unwrap().at.ms;
        Self { start: start as f64, width: (end - start).max(1) as f64, magnification: 1. }
    }
    fn fit(self, at: f64, fraction: f64, zoom: f64) -> Self {
        let zoom = zoom.clamp(1., self.width.min(64.));
        let width = self.width / zoom;
        let start = (at - width * fraction).clamp(self.start, self.start + (self.width - width));
        Self { start, width, magnification: zoom }
    }
    pub fn end(self) -> f64 {
        self.start + self.width
    }
    pub fn fraction(self, ms: u64) -> f32 {
        ((ms as f64 - self.start) / self.width) as f32
    }
    pub fn instant(self, u: f32) -> f64 {
        self.start + self.width * u as f64
    }

    fn ticks(self) -> Vec<f32> {
        let step = [1., 2., 5., 10., 20., 50., 100., 200., 500., 1000., 2000., 5000., 10000.]
            .into_iter()
            .find(|&n| self.width / n <= 14.)
            .unwrap_or(10000.);
        let origin = (self.start / step).ceil() * step;
        (0..=14)
            .map(|i| origin + i as f64 * step)
            .take_while(|&t| t <= self.end())
            .map(|v| ((v - self.start) / self.width) as f32)
            .collect()
    }
}

pub(super) struct Roll {
    pub tracks: Vec<Track>,
    pub active: usize,
    pub index: usize,
    pub range: View,
    pub min: usize,
    pub max: usize,
    pub ribbon: Arc<Ribbon>,
    pub common: Option<(usize, usize)>,
}

impl Roll {
    pub fn read(app: &App, id: &str, anchor: Option<Stamp>) -> Option<Self> {
        let model = app.shared().model();
        let now = crate::portfolio::now_ms() as u64;
        let tracks: Vec<_> = model
            .settings
            .watchlist
            .iter()
            .filter_map(|item| {
                let id = item.id();
                model.current_quote(item, &id)?;
                let values = model.tape.receipts(&id, now);
                (values.items.len() >= 2).then(|| Track { id, instrument: item.clone(), values })
            })
            .collect();
        let active = tracks.iter().position(|t| t.id == id)?;
        let range = View::full(&tracks[active].values.items);
        let mut out = Self {
            tracks,
            active,
            common: None,
            index: 0,
            min: 0,
            max: 0,
            range,
            ribbon: Arc::new(Ribbon { prints: vec![], teeth: vec![], roll: 0. }),
        };
        out.load(active, anchor);
        Some(out)
    }
    pub fn track(&self) -> &Track {
        &self.tracks[self.active]
    }
    pub fn items(&self) -> &[Receipt] {
        &self.track().values.items
    }
    pub fn selected(&self) -> Receipt {
        self.items()[self.index]
    }
    pub fn last(&self) -> Receipt {
        *self.items().last().unwrap()
    }

    pub fn load(&mut self, active: usize, anchor: Option<Stamp>) {
        let data = &self.tracks[active].values.items;
        self.active = active;
        self.range = View::full(data);
        self.min = 0;
        self.max = 0;
        for (i, item) in data.iter().enumerate() {
            if item.price < data[self.min].price {
                self.min = i
            }
            if item.price > data[self.max].price {
                self.max = i
            }
        }
        self.index = anchor.map_or(0, |at| data.partition_point(|q| q.at <= at).saturating_sub(1));
        self.common = self.common_start();
        self.expose();
    }

    /// Maximise the number of uninterrupted, two-receipt comparisons
    /// ending at B. Break ties at the earliest eligible A. This depends
    /// on coverage alone: price and direction have no role.
    fn common_start(&self) -> Option<(usize, usize)> {
        let selected = self.items();
        let end = self.last().at;
        let valid = &selected[..selected.len() - 1];
        let first = selected.iter().rposition(|q| q.gap).unwrap_or(0);
        let peers: Vec<_> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != self.active)
            .filter_map(|(_, track)| {
                let q = &track.values;
                let b = q.as_of(end)?;
                let after = q.items[..=b].iter().rposition(|x| x.gap).unwrap_or(0);
                (after < b).then_some((q, after..b))
            })
            .collect();
        if peers.is_empty() {
            return None;
        }
        let mut count = 1;
        let mut best = None;
        for (i, start) in valid.iter().enumerate().skip(first) {
            let n = 1 + peers
                .iter()
                .filter(|(q, range)| q.as_of(start.at).is_some_and(|k| range.contains(&k)))
                .count();
            if n > count {
                best = Some((i, n));
                count = n;
                if n == 1 + peers.len() {
                    break;
                }
            }
        }
        best
    }

    pub fn align(&mut self) {
        if let Some((i, _)) = self.common {
            self.index = i;
            self.zoom(1.);
        }
    }

    pub fn level(&self, q: Receipt) -> f32 {
        let lo = self.items()[self.min].price;
        let hi = self.items()[self.max].price;
        if hi == lo { 0.5 } else { ((q.price - lo) / (hi - lo)) as f32 }
    }
    fn expose(&mut self) {
        let first = self.items()[0].at.ms;
        let view = self.range;
        // Keep the entire visible set, including same-millisecond corrections.
        let prints = self
            .items()
            .iter()
            .filter(|p| (view.start..=view.end()).contains(&(p.at.ms as f64)))
            .map(|&p| Print { time: view.fraction(p.at.ms), level: self.level(p), gap: p.gap })
            .collect();
        self.ribbon = Arc::new(Ribbon {
            prints,
            teeth: view.ticks(),
            roll: ((view.start - first as f64) / view.width * 16.) as f32,
        });
    }

    pub fn move_to(&mut self, index: usize) {
        self.index = index.min(self.items().len() - 1);
        let time = self.selected().at.ms as f64;
        if !(self.range.start..=self.range.end()).contains(&time) {
            self.range = View::full(self.items()).fit(time, 0.5, self.range.magnification);
            self.expose();
        }
    }

    pub fn zoom(&mut self, power: f64) {
        let at = self.selected().at.ms as f64;
        let view = View::full(self.items()).fit(at, 0.5, power);
        if view != self.range {
            self.range = view;
            self.expose();
        }
    }

    pub fn seek(&mut self, fraction: f32, zoom: f64) {
        let instant = self.range.instant(fraction);
        if (self.range.magnification - zoom).abs() > 0.0001 {
            let view = View::full(self.items()).fit(instant, fraction as f64, zoom);
            if view != self.range {
                self.range = view;
                self.expose();
            }
        }
        let target = self.range.instant(fraction);
        let data = self.items();
        let left = data.partition_point(|p| (p.at.ms as f64) < self.range.start);
        let right = data.partition_point(|p| (p.at.ms as f64) <= self.range.end());
        if left >= right {
            // Zooming into empty space cannot create a value. Keep the
            // nearest actual quote in frame, with its own timestamp.
            let i = nearest(data, target);
            self.move_to(i);
            return;
        }
        self.index = left + nearest(&data[left..right], target);
    }
}

fn nearest(data: &[Receipt], target: f64) -> usize {
    let i = data.partition_point(|p| (p.at.ms as f64) <= target);
    if i == 0 {
        0
    } else if i == data.len() || target - data[i - 1].at.ms as f64 <= data[i].at.ms as f64 - target
    {
        i - 1
    } else {
        i
    }
}
