//! Valuation, asset concentration, account coverage and receipts.
use super::*;

impl Studio {
    fn choose_asset_filter(&mut self, settings: AnyWindowHandle, minimum: u32) {
        use gpui_kit::test::TestQueryExt as _;
        self.frame(settings, 160);
        self.cx
            .update_window(settings, |_, w, cx| {
                let label = if minimum == 0 {
                    t!("settings.display.showAll").to_owned()
                } else {
                    format!("< ${minimum}")
                };
                let at = w.find_by_label(&label).bounds().center();
                w.pointer_down(at, MouseButton::Left, cx);
                w.pointer_up(at, MouseButton::Left, cx);
            })
            .unwrap();
        self.frame(settings, 280);
        assert_eq!(crate::model::load(&self.app.shared().settings_path).hide_below_usd, minimum);
    }

    /// Scroll partway through a row. Neither a resize nor a change of
    /// pixel density should replace the asset under the top edge.
    pub(super) fn ledger(&mut self) {
        self.populate(true);
        let (win, _) = self.open(Kind::Workspace, 930., 606., |app, w, cx| {
            cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Portfolio, w, cx))
        });
        self.theme(Locale::ZhCn, true);
        self.frame(win, 800);
        self.shoot(win, "ledger-open");
        let scroll = |w: &mut Window, cx: &mut gpui_kit::App, i: usize, dy: f32| {
            let position = w.find(("asset", i)).bounds().center();
            w.pointer_move(position, None, cx);
            w.dispatch_event(
                gpui_kit::PlatformInput::Scroll(gpui_kit::ScrollEvent {
                    position,
                    delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-dy))),
                    ..Default::default()
                }),
                cx,
            );
        };
        let top = |w: &Window| {
            (0..10usize).find(|i| w.try_find(("asset", *i)).is_some_and(|r| r.visible())).unwrap()
        };
        self.cx
            .update_window(win, |_, w, cx| {
                let end = w.find("capital-basis").bounds().top();
                let bottom = w.find(("asset", 4usize)).bounds().bottom();
                assert!(bottom <= end + px(0.5) && bottom >= end - px(6.));
                scroll(w, cx, 1, 116.);
            })
            .unwrap();
        self.frame(win, 360);
        self.shoot(win, "ledger-middle");
        self.cx
            .update_window(win, |_, w, cx| {
                assert_eq!(top(w), 2);
                Self::resize(w, cx, [1120., 579.]);
            })
            .unwrap();
        self.frame(win, 350);
        self.cx.simulate_window_scale_factor_change(win, 1.5);
        self.frame(win, 270);
        self.shoot(win, "ledger-resized");
        self.cx
            .update_window(win, |_, w, cx| {
                assert_eq!(top(w), 2);
                scroll(w, cx, 4, 650.);
            })
            .unwrap();
        self.frame(win, 240);
        self.press(win, "up");
        self.shoot(win, "ledger-end");
        self.cx
            .update_window(win, |_, w, _| {
                assert_eq!(w.find(("asset", 9usize)).selected(), Some(true));
                assert!(top(w) > 0);
            })
            .unwrap();
        self.close(win);
    }

    pub(super) fn receipt(&mut self) {
        self.populate(true);
        let (window, _) = self.open(Kind::Workspace, 880., 560., |app, w, cx| {
            cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Portfolio, w, cx))
        });
        self.theme(Locale::ZhCn, true);
        self.frame(window, 900);
        self.cx.update_window(window, |_, w, cx| w.click("register-holding", cx)).unwrap();
        self.frame(window, 570);
        self.shoot(window, "register-watch");
        self.cx.update_window(window, |_, w, cx| w.click(("quick-register", 3usize), cx)).unwrap();
        self.frame(window, 180);
        for text in ["少量测试", "20", "810.435"] {
            self.cx.update_window(window, |_, w, cx| w.input(text, cx)).unwrap();
            self.frame(window, 16);
            if text != "810.435" {
                self.cx.update_window(window, |_, w, cx| w.press("tab", cx)).unwrap();
                self.frame(window, 16);
            }
        }
        self.shoot(window, "register-count");
        self.cx
            .update_window(window, |_, w, _| assert!(w.try_find("missing-rate").is_some()))
            .unwrap();
        self.cx.update_window(window, |_, w, cx| w.click("registration-save", cx)).unwrap();
        self.frame(window, 780);
        let record = {
            let model = self.app.shared().model();
            assert_eq!(model.manual.entries.len(), 1);
            let saved = model.manual.entries[0].clone();
            assert_eq!(saved.input.cost, Some(810.435));
            assert_eq!(saved.input.amount, 20.);
            assert_eq!(saved.input.instrument.symbol, "118.AU9999");
            saved
        };
        self.shoot(window, "register-saved");
        self.cx.update_window(window, |_, w, cx| w.click("register-holding", cx)).unwrap();
        self.frame(window, 470);
        self.cx.update_window(window, |_, w, cx| w.click(("quick-register", 3usize), cx)).unwrap();
        self.frame(window, 180);
        self.cx.update_window(window, |_, w, cx| w.input("少量测试", cx)).unwrap();
        self.frame(window, 16);
        self.shoot(window, "register-double");
        self.cx
            .update_window(window, |_, w, cx| {
                assert!(w.try_find("duplicate-notice").is_some());
                w.click("registration-cancel", cx);
            })
            .unwrap();
        self.frame(window, 64);
        crate::api::remove_manual_holding(&self.app, &record.id).unwrap();
        self.close(window);
    }

    /// A liability, fractional coin, depegged stablecoin and very large
    /// holding in the narrowest desk. All values enter via portfolio::value.
    pub(super) fn precision(&mut self) {
        use crate::currency::{Currency, Rates, Snapshot};
        use portfolio::{Account, Balance, Price, Wallet};
        self.populate(false);
        let mut account = Account::new(ProviderId::Okx);
        let positions = [
            ("BTC", 96_421.045_551_03, 84_049.95, 82_100., 71722.48),
            ("PEPE", 9_174_155_175., 0.0000121, 0.0000118, 0.000013249),
            ("USDC", 1_000.917_843, 0.99991, 0.99992, 1.),
            ("ETH", 0.000_000_000_066_321, 3412.10, 3450., 3225.70),
            ("SOL", -0.000_000_001_546, 182.33, 178.20, 184.38),
        ];
        let balances = positions.map(|(label, amount, last, _, cost)| Balance {
            cost: Some(cost),
            pnl: Some((last - cost) * amount),
            ..Balance::new(Wallet::Trading, label, amount)
        });
        let quotes = positions
            .map(|(label, _, last, open, _)| (label.to_string(), Price { last, open }))
            .into();
        account.holdings = Some(portfolio::value(account.exchange, &balances, [], &quotes));
        account.updated = Some(portfolio::now_ms());
        account.checked = account.updated;
        {
            let mut m = self.app.shared().model();
            m.accounts.insert(account.exchange, account);
            m.exchange_rates.snapshot = Some(Snapshot {
                date: "2026-11-06".into(),
                usd: Rates { cny: 7.12, jpy: 153.02, hkd: 7.78 },
            });
            m.settings.currency = Currency::Jpy;
            m.settings.holdings_in_bar = true;
        }
        let (settings, _) = self.open(Kind::Settings, 760., 600., |app, w, cx| {
            cx.new(|cx| ui::settings::SettingsView::new(app, w, cx))
        });
        self.frame(settings, 720);
        self.cx.update_window(settings, |_, w, cx| w.click("settings-page-menu-bar", cx)).unwrap();
        self.frame(settings, 680);
        let (brief, _) = self.open(
            Kind::Glance,
            ui::glance::WIDTH,
            ui::glance::height(&self.app),
            |app, w, cx| cx.new(|cx| ui::glance::Glance::new(app, w, cx)),
        );
        self.frame(brief, 900);
        self.matrix(brief, "precision-pocket");
        self.theme(Locale::ZhCn, true);
        self.press(brief, "up");
        self.cx
            .update_window(brief, |_, w, _| {
                let last = w.find(("brief-asset", 3usize));
                assert_eq!(last.label(), Some("SOL"));
                assert_eq!(last.selected(), Some(true));
            })
            .unwrap();
        let folded = crate::bar::view(&self.app).holdings.unwrap();
        assert!(!folded.assets.iter().any(|a| a.name == "ETH"));
        self.choose_asset_filter(settings, 0);
        self.frame(brief, 280);
        self.cx
            .update_window(brief, |_, w, _| {
                assert_eq!(w.find(("brief-asset", 3usize)).label(), Some("ETH"));
            })
            .unwrap();
        let full = crate::bar::view(&self.app).holdings.unwrap();
        assert!(full.assets.iter().any(|a| a.name == "ETH"));
        assert_eq!(folded.total, full.total);
        assert_eq!(folded.day, full.day);
        self.close(brief);
        let (window, _) = self.open(Kind::Workspace, 800., 720., |app, w, cx| {
            cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Portfolio, w, cx))
        });
        self.frame(window, 800);
        self.cx
            .update_window(window, |_, w, _| {
                assert!(w.try_find("small-toggle").is_none());
                assert!(w.find(("asset", 3usize)).label().unwrap().contains("ETH"));
            })
            .unwrap();
        self.choose_asset_filter(settings, 10);
        self.frame(window, 280);
        self.matrix(window, "precision-filtered");
        self.cx
            .update_window(window, |_, w, cx| {
                w.render_frame(cx);
                assert!(w.try_find(("asset", 3usize)).is_some(), "a tiny debt stays visible");
                assert!(w.try_find(("asset", 4usize)).is_none());
                w.click("small-toggle", cx);
            })
            .unwrap();
        self.frame(window, 220);
        self.matrix(window, "precision");
        assert_eq!(self.app.shared().model().settings.hide_below_usd, 10);
        self.cx
            .update_window(window, |_, w, cx| {
                w.click("view-USD", cx);
                w.render_frame(cx);
                w.click(("asset", 3usize), cx);
            })
            .unwrap();
        self.frame(window, 660);
        self.matrix(window, "precision-audit");
        self.cx.update_window(window, |_, w, cx| w.click("asset-back", cx)).unwrap();
        self.frame(window, 320);

        // Two small balances of the same asset clear $10 together.
        let balances =
            [Balance::new(Wallet::Trading, "USDT", 6.), Balance::new(Wallet::Funding, "USDT", 6.)];
        self.app.shared().model().accounts.get_mut(&ProviderId::Okx).unwrap().holdings =
            Some(portfolio::value(ProviderId::Okx, &balances, [], &quotes));
        self.app.notify(Topic::Portfolio);
        self.frame(window, 520);
        self.cx
            .update_window(window, |_, w, _| {
                assert!(w.find(("asset", 0usize)).label().unwrap().contains("USDT"));
                assert!(w.try_find("small-toggle").is_none());
            })
            .unwrap();
        self.choose_asset_filter(settings, 100);
        self.close(settings);
        self.frame(window, 300);
        self.shoot(window, "precision-all-hidden");
        self.cx
            .update_window(window, |_, w, cx| {
                assert!(w.try_find(("asset", 0usize)).is_none());
                w.click("small-toggle", cx);
            })
            .unwrap();
        self.frame(window, 200);
        self.cx
            .update_window(window, |_, w, _| {
                assert!(w.find(("asset", 0usize)).label().unwrap().contains("USDT"));
            })
            .unwrap();
        self.close(window);
        let (brief, _) = self.open(
            Kind::Glance,
            ui::glance::WIDTH,
            ui::glance::height(&self.app),
            |app, w, cx| cx.new(|cx| ui::glance::Glance::new(app, w, cx)),
        );
        self.frame(brief, 800);
        self.shoot(brief, "precision-pocket-hidden");
        self.cx
            .update_window(brief, |_, w, _| {
                assert!(w.try_find("brief-hidden").is_some());
                assert!(w.try_find(("brief-asset", 0usize)).is_none());
            })
            .unwrap();
        self.close(brief);
    }

    pub(super) fn holdings(&mut self) {
        use crate::currency::{Currency, Rates, Snapshot};
        self.populate(true);
        let items = self.app.shared().model().settings.watchlist.clone();
        for (i, platform, amount, cost) in [
            (5, "支付宝", 12000.5, 2.85),
            (3, "招商银行", 34.621, 787.45),
            (4, "证券账户", 1500., 3.91),
            (5, "银行卡 A", 2400., 2.74),
            (6, "证券账户", 12., 1350.05),
        ] {
            crate::api::create_manual_holding(
                &self.app,
                crate::manual::Input {
                    instrument: items[i].clone(),
                    platform: platform.into(),
                    amount,
                    cost: Some(cost),
                },
            )
            .unwrap();
        }
        {
            let mut model = self.app.shared().model();
            model.exchange_rates.snapshot = Some(Snapshot {
                date: "2026-11-06".into(),
                usd: Rates { cny: 7.12, jpy: 153., hkd: 7.78 },
            });
            model.settings.currency = Currency::Cny;
            let now = portfolio::now_ms() as u64;
            for (provider, account) in &mut model.accounts {
                let h = account.holdings.as_mut().unwrap();
                let live = *provider == ProviderId::Binance;
                use portfolio::{Issue, Segment, Wallet};
                let parts: &[(Segment, Wallet, Option<Issue>)] = if live {
                    &[
                        (Segment::Spot, Wallet::Spot, None),
                        (Segment::UsdFutures, Wallet::UsdFutures, None),
                        (Segment::CoinFutures, Wallet::CoinFutures, None),
                        (Segment::UsdPositions, Wallet::UsdFutures, None),
                        (Segment::CoinPositions, Wallet::CoinFutures, Some(Issue::Refused)),
                        (Segment::Funding, Wallet::Funding, None),
                        (Segment::Flexible, Wallet::Earn, Some(Issue::Offline)),
                        (Segment::Locked, Wallet::Earn, Some(Issue::Refused)),
                    ]
                } else {
                    &[
                        (Segment::Trading, Wallet::Trading, None),
                        (Segment::Positions, Wallet::Trading, None),
                    ]
                };
                h.receipts = parts.iter().map(|&(segment,wallet,issue)| {
                    let age = if issue.is_some() {328_000} else if matches!(segment,Segment::Flexible|Segment::Locked|Segment::Funding){56_000} else {7_000};
                    let received = (issue != Some(Issue::Refused)).then_some(now-age);
                    let included = |a: &&portfolio::Asset| {
                        received.is_some() && !segment.positions()
                            && a.held.iter().any(|l| {
                                matches!(l.source,portfolio::HoldingSource::Exchange{wallet:w,..} if w==wallet)
                            })
                    };
                    let mut symbols:Vec<_>=h.assets.iter().filter(included).map(|a|a.asset.clone()).collect();
                    symbols.sort_unstable();
                    portfolio::Receipt{
                        segment,received,checked:now-6_000,issue,symbols:symbols.into()
                    }
                }).collect();
                for basis in h.pricing.values_mut() {
                    if let portfolio::Pricing::Market { receipt, .. } = basis {
                        *receipt = Some(portfolio::PriceReceipt {
                            at: now - if live { 1_000 } else { 180_000 },
                            live,
                            cached: !live,
                        });
                    }
                }
            }
        }
        self.app.shared().model().settings.holdings_in_bar = true;
        let (panel, _) = self.open(
            Kind::Glance,
            ui::glance::WIDTH,
            ui::glance::height(&self.app),
            |app, w, cx| cx.new(|cx| ui::glance::Glance::new(app, w, cx)),
        );
        self.frame(panel, 812);
        self.matrix(panel, "pocket");
        self.theme(Locale::ZhCn, true);
        self.cx
            .update_window(panel, |_, w, cx| {
                w.render_frame(cx);
                assert!(w.try_find("brief-lens").is_some());
                w.press("down", cx);
                w.key_down("space", false, cx);
            })
            .unwrap();
        self.frame(panel, 670);
        self.shoot(panel, "pocket-flat");
        self.cx
            .update_window(panel, |_, w, cx| {
                w.key_up("space", cx);
                w.press("p", cx);
                w.render_frame(cx);
                assert!(w.try_find("quick-timeline").is_some());
                w.click("quick-holdings", cx);
                w.render_frame(cx);
                assert!(w.try_find("brief-lens").is_some());
            })
            .unwrap();
        self.close(panel);
        self.app.shared().model().settings.holdings_in_bar = false;
        for (width, height) in [(1200., 760.), (880., 560.), (1540., 904.)] {
            let (window, view) = self.open(Kind::Workspace, width, height, |app, w, cx| {
                cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Portfolio, w, cx))
            });
            self.theme(Locale::ZhCn, true);
            self.frame(window, 900);
            self.matrix(window, &format!("holdings-{width}"));
            self.cx.update_window(window, |_, w, _| voice::holdings(w)).unwrap();
            self.theme(Locale::ZhCn, true);
            self.cx
                .update_window(window, |_, w, cx| {
                    let here = w.find(("asset", 0usize)).bounds().center();
                    w.pointer_move(here, None, cx);
                })
                .unwrap();
            self.frame(window, 280);
            self.shoot(window, &format!("raise-{width}"));
            self.reverse(window);
            self.cx.update_window(window, |_, w, cx| w.key_down("space", false, cx)).unwrap();
            if self.motion && width == 1200. {
                for i in 0..=36 {
                    self.shoot(window, &format!("straighten-{i:03}"));
                    self.frame(window, 16);
                }
            } else {
                self.frame(window, 661);
            }
            self.shoot(window, &format!("unrolled-{width}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    w.key_up("space", cx);
                    w.click("view-JPY", cx);
                })
                .unwrap();
            self.frame(window, 685);
            self.shoot(window, &format!("yen-{width}"));
            self.cx.update_window(window, |_, w, cx| w.click("capital-basis", cx)).unwrap();
            self.frame(window, 160);
            self.shoot(window, &format!("unpriced-{width}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    w.render_frame(cx);
                    assert!(w.try_find(("asset", 2usize)).is_none());
                    assert!(w.try_find(("asset", 1usize)).is_some());
                    w.click("capital-basis", cx);
                })
                .unwrap();
            assert_eq!(
                self.app.shared().model().settings.currency,
                Currency::Cny,
                "inspection never persists"
            );
            self.cx
                .update_window(window, |_, w, cx| {
                    w.click("view-USD", cx);
                    w.click("sort-change", cx);
                })
                .unwrap();
            self.frame(window, 750);
            self.shoot(window, &format!("contributors-{width}"));
            self.cx.update_window(window, |_, w, cx| w.click(("asset", 0usize), cx)).unwrap();
            self.cx.run_until_parked();
            self.frame(window, 625);
            self.cx
                .update(|cx| assert!(matches!(view.read(cx).route(), window::Route::Holding(_))));
            self.shoot(window, &format!("exchange-{width}"));
            self.cx.update_window(window, |_, w, cx| w.click("asset-back", cx)).unwrap();
            self.cx.run_until_parked();
            self.frame(window, 40);
            self.cx.update_window(window, |_, w, cx| w.click("capital-accounts", cx)).unwrap();
            self.frame(window, 715);
            self.shoot(window, &format!("venues-{width}"));
            self.cx
                .update_window(window, |_, w, _| {
                    assert!(w.try_find("read-binance-Locked").is_some())
                })
                .unwrap();
            self.matrix(window, &format!("coverage-{width}"));
            self.theme(Locale::ZhCn, true);
            self.cx.update_window(window, |_, w, cx| w.click("capital-positions", cx)).unwrap();
            self.frame(window, 75);
            self.shoot(window, &format!("legs-{width}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    view.update(cx, |desk, cx| {
                        desk.navigate(window::Route::Holding(items[5].metadata().asset_id), w, cx)
                    });
                })
                .unwrap();
            self.frame(window, 675);
            self.shoot(window, &format!("fund-audit-{width}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    w.click(("edit-location", 0usize), cx);
                })
                .unwrap();
            self.frame(window, 250);
            self.shoot(window, &format!("adjust-{width}"));
            self.close(window);
        }
    }
}
