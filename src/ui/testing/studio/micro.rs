//! Token quotes without a venue tick size. Check the same number across
//! the bar, a narrow glance, local tape, the chart axis and TSV export.
use super::*;
use crate::model::{Instrument, PriceRange, Venue};

impl Studio {
    pub(super) fn micro(&mut self) {
        self.populate(false);
        let now = portfolio::now_ms() as u64;
        let (tokens, prices) = {
            let mut m = self.app.shared().model();
            let provider = ProviderId::DexScreener;
            let prices = [1.23657e-27, 9.86712e-12, 1.12345e-8, 0.0000123178];
            let mut tokens = Vec::new();
            for (i, name) in ["NANO", "TINY", "DUST", "DROPLET"].into_iter().enumerate() {
                let mut item = Instrument::bare(provider, &format!("solana/demo-{i}"));
                item.base = name.into();
                item.pinned = i == 0;
                item.venue = Some(Venue { chain: "Solana".into(), dex: None });
                provider.provider().validate(&mut item).unwrap();
                tokens.push(item);
            }
            m.settings.watchlist = tokens.clone();
            m.quotes.clear();
            m.feeds.clear();
            m.feeds.entry(provider).or_default().status = Status::Live;
            m.tape = crate::tape::Tape::new(&m.settings);
            self.app.shared().publish_instruments(&mut m);
            for (item, price) in tokens.iter().zip(prices) {
                let id = item.id();
                for k in (0..=40).rev() {
                    let last = price * (1. + (k as f64 * 0.41).sin() * 0.004);
                    let mut q = Quote {
                        last,
                        open: price * 1.017,
                        range: PriceRange::new(price * 0.98, last, price * 1.02),
                        ..Default::default()
                    };
                    q.time.received = (now - k * 5000) as f64;
                    m.tape.record(&id, q);
                    m.quotes.insert(id.clone(), q);
                }
            }
            (tokens, prices)
        };
        assert_eq!(crate::bar::view(&self.app).ticker.unwrap().price, "1.23657e-27");
        let (win, _) = self.open(Kind::Glance, 388., 540., |app, w, cx| {
            cx.new(|cx| ui::glance::Glance::new(app, w, cx))
        });
        self.theme(Locale::ZhCn, true);
        self.frame(win, 860);
        self.matrix(win, "micro");
        self.press(win, "i");
        self.frame(win, 800);
        self.shoot(win, "micro-clock");
        self.press(win, "escape");
        self.press(win, "down");
        self.frame(win, 720);
        self.shoot(win, "micro-fine");
        self.press(win, "a");
        self.frame(win, 510);
        self.shoot(win, "micro-aim");
        self.close(win);

        for (i, price) in prices[..2].iter().copied().enumerate() {
            let (chart, _) =
                self.instrument((1100., 680.), tokens[i].clone(), price, price * 1.017, false);
            self.theme(Locale::ZhCn, true);
            self.frame(chart, 730);
            self.shoot(chart, &format!("micro-plot-{i}"));
            self.cx.update_window(chart, |_, w, cx| w.key_down("space", false, cx)).unwrap();
            self.frame(chart, 640);
            self.shoot(chart, &format!("micro-bands-{i}"));
            self.cx.update_window(chart, |_, w, cx| w.key_up("space", cx)).unwrap();
            self.frame(chart, 600);
            self.press(chart, "x");
            self.frame(chart, 430);
            self.shoot(chart, &format!("micro-sheet-{i}"));
            self.press(chart, primary!("c"));
            self.cx.update(|cx| {
                let cell = cx.read_from_clipboard().and_then(|s| s.text()).expect("current close");
                assert_eq!(cell.parse::<f64>().ok(), Some(price), "full precision: {cell}");
            });
            self.close(chart);
        }
    }
}
