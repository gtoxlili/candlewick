//! A small JSON score for repeatable experiments. Resolve named targets
//! against the *current* frame, freeze both drag endpoints before moving
//! and keep GPUI frame time separate from the receipt clock.
use super::*;
use crate::{
    market::LiveEvent,
    ui::{chart::model_state::ChartModel, theme::DisplayOptions},
    window::Route,
};
use gpui_kit::{ElementId, Pixels, Point, ScrollDelta, test::TestQueryExt as _};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Script {
    view: Surface,
    size: Option<[f32; 2]>,
    language: Option<Locale>,
    dark: Option<bool>,
    #[serde(default)]
    index: usize,
    #[serde(default)]
    fixture: Fixture,
    #[serde(default)]
    cover: bool,
    #[serde(default)]
    red_up: bool,
    #[serde(default)]
    gap: bool,
    #[serde(default)]
    display: Display,
    epoch_ms: Option<u64>,
    steps: Vec<Step>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum Fixture {
    #[default]
    Mixed,
    First,
    Waiting,
    Empty,
}

#[derive(Deserialize, Copy, Clone)]
#[serde(rename_all = "snake_case")]
enum Surface {
    Glance,
    Desktop,
    Market,
    Chart,
    Holdings,
    Alerts,
    Comparison,
    Hours,
    Recap,
    Settings,
    Search,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Display {
    solid: bool,
    contrast: bool,
    reduce_motion: bool,
}
impl Display {
    fn apply(self, scene: &mut Studio) {
        scene.cx.update(|cx| {
            DisplayOptions {
                solid: self.solid,
                contrast: self.contrast,
                reduce_motion: self.reduce_motion,
            }
            .install(&scene.app, cx)
        });
    }
}

/// String ids, indexed ids, a visible accessibility label or an
/// absolute point. A fractional offset is relative to the chosen id.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Target {
    Id(String),
    Point([f32; 2]),
    Element { id: String, index: Option<usize>, at: Option<[f32; 2]> },
    Label { label: String },
}
impl Target {
    fn point(self, w: &Window) -> Point<Pixels> {
        let (snapshot, [u, v]) = match self {
            Self::Point([x, y]) => return point(px(x), px(y)),
            Self::Id(s) => (w.find(s), [0.5; 2]),
            Self::Element { id, index, at } => {
                let id =
                    if let Some(i) = index { ElementId::named_usize(id, i) } else { id.into() };
                (w.find(id), at.unwrap_or([0.5; 2]))
            }
            Self::Label { label } => (w.find_by_label(&label), [0.5; 2]),
        };
        assert!(snapshot.visible(), "target is offscreen: {:?}", snapshot.path());
        let b = snapshot.bounds();
        point(b.left() + b.size.width * u, b.top() + b.size.height * v)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    Shot(String),
    Frame(u64),
    Film { name: String, frames: usize, ms: u64 },
    Scale(f32),
    Resize([f32; 2]),
    Appearance { language: Locale, dark: bool },
    Display(Display),
    Clock(u64),
    Quote(Tick),
    Key(String),
    Hold(String),
    Release(String),
    Input(String),
    Hover(Target),
    Click(Target),
    Right(Target),
    Drag { from: Target, to: Target, frames: usize, ms: u64, name: Option<String> },
    Scroll { at: Target, pixels: [f32; 2] },
    Pinch { at: Target, delta: f32 },
    Expect(Expect),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tick {
    index: usize,
    last: f64,
    reference: Option<f64>,
    range: Option<[f64; 2]>,
    source_ms: Option<u64>,
    #[serde(default)]
    gap: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expect {
    id: String,
    index: Option<usize>,
    visible: bool,
    label: Option<String>,
    value: Option<String>,
    selected: Option<bool>,
}

impl Expect {
    fn check(self, w: &Window) {
        let target = if let Some(i) = self.index {
            ElementId::named_usize(self.id, i)
        } else {
            self.id.into()
        };
        let snapshot = w.try_find(target.clone());
        assert_eq!(snapshot.as_ref().is_some_and(|e| e.visible()), self.visible, "{target}");
        let element = || snapshot.as_ref().expect("missing assertion target");
        if let Some(label) = self.label {
            assert_eq!(element().label(), Some(label.as_str()), "{target} label");
        }
        if let Some(value) = self.value {
            assert_eq!(element().value(), Some(value.as_str()), "{target} value");
        }
        if let Some(selected) = self.selected {
            assert_eq!(element().selected(), Some(selected), "{target} selection");
        }
    }
}

struct Stage {
    window: AnyWindowHandle,
    chart: Option<(usize, Entity<ChartModel>)>,
}
impl Stage {
    fn clock(&self, s: &mut Studio, millis: u64) {
        let epoch = (portfolio::now_ms() as u64).checked_add(millis).expect("clock overflow");
        crate::test_support::set_clock(epoch);
        if let Some((_, chart)) = &self.chart {
            s.cx.update(|cx| {
                chart.update(cx, |model, cx| {
                    let now = epoch as f64 / 1000.;
                    model.sample_time = Some(now);
                    model.update_clock(now);
                    cx.notify();
                })
            });
        }
    }
    fn of(window: AnyWindowHandle) -> Self {
        Self { window, chart: None }
    }
    fn sample(&self, s: &mut Studio, tick: Tick) {
        use crate::model::PriceRange;
        let Tick { index, last, reference, range, source_ms, gap } = tick;
        assert!(crate::alerts::valid_price(last), "invalid sample price");
        let now = portfolio::now_ms();
        let shared = s.app.shared();
        let mut m = shared.model();
        let item = &m.settings.watchlist[index];
        let id = item.id();
        let provider = item.provider;
        let nav = item.metadata().asset_class == crate::market::AssetClass::Fund;
        m.feeds.entry(provider).or_default().status = Status::Live;
        let q = m.quotes.entry(id.clone()).or_default();
        if let Some(reference) = reference {
            assert!(
                reference == 0. || crate::alerts::valid_price(reference),
                "invalid reference price"
            );
            q.open = reference;
        }
        if let Some(at) = source_ms {
            let source = Some(at as f64);
            if nav && q.time.source != source {
                q.time.previous_nav = q.time.source;
            }
            q.time.source = source;
        }
        q.last = last;
        q.time.received = now;
        if let Some([low, high]) = range {
            assert!(!nav, "fund NAVs do not have an intraday range");
            q.range = Some(PriceRange::new(low, last, high).expect("expected low <= last <= high"));
        } else if let Some(range) = q.range {
            q.range = PriceRange::new(range.low.min(last), last, range.high.max(last));
        }
        let quote = *q;
        if gap {
            m.tape.interrupt_one(&id);
        }
        m.tape.record(&id, quote);
        drop(m);
        s.app.notify(Topic::Quotes);
        if let Some((item, chart)) = &self.chart
            && *item == index
        {
            s.cx.update(|cx| {
                chart.update(cx, |m, cx| {
                    if let Some(mut stats) = m.market().and_then(|v| v.stats()) {
                        stats.last = last;
                        stats.change = (quote.open > 0.).then_some(last - quote.open);
                        stats.change_pct = crate::format::change_pct(last, quote.open);
                        stats.high = stats.high.map(|h| h.max(last));
                        stats.low = stats.low.map(|lo| lo.min(last));
                        stats.source_time = quote.time.source.or(Some(now));
                        m.apply_event(LiveEvent::Stats { stats }, cx);
                    }
                    if !nav {
                        m.apply_event(
                            LiveEvent::Tick { price: last, time: quote.time.source.unwrap_or(now) },
                            cx,
                        );
                    }
                })
            });
        }
        s.cx.run_until_parked();
    }
}

impl Script {
    fn stage(&self, scene: &mut Studio) -> Stage {
        use ui::{
            desktop as desk, glance,
            workspace::{Workspace, palette},
        };
        scene.populate(matches!(self.fixture, Fixture::Mixed));
        {
            let shared = scene.app.shared();
            let mut m = shared.model();
            if matches!(self.fixture, Fixture::Waiting | Fixture::Empty) {
                m.quotes.clear();
                if matches!(self.fixture, Fixture::Empty) {
                    m.settings.watchlist.clear();
                    m.feeds.clear();
                } else {
                    m.feeds.values_mut().for_each(|f| f.status = Status::Connecting);
                }
                m.tape = crate::tape::Tape::new(&m.settings);
            }
            m.settings.cover_balances = self.cover;
            if self.red_up {
                m.settings.color_scheme = crate::model::ColorScheme::RedUp;
            }
            shared.publish_instruments(&mut m);
        }
        i18n::set(self.language.unwrap_or(Locale::ZhCn));
        let watch = ui::watch::Watch::read(&scene.app);
        let row = || watch.rows.get(self.index).expect("instrument index in fixture");
        use Surface::*;
        let [width, height] = self.size.unwrap_or_else(|| match self.view {
            Glance => [glance::WIDTH, glance::height(&scene.app)],
            Desktop => [desk::WIDTH, desk::HEIGHT],
            Search => [palette::WIDTH, palette::HEIGHT],
            Settings => [760., 600.],
            _ => [1200., 760.],
        });
        assert!(width > 0. && height > 0., "expected a positive size");
        Stage::of(match self.view {
            Glance => {
                let watch = watch.rows.get(self.index).map(|r| r.id.clone());
                let replay = matches!(self.fixture, Fixture::Mixed | Fixture::First)
                    .then(|| rewind::history(&scene.app));
                scene
                    .open(Kind::Glance, width, height, move |a, w, cx| {
                        cx.new(|cx| {
                            let mut panel = glance::Glance::new(a, w, cx).at_watch(watch);
                            if let Some(data) = replay {
                                panel.replay_closes(data);
                            }
                            panel
                        })
                    })
                    .0
            }
            Desktop => {
                let start = desk::Start::from_row(row(), None).expect("desktop quote");
                scene
                    .open(Kind::Desktop, width, height, move |a, w, cx| {
                        cx.new(|cx| desk::Desk::new(a, start, w, cx))
                    })
                    .0
            }
            Settings => {
                scene
                    .open(Kind::Settings, width, height, |a, w, cx| {
                        cx.new(|cx| ui::settings::SettingsView::new(a, w, cx))
                    })
                    .0
            }
            Search => {
                let entries = watch
                    .rows
                    .iter()
                    .map(|r| crate::market::Candidate {
                        instrument: r.instrument.clone(),
                        manual: false,
                        liquidity: None,
                    })
                    .collect();
                scene
                    .open(Kind::Search, width, height, move |a, w, cx| {
                        cx.new(|cx| {
                            let mut search = palette::SearchWindow::new(a, w, cx);
                            search.fixture = Some(crate::market::Search {
                                candidates: entries,
                                ..Default::default()
                            });
                            search
                        })
                    })
                    .0
            }
            Chart => {
                let q = row().quote.expect("chart quote");
                let (window, model) = scene.instrument(
                    (width, height),
                    row().instrument.clone(),
                    q.last,
                    q.open,
                    self.gap,
                );
                return Stage { window, chart: Some((self.index, model)) };
            }
            other => {
                let route = match other {
                    Market => Route::Market,
                    Comparison => Route::Comparison,
                    Hours => Route::Hours(Default::default()),
                    Holdings => Route::Portfolio,
                    Alerts => Route::Alerts,
                    Recap => Route::Recap(None),
                    _ => unreachable!(),
                };
                scene
                    .open(Kind::Workspace, width, height, move |a, w, cx| {
                        cx.new(|cx| Workspace::new(a, route, w, cx))
                    })
                    .0
            }
        })
    }
}

impl Studio {
    pub(super) fn play(&mut self) {
        let script: Script = if let Some(file) = std::env::var_os("CANDLEWICK_PLAY") {
            serde_json::from_reader(std::io::BufReader::new(
                std::fs::File::open(file).expect("open local scene"),
            ))
            .expect("scene JSON")
        } else {
            serde_json::from_reader(std::io::stdin().lock())
                .expect("scene JSON on stdin or CANDLEWICK_PLAY")
        };
        assert!(crate::test_support::offline());
        let initial = script.epoch_ms.unwrap_or(EPOCH_MS);
        assert!(initial >= 3_600_000, "leave an hour of history before the opening frame");
        crate::test_support::set_clock(initial);
        let stage = script.stage(self);
        let win = stage.window;
        script.display.apply(self);
        self.theme(script.language.unwrap_or(Locale::ZhCn), script.dark.unwrap_or(true));
        self.frame(win, 0);
        for step in script.steps {
            use Step::*;
            let secondary = matches!(step, Right(_));
            match step {
                Shot(name) => {
                    self.shoot(win, &name);
                    continue;
                }
                Frame(ms) => {
                    self.frame(win, ms);
                    continue;
                }
                Film { name, frames, ms } => {
                    for i in 0..frames {
                        self.frame(win, ms);
                        self.shoot(win, &format!("{name}-{i:03}"));
                    }
                    continue;
                }
                Clock(ms) => stage.clock(self, ms),
                Appearance { language, dark } => self.theme(language, dark),
                Display(pref) => pref.apply(self),
                Scale(scale) => {
                    assert!(scale > 0. && scale.is_finite(), "expected a positive scale");
                    self.cx.simulate_window_scale_factor_change(win, scale);
                }
                Quote(tick) => stage.sample(self, tick),
                Drag { from, to, frames, ms, name } => {
                    assert!(frames > 0);
                    let [start, end] = self
                        .cx
                        .update_window(win, |_, w, cx| {
                            let a = from.point(w);
                            let b = to.point(w);
                            w.pointer_move(a, None, cx);
                            w.pointer_down(a, MouseButton::Left, cx);
                            [a, b]
                        })
                        .unwrap();
                    self.frame(win, 0);
                    for i in 1..=frames {
                        let pos = start + (end - start) * (i as f32 / frames as f32);
                        self.cx
                            .update_window(win, |_, w, cx| {
                                w.pointer_move(pos, Some(MouseButton::Left), cx)
                            })
                            .unwrap();
                        self.frame(win, ms);
                        if let Some(name) = &name {
                            self.shoot(win, &format!("{name}-{i:03}"));
                        }
                    }
                    self.cx
                        .update_window(win, |_, w, cx| w.pointer_up(end, MouseButton::Left, cx))
                        .unwrap();
                }
                input => self
                    .cx
                    .update_window(win, |_, w, cx| match input {
                        Key(key) => w.press(&key, cx),
                        Hold(key) => w.key_down(&key, false, cx),
                        Release(key) => w.key_up(&key, cx),
                        Input(text) => w.input(&text, cx),
                        Hover(target) => w.pointer_move(target.point(w), None, cx),
                        Click(target) | Right(target) => {
                            let pos = target.point(w);
                            w.pointer_move(pos, None, cx);
                            let button =
                                if secondary { MouseButton::Right } else { MouseButton::Left };
                            w.pointer_down(pos, button, cx);
                            w.pointer_up(pos, button, cx);
                        }
                        Scroll { at, pixels: [x, y] } => {
                            let position = at.point(w);
                            w.pointer_move(position, None, cx);
                            w.dispatch_event(
                                gpui_kit::PlatformInput::Scroll(gpui_kit::ScrollEvent {
                                    position,
                                    delta: ScrollDelta::Pixels(point(px(x), px(y))),
                                    ..Default::default()
                                }),
                                cx,
                            );
                        }
                        Pinch { at, delta } => {
                            let position = at.point(w);
                            w.pointer_move(position, None, cx);
                            w.dispatch_event(
                                gpui_kit::PlatformInput::Pinch(gpui_kit::PinchEvent {
                                    position,
                                    delta,
                                    ..Default::default()
                                }),
                                cx,
                            );
                        }
                        Expect(expected) => expected.check(w),
                        Resize(size) => Self::resize(w, cx, size),
                        _ => unreachable!(),
                    })
                    .unwrap(),
            }
            self.frame(win, 0);
        }
        self.close(win);
    }
}
