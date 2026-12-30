//! Deterministic local observations for interactive scenes.
use super::*;

impl Studio {
    pub(super) fn populate(&mut self, full: bool) {
        let mut settings = Settings::default();
        let mut prices = vec![(84049.95, 83025.45), (3182.41, 3229.80), (142.37, 139.92)];
        if full {
            settings.ths_enabled = true;
            for (provider, symbol, name, price, open) in [
                (ProviderId::Eastmoney, "118.AU9999", "Au99.99", 874., 868.57),
                (ProviderId::Ths, "510300.SH", "沪深300ETF", 4.231, 4.19),
                (ProviderId::Eastmoney, "150.110022", "易方达消费行业股票", 3.005, 3.003),
                (ProviderId::Ths, "600519.SH", "贵州茅台", 1473.52, 1498.21),
            ] {
                let mut item = provider.provider().bare(symbol).unwrap();
                item.name = Some(name.into());
                settings.watchlist.push(item);
                prices.push((price, open));
            }
        }
        let shared = self.app.shared();
        let mut model = shared.model();
        model.settings = settings.clone();
        model.tape = crate::tape::Tape::new(&settings);
        model.valuations.clear();
        model.alerts = Default::default();
        model.manual = Default::default();
        model.exchange_rates = Default::default();
        model.accounts = if full { ui::holdings::fixtures::accounts() } else { Default::default() };
        model.quotes.clear();
        model.feeds.clear();
        shared.publish_instruments(&mut model);
        let now = portfolio::now_ms().floor() as u64;
        let mut samples = vec![vec![0.; 361]; prices.len()];
        for (i, path) in samples.iter_mut().enumerate() {
            let mut rng = (i as u64 + 3) * 4711;
            let mut noise = || {
                rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                (rng >> 33) as f64 / i32::MAX as f64 - 0.5
            };
            for k in (0..360).rev() {
                let shock = if k == 272 {
                    [0.008, -0.005, 0.005][i % 3]
                } else if k == 91 {
                    -0.0025
                } else {
                    0.
                };
                let drift = [0.000012, -0.000033, 0.000051, 0.000022][i % 4];
                let jitter = (noise() + noise() + noise())
                    * if (235..=280).contains(&k) { 0.0025 } else { 0.0012 };
                path[k] = path[k + 1] - drift - shock - jitter;
            }
        }
        for (step, _) in samples[0].iter().enumerate() {
            for (index, item) in settings.watchlist.iter().enumerate() {
                let (price, open) = prices[index];
                let id = item.id();
                model.feeds.entry(item.provider).or_default().status = Status::Live;
                let age = (360 - step) as u64 * 10_000;
                let nav = item.metadata().asset_class == crate::market::AssetClass::Fund;
                if nav && step > 0 {
                    continue;
                }
                let ratio = if nav { 0. } else { samples[index][step] };
                let mut q = Quote { last: price * (1. + ratio), open, ..Default::default() };
                if !nav && step == 360 {
                    let (low, high) = [
                        (-1.12, 1.82),
                        (-2.71, 0.68),
                        (-0.75, 3.47),
                        (-0.12, 1.15),
                        (-0.43, 1.29),
                        (0., 0.),
                        (-1.72, 0.1),
                    ][index];
                    q.range = crate::model::PriceRange::new(
                        open * (1. + low / 100.),
                        q.last,
                        open * (1. + high / 100.),
                    );
                }
                q.time.received = (now - age) as f64;
                // The panel opens during trading on Friday, Nov 6. The
                // latest published NAV in the fixture is Thursday's.
                q.time.source = nav.then_some(1_793_808_000_000.);
                q.time.previous_nav = q.time.source.map(|t| t - 86_400_000.);
                model.tape.record(&id, q);
                model.quotes.insert(id, q);
            }
            if full && step == 224 {
                model.mark_look(now - 1_360_000);
            }
        }
        drop(model);
        if full && crate::api::get_alerts(&self.app).unwrap().is_empty() {
            let eth = settings.watchlist[1].clone();
            api_create(&self.app, eth, 3250.);
        }
    }

    /// Give each stream a distinct identity without opening a subscription.
    pub(super) fn synthetic(settings: &Settings, i: usize) -> crate::model::Instrument {
        let mut item = settings.watchlist[0].clone();
        item.pinned = false;
        item.base = format!("C{i}");
        item.symbol = format!("C{i}USDT");
        item
    }

    /// A full watchlist with many samples per pixel and several holes.
    pub(super) fn dense(&mut self) {
        let shared = self.app.shared();
        let mut m = shared.model();
        for i in 0..23 {
            let item = Self::synthetic(&m.settings, i);
            m.settings.watchlist.push(item);
        }
        shared.publish_instruments(&mut m);
        let items = m.settings.watchlist.clone();
        // Keep the entire stream chronological, as in production:
        // an apparent clock rollback deliberately resets the tape.
        m.tape = crate::tape::Tape::new(&m.settings);
        let start = portfolio::now_ms() - 719. * 5000.;
        for (i, item) in items.iter().enumerate() {
            let id = item.id();
            if (i >= 7 && i % 9 == 0)
                || item.metadata().asset_class == crate::market::AssetClass::Fund
            {
                continue;
            }
            let value = (f64::from(i as u32) * 1.791).sin() * 4.;
            let mut quote = m.quotes.get(&id).copied().unwrap_or_else(|| Quote {
                last: 100. + value,
                open: 100.,
                ..Default::default()
            });
            let target = quote.last;
            for n in 0..720 {
                let phase = f64::from(n) / 719.;
                quote.last = target
                    * (1. + (1. - phase) * (value * 0.01 + 0.0023 * (phase * 216. + value).cos()));
                quote.time.received = start + 5000. * f64::from(n);
                m.tape.record(&id, quote);
            }
            m.quotes.insert(id, quote);
        }
    }
}
