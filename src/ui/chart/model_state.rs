//! Chart state and the requests that update it.

mod activity;
mod completion;
mod journal;

use std::{cell::Cell, collections::BTreeSet, rc::Rc, time::Duration};

use gpui_kit::{Context, Task};

use super::{
    Bookmark,
    analysis::Analysis,
    bookmark::Placement,
    geometry::Frame,
    market::{
        Action, LoadToken, Market, OlderPage, PAGE, VisibleStats,
        recovery::{Fault, Reason},
    },
    viewport::{Viewport, ViewportEvent},
};
use crate::{
    api,
    app::{App, Topic},
    market::{Candle, ChartMode, ChartSpec, FeedState, IntervalSpec, LiveEvent, Presentation},
    model::Instrument,
    ui::{
        self,
        prefs::{ChartPrefs, IndicatorChoice, Mode, SideTab},
    },
};

/// State shared by all parts of one chart window. Mutation commands notify observers.
pub struct ChartModel {
    app: App,
    /// What the window asked to show; `instrument` is its newest record.
    target: Option<Instrument>,
    holding: api::ChartPosition,
    pub(super) volume: super::volume::Lane,
    pub(super) logarithmic: bool,
    pub(super) datum: Option<super::datum::Datum>,
    instrument_id: Option<String>,
    instrument: Option<Instrument>,
    spec: Option<ChartSpec>,
    market: Option<Market>,
    visible: Option<VisibleStats>,
    pub(super) inspect_decline: bool,
    last_direction: i8,
    pub(super) bookmark: Option<Bookmark>,
    /// Initially centre once, never chase changes to the newest candle.
    focus_pending: bool,
    /// Inclusive bar start times located from a study or a bookmark.
    pub(super) located: Option<(f64, f64)>,
    #[cfg(feature = "test-support")]
    pub(crate) sample_time: Option<f64>,
    overview_days: Option<u32>,
    overview_mode: Mode,
    equal_dates: bool,
    viewport: Viewport,
    analysis: Analysis,
    analysis_revision: Option<(u32, u64, u64)>,
    prefs: ChartPrefs,
    journal: Option<gpui_kit::Entity<journal::Journal>>,
    binding: Option<journal::Binding>,
    /// The canvas writes the geometry it painted; the overlay reads the same slot.
    pub frame: Rc<Cell<Option<Frame>>>,
    generation: u64,
    market_epoch: u64,
    refreshing: BTreeSet<u32>,
    activity: activity::Activity,
    completion: Option<completion::Completion>,
    access: Option<crate::model::SourceAccess>,
    tasks: Vec<Task<()>>,
    observers: Vec<Task<()>>,
}

impl ChartModel {
    pub fn new(
        app: App,
        instrument: Instrument,
        bookmark: Option<Bookmark>,
        w: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let book = journal::Journal::shared(cx);
        let mut model = Self::empty(app, book.read(cx).view());
        model.journal = Some(book);
        model.target = Some(instrument);
        model.bookmark = bookmark;
        model.focus_pending = bookmark.is_some();
        model.observers.push(ui::observe(&model.app, Topic::Settings, cx, |model, cx| {
            model.sync_instrument(cx)
        }));
        model.observe_position(cx);
        model.observe_activity(w, cx);
        model.sync_instrument(cx);
        model
    }

    pub(crate) fn observe_position(&mut self, cx: &mut Context<Self>) {
        self.observers.push(ui::on_change(&self.app, Topic::Portfolio, cx, |model, cx| {
            let holding = api::ChartPosition::read(&model.app, model.instrument());
            if holding != model.holding {
                model.holding = holding;
                cx.notify();
            }
        }));
    }

    /// Portfolio events invalidate the cached valuation. A stream of
    /// trades, level updates or mouse movements does not.
    pub fn position(&self) -> Option<(&crate::portfolio::Asset, crate::currency::Currency)> {
        self.holding.asset.as_ref().map(|(a, c)| (a, *c))
    }

    pub fn cost_basis(&self) -> Option<f64> {
        self.holding.unit_cost
    }

    /// Shows `instrument` instead, keeping the window's own choices.
    pub fn show(
        &mut self,
        instrument: Instrument,
        bookmark: Option<Bookmark>,
        cx: &mut Context<Self>,
    ) {
        self.target = Some(instrument);
        self.bookmark = bookmark;
        self.focus_pending = bookmark.is_some();
        self.located = None;
        self.sync_instrument(cx);
        if bookmark.is_some() {
            self.revisit(cx);
        }
        cx.notify();
    }

    pub(super) fn dismiss_bookmark(&mut self, cx: &mut Context<Self>) {
        self.bookmark = None;
        self.focus_pending = false;
        self.located = None;
        cx.notify();
    }

    pub(super) fn revisit(&mut self, cx: &mut Context<Self>) {
        let Some(mark) = self.bookmark else {
            return;
        };
        self.focus_pending = true;
        if let (Some(spec), Some(market)) = (&self.spec, &self.market)
            && let Some(secs) = mark.preferred(spec)
            && secs != market.interval()
        {
            self.switch_interval(secs, false, cx);
        }
        self.frame_bookmark();
        self.viewport_changed(cx);
    }

    fn frame_bookmark(&mut self) {
        if !self.focus_pending {
            return;
        }
        let Some(mark) = self.bookmark else { return };
        let Placement::Bars { times: [a, b], .. } = mark.placement(self) else { return };
        let secs = self.market.as_ref().unwrap().interval();
        let dates = super::dates::Dates::new(
            self.analysis.candles(),
            f64::from(secs),
            f64::from(self.equal_dates()),
        );
        self.viewport.locate(a, b, dates);
        self.located = Some((a, b));
        self.overview_days = None;
        self.focus_pending = false;
    }

    fn empty(app: App, prefs: ChartPrefs) -> Self {
        let mut analysis = Analysis::new();
        for choice in &prefs.indicators {
            analysis.set_indicator(&choice.id, Some(choice.on), Some(choice.period));
        }
        let _ = analysis.take_changes();
        Self {
            app,
            target: None,
            holding: api::ChartPosition::default(),
            volume: Default::default(),
            logarithmic: false,
            datum: None,
            instrument_id: None,
            instrument: None,
            spec: None,
            market: None,
            visible: None,
            inspect_decline: false,
            last_direction: 0,
            bookmark: None,
            focus_pending: false,
            located: None,
            #[cfg(feature = "test-support")]
            sample_time: None,
            overview_days: Some(90),
            overview_mode: Mode::Line,
            equal_dates: true,
            viewport: Viewport::new(now(), 60.0, prefs.bars),
            analysis,
            analysis_revision: None,
            prefs,
            frame: Rc::new(Cell::new(None)),
            generation: 0,
            market_epoch: 0,
            refreshing: BTreeSet::new(),
            activity: Default::default(),
            completion: None,
            access: None,
            tasks: Vec::new(),
            observers: Vec::new(),
            journal: None,
            binding: None,
        }
    }

    /// Construct a chart with prepared data and no observers, stream, or network requests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_market(
        app: App,
        instrument: Option<Instrument>,
        spec: ChartSpec,
        market: Market,
    ) -> Self {
        let mut model = Self::empty(app, ChartPrefs::default());
        let secs = market.interval();
        model.target = instrument.clone();
        model.instrument_id = instrument.as_ref().map(Instrument::id);
        model.holding = api::ChartPosition::read(&model.app, instrument.as_ref());
        model.instrument = instrument;
        model.spec = Some(spec);
        model.market = Some(market);
        model.viewport.select_interval(f64::from(secs));
        if model.presentation() != Presentation::Trading {
            model.analysis = Analysis::new();
        }
        model.update_history_bounds();
        model.sync_analysis_candles();
        model
    }

    pub fn app(&self) -> &App {
        &self.app
    }
    /// Changes whenever the chart follows another instrument's feed.
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }
    /// The page to ask for next, when a test drives the history itself.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn begin_older(&mut self) -> Option<OlderPage> {
        self.begin_older_at(std::time::Instant::now())
    }
    pub(in crate::ui) fn access(&self) -> Option<crate::model::SourceAccess> {
        self.access
    }

    pub(super) fn disconnected(&self) -> bool {
        self.access.is_some_and(|access| !access.enabled)
    }

    /// The independent resident ticker may already have a valid quote
    /// before this chart receives its first snapshot, or while its own
    /// connection is down. It is a header reading only. Never put it
    /// into a candle, an order book, or the alert comparator.
    pub(super) fn resident_quote(&self) -> Option<crate::model::Quote> {
        if self.market.as_ref()?.stats().is_some() || self.app.shared().control.borrow().paused != 0
        {
            return None;
        }
        let id = self.instrument_id.as_deref()?;
        self.app.shared().model().current_quote(self.instrument()?, id)
    }

    pub fn instrument(&self) -> Option<&Instrument> {
        self.instrument.as_ref()
    }
    pub fn spec(&self) -> Option<&ChartSpec> {
        self.spec.as_ref()
    }
    pub fn market(&self) -> Option<&Market> {
        self.market.as_ref()
    }
    /// Observations whose plotted centres are in the current frame.
    /// The newest published NAV is final even though it occupies the
    /// mutable slot of a provider series.
    pub fn visible_observations(&self, finished_only: bool) -> &[Candle] {
        let candles = self.analysis.candles();
        let Some(frame) = self.frame.get() else {
            return &[];
        };
        let center = |c: &Candle| c.time + frame.candle_width * 0.5;
        let from = candles.partition_point(|c| center(c) < frame.left);
        let mut end = candles.partition_point(|c| center(c) <= frame.right);
        if finished_only
            && self.presentation() != Presentation::NetAssetValue
            && let Some(m) = &self.market
        {
            end = end.min(m.current().candles().len());
        }
        &candles[from.min(end)..end]
    }

    pub fn visible_stats(&self) -> Option<VisibleStats> {
        self.visible
    }
    pub fn last_direction(&self) -> i8 {
        self.last_direction
    }
    /// What the stretch on screen did. The canvas reports it every frame while
    /// the window follows the live edge, so only a difference the line under
    /// the price can show is worth a repaint.
    pub fn set_visible_stats(&mut self, visible: Option<VisibleStats>, cx: &mut Context<Self>) {
        let same = match (self.visible, visible) {
            (Some(before), Some(after)) => {
                before.live == after.live
                    && (before.change_pct - after.change_pct).abs() < 0.005
                    && (before.amplitude_pct - after.amplitude_pct).abs() < 0.005
                    && (before.span - after.span).abs() < 0.001 * after.span
                    && (before.from - after.from).abs() < 0.005 * after.span
                    && (before.to - after.to).abs() < 0.005 * after.span
            }
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.visible = visible;
            cx.notify();
        }
    }
    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn test_bookmark(
        &mut self,
        mark: Bookmark,
        cx: &mut Context<Self>,
    ) -> Option<(f64, f64)> {
        let prefs = (self.prefs.interval, self.prefs.bars);
        self.bookmark = Some(mark);
        self.located = None;
        self.revisit(cx);
        assert_eq!(prefs, (self.prefs.interval, self.prefs.bars));
        self.located
    }

    #[cfg(feature = "test-support")]
    pub fn market_mut(&mut self) -> Option<&mut Market> {
        self.market.as_mut()
    }
    /// Borrow the market, viewport, and analysis together during an entity update.
    pub fn parts_mut(&mut self) -> (Option<&mut Market>, &mut Viewport, &mut Analysis) {
        (self.market.as_mut(), &mut self.viewport, &mut self.analysis)
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }
    /// A manual gesture supersedes delayed positioning from another view.
    pub fn viewport_mut(&mut self) -> &mut Viewport {
        self.focus_pending = false;
        &mut self.viewport
    }
    /// Bind a gesture to the same projection the user is looking at.
    pub(super) fn timeline(&mut self) -> (&mut Viewport, super::dates::Dates<'_>) {
        self.focus_pending = false;
        let dates = self.frame.get().map_or_else(Default::default, |frame| {
            super::dates::Dates::new(self.analysis.candles(), frame.candle_width, frame.spacing)
        });
        (&mut self.viewport, dates)
    }
    pub fn analysis(&self) -> &Analysis {
        &self.analysis
    }
    pub fn analysis_mut(&mut self) -> &mut Analysis {
        &mut self.analysis
    }
    pub fn side_tab(&self) -> SideTab {
        self.prefs.tab
    }
    pub fn book_step(&self) -> usize {
        self.prefs.book_step
    }
    pub fn presentation(&self) -> Presentation {
        self.spec.as_ref().map_or(Presentation::Trading, |spec| spec.presentation)
    }
    pub fn equal_dates(&self) -> bool {
        self.presentation() != Presentation::Trading && self.equal_dates
    }
    pub fn switch_dates(&mut self, cx: &mut Context<Self>) {
        if self.presentation() != Presentation::Trading {
            self.equal_dates = !self.equal_dates;
            cx.notify();
        }
    }
    fn fit_overview(&mut self) {
        if self.presentation() != Presentation::Trading
            && let Some(days) = self.overview_days
        {
            self.viewport.show_span(super::dates::span(self.analysis.candles(), days));
        }
    }

    pub fn overview_days(&self) -> Option<u32> {
        self.overview_days
    }
    pub fn select_overview_range(&mut self, days: u32, cx: &mut Context<Self>) {
        if ![30, 90, 180, 365].contains(&days) || self.presentation() == Presentation::Trading {
            return;
        }
        self.located = None;
        self.focus_pending = false;
        self.overview_days = Some(days);
        self.fit_overview();
        self.viewport_changed(cx);
        cx.notify();
    }
    pub fn update_clock(&mut self, clock: f64) {
        self.viewport.set_time(clock, self.chart_now(clock));
    }

    /// A published series ends at its last observation, including after weekends.
    pub fn chart_now(&self, clock: f64) -> f64 {
        #[cfg(feature = "test-support")]
        let clock = self.sample_time.unwrap_or(clock);
        if self.presentation() == Presentation::Trading {
            if let Some(market) = &self.market
                && let Some(recent) = market.current().live()
            {
                // When a session ends, stop the plot with the newest bar
                // instead of panning through hours of empty wall time.
                let width = f64::from(market.interval());
                if clock > recent.time + width * 2.
                    && self.spec.as_ref().is_some_and(|s| !s.source.is_exchange() && !s.onchain)
                {
                    return recent.time + width;
                }
            }
            return clock;
        }
        self.market
            .as_ref()
            .and_then(|market| {
                market
                    .current()
                    .live()
                    .or_else(|| market.current().candles().last().copied())
                    .map(|candle| candle.time + 86_400.)
            })
            .unwrap_or(clock)
    }

    pub fn mode(&self) -> Mode {
        if self.presentation() == Presentation::NetAssetValue {
            return Mode::Line;
        }
        if self.presentation() == Presentation::Commodity {
            return self.overview_mode;
        }
        let Some(market) = &self.market else {
            return Mode::Candle;
        };
        self.prefs.modes.get(&market.interval()).copied().unwrap_or(
            match market.current().interval().mode {
                ChartMode::Line => Mode::Line,
                ChartMode::Candle => Mode::Candle,
            },
        )
    }

    pub fn select_interval(&mut self, secs: u32, cx: &mut Context<Self>) {
        self.focus_pending = false;
        self.switch_interval(secs, true, cx);
    }
    fn switch_interval(&mut self, secs: u32, remember: bool, cx: &mut Context<Self>) {
        let Some(interval) =
            self.spec.as_ref().and_then(|s| s.intervals.iter().copied().find(|i| i.secs == secs))
        else {
            return;
        };
        let Some(market) = &mut self.market else {
            return;
        };
        if market.interval() == secs {
            return;
        }
        let load = market.select_interval(interval);
        self.located = None;
        self.viewport.select_interval(f64::from(secs));
        self.analysis.cancel_drag();
        self.frame.set(None);
        self.analysis.pointer_leave();
        self.visible = None;
        self.inspect_decline = false;
        self.update_history_bounds();
        self.sync_analysis_candles();
        if load && self.activity.active.is_some() {
            self.load_history(cx);
        }
        self.viewport_changed(cx);
        self.complete_volume(cx);
        if remember {
            self.prefer(cx, |p| p.interval = secs);
        }
    }

    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.presentation() == Presentation::NetAssetValue {
            return;
        }
        if self.presentation() == Presentation::Commodity {
            self.overview_mode = mode;
            cx.notify();
            return;
        }
        if let Some(market) = &self.market {
            let interval = market.interval();
            self.prefer(cx, |p| {
                p.modes.insert(interval, mode);
            });
            cx.notify();
        }
    }
    pub fn set_side_tab(&mut self, tab: SideTab, cx: &mut Context<Self>) {
        self.prefer(cx, |p| p.tab = tab);
        cx.notify();
    }
    pub fn set_book_step(&mut self, step: usize, cx: &mut Context<Self>) {
        self.prefer(cx, |p| p.book_step = step);
        cx.notify();
    }
    pub fn open_link(&self) {
        if let Some(instrument) = &self.instrument {
            api::open_link(instrument);
        }
    }

    pub(super) fn locate(&mut self, first: f64, last: f64, cx: &mut Context<Self>) {
        self.center_ruler(first, last, cx);
        self.located = Some((first, last));
    }

    pub(super) fn center_ruler(&mut self, first: f64, last: f64, cx: &mut Context<Self>) {
        self.focus_pending = false;
        let (vp, dates) = self.timeline();
        vp.locate(first, last, dates);
        self.overview_days = None;
        self.viewport_changed(cx);
    }

    /// Call after changing the viewport. Starts paging and saves zoom when requested.
    pub fn viewport_changed(&mut self, cx: &mut Context<Self>) {
        for event in self.viewport.take_events() {
            match event {
                ViewportEvent::Older => self.load_older(cx),
                ViewportEvent::Zoom(bars) if self.presentation() == Presentation::Trading => {
                    self.prefer(cx, |p| p.bars = bars);
                }
                ViewportEvent::Live(false) | ViewportEvent::Zoom(_) => self.overview_days = None,
                ViewportEvent::Live(true) => {}
            }
        }
        cx.notify();
    }
    /// Call after changing analysis state to persist drawings and indicator choices.
    pub fn analysis_changed(&mut self, cx: &mut Context<Self>) {
        let (drawing, indicators) = self.analysis.take_changes();
        if drawing {
            self.publish_drawings(cx);
        }
        if indicators {
            let indicators = self
                .analysis
                .indicators
                .iter()
                .map(|i| IndicatorChoice { id: i.id.clone(), period: i.period, on: i.on })
                .collect::<Vec<_>>();
            self.prefer(cx, |prefs| prefs.indicators.clone_from(&indicators));
        }
        if self.analysis.take_changed() {
            cx.notify();
        }
    }

    fn sync_instrument(&mut self, cx: &mut Context<Self>) {
        let instrument =
            self.target.as_ref().map(|target| api::current_instrument(&self.app, target));
        let id = instrument.as_ref().map(Instrument::id);
        let spec = instrument.as_ref().map(api::chart_spec);
        // A settings change can add a provider key, which changes what the
        // provider offers this instrument: intervals, a book. Only the same
        // offer keeps the loaded chart.
        self.holding = api::ChartPosition::read(&self.app, instrument.as_ref());
        let access = instrument
            .as_ref()
            .map(|item| self.app.shared().control.borrow().access(item.provider));
        if id == self.instrument_id && spec == self.spec && access == self.access {
            self.instrument = instrument;
            return;
        }
        self.access = access;
        self.activity.active = None;
        self.tasks.clear();
        self.generation = self.generation.wrapping_add(1);
        self.market_epoch = self.market_epoch.wrapping_add(1);
        self.refreshing.clear();
        self.instrument_id = id.clone();
        self.instrument = instrument;
        self.spec = spec;
        self.market = None;
        self.completion = None;
        self.volume.update(&[], self.generation, 0, None);
        self.datum = None;
        self.logarithmic = false;
        self.analysis_revision = None;
        self.viewport = Viewport::new(now(), 60.0, self.prefs.bars);
        self.visible = None;
        self.last_direction = 0;
        self.located = None;
        self.overview_days = Some(90);
        self.overview_mode = Mode::Line;
        self.frame.set(None);
        self.analysis = Analysis::new();
        if self.presentation() == Presentation::Trading {
            for choice in &self.prefs.indicators {
                self.analysis.set_indicator(&choice.id, Some(choice.on), Some(choice.period));
            }
            self.bind_drawings(cx);
        } else {
            self.binding = None;
        }
        let _ = self.analysis.take_changes();
        let interval = self.spec.as_ref().and_then(|spec| {
            let wanted = self
                .bookmark
                .filter(|_| self.focus_pending)
                .and_then(|m| m.preferred(spec))
                .unwrap_or(self.prefs.interval);
            pick_interval(&spec.intervals, wanted)
        });
        if let Some((interval, spec)) = interval.zip(self.spec.as_ref()) {
            self.market = Some(Market::new(interval).for_source(spec.source));
            self.viewport = Viewport::new(now(), f64::from(interval.secs), self.prefs.bars);
            if self.presentation() != Presentation::Trading {
                self.fit_overview();
            }
            self.reconcile(cx);
        }
        cx.notify();
    }

    fn keep(&mut self, task: Task<()>) {
        self.tasks.retain(|task| !task.is_ready());
        self.tasks.push(task);
    }
    fn connect(&mut self, cx: &mut Context<Self>) {
        let Some(instrument) = self.instrument.clone() else {
            return;
        };
        let mut stream = api::chart_stream(&self.app, instrument);
        self.completion = Some(completion::Completion::new(stream.completed()));
        let generation = self.generation;
        let task = cx.spawn(async move |weak, cx| {
            let mut batch = Vec::new();
            while stream.batch(&mut batch).await {
                if weak
                    .update(cx, |model, cx| {
                        if model.accepts(generation) {
                            model.apply_batch(batch.drain(..), cx);
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let _ = weak.update(cx, |model, cx| {
                if model.accepts(generation) {
                    model.apply_event(LiveEvent::State { state: FeedState::Offline }, cx);
                    model.retry_connect(cx);
                }
            });
        });
        self.keep(task);
    }
    fn retry_connect(&mut self, cx: &mut Context<Self>) {
        let generation = self.generation;
        let timer = cx.background_executor().timer(Duration::from_secs(5));
        let task = cx.spawn(async move |weak, cx| {
            timer.await;
            let _ = weak.update(cx, |model, cx| {
                if model.accepts(generation) {
                    model.connect(cx);
                }
            });
        });
        self.keep(task);
    }
    pub(crate) fn apply_event(&mut self, event: LiveEvent, cx: &mut Context<Self>) {
        self.apply_batch([event.into()], cx);
    }

    /// Preserve all transitions and every print, while reading the final
    /// candle and invalidating the view only once per available batch.
    fn apply_batch(
        &mut self,
        events: impl IntoIterator<Item = crate::market::channel::Delivery>,
        cx: &mut Context<Self>,
    ) {
        let Some(before) = self.market.as_ref().map(Market::revision) else { return };
        for event in events {
            let market = self.market.as_mut().unwrap();
            let previous = market.stats();
            let action = market.apply(event);
            if let Some((previous, current)) = previous.zip(market.stats())
                && current.last != previous.last
            {
                self.last_direction = if current.last > previous.last { 1 } else { -1 };
            }
            match action {
                Action::None => {}
                Action::LoadHistory if market.current().fault().is_none() => self.load_history(cx),
                Action::LoadHistory => {}
                Action::Reload => {
                    self.market_epoch = self.market_epoch.wrapping_add(1);
                    self.refreshing.clear();
                    let token = market.reset();
                    self.request_history(token, None, PAGE, false, cx);
                    self.load_trades(cx);
                }
            }
        }
        let changed = self.market.as_ref().unwrap().revision() != before;
        let refresh: Vec<_> = self.market.as_ref().unwrap().refresh_needed().collect();
        for interval in refresh {
            self.refresh(interval, cx);
        }
        if changed {
            self.sync_analysis_candles();
            self.complete_volume(cx);
            cx.notify();
        }
    }
    fn load_history(&mut self, cx: &mut Context<Self>) {
        let Some(market) = &mut self.market else {
            return;
        };
        if let Some(fault) = market.current().fault()
            && !fault.remaining(cx.background_executor().now()).is_zero()
        {
            let interval = market.interval();
            self.retry_history(interval, fault, cx);
            return;
        }
        let token = market.begin_history();
        self.request_history(token, None, PAGE, false, cx);
        cx.notify();
    }
    fn begin_older_at(&mut self, now: std::time::Instant) -> Option<OlderPage> {
        let series = self.market.as_ref()?.current();
        if series
            .older_fault()
            .or(series.fault().filter(|f| f.limited()))
            .is_some_and(|f| !f.remaining(now).is_zero())
        {
            return None;
        }
        self.market.as_mut().and_then(Market::begin_older)
    }
    fn load_older(&mut self, cx: &mut Context<Self>) {
        if self.activity.active.is_none() {
            return;
        }
        let Some(page) = self.begin_older_at(cx.background_executor().now()) else {
            return;
        };
        self.request_history(page.load, Some(page.before), page.limit, true, cx);
    }
    pub(crate) fn accept_history(
        &mut self,
        generation: u64,
        token: LoadToken,
        candles: Vec<Candle>,
        older: bool,
    ) -> bool {
        if self.generation != generation {
            return false;
        }
        let Some(market) = &mut self.market else {
            return false;
        };
        let revision = market.revision();
        if older {
            market.finish_older(token, candles);
        } else {
            market.finish_history(token, candles);
        }
        let changed = market.revision() != revision;
        if changed {
            self.update_history_bounds();
            self.sync_analysis_candles();
            self.frame_bookmark();
        }
        changed
    }
    fn request_history(
        &mut self,
        token: LoadToken,
        end: Option<f64>,
        limit: usize,
        older: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(instrument) = self.instrument.clone() else {
            return;
        };
        let generation = self.generation;
        // A reconnect can replace the request before the ordinary retry
        // fires. Respect the server's wait even in the new generation.
        let delay = self
            .market
            .as_ref()
            .and_then(|m| m.series(token.interval))
            .and_then(|s| s.fault())
            .filter(|f| f.limited())
            .map_or(Duration::ZERO, |f| f.remaining(cx.background_executor().now()));
        let request = ui::run(&self.app, async move {
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            api::chart_history(instrument, token.interval, end, limit).await
        });
        let task = cx.spawn(async move |weak, cx| {
            let result = request.await;
            let _ = weak.update(cx, |model, cx| {
                if !model.accepts(generation) {
                    return;
                }
                match result {
                    Ok(Ok(candles)) => {
                        if model.accept_history(generation, token, candles, older) {
                            model.complete_volume(cx);
                            model.viewport_changed(cx);
                        }
                    }
                    failed => {
                        let Some(market) = &mut model.market else {
                            return;
                        };
                        let reason = Reason::from_failure(
                            failed.as_ref().ok().and_then(|r| r.as_ref().err()),
                        );
                        let now = cx.background_executor().now();
                        if older {
                            market.fail_older(token, reason, now);
                        } else if let Some(fault) = market.fail_history(token, reason, now) {
                            model.retry_history(token.interval, fault, cx);
                        }
                        cx.notify();
                    }
                }
            });
        });
        self.keep(task);
    }
    fn retry_history(&mut self, interval: u32, fault: Fault, cx: &mut Context<Self>) {
        let generation = self.generation;
        let delay = fault.remaining(cx.background_executor().now());
        let timer = cx.background_executor().timer(delay.min(Duration::from_secs(86_400)));
        let task = cx.spawn(async move |weak, cx| {
            timer.await;
            let _ = weak.update(cx, |model, cx| {
                if model.accepts(generation)
                    && model.market.as_ref().is_some_and(|m| {
                        m.interval() == interval
                            && !m.current().ready()
                            && !m.current().loading()
                            && m.current().fault().is_some_and(|f| f.at == fault.at)
                    })
                {
                    model.load_history(cx);
                }
            });
        });
        self.keep(task);
    }
    pub(super) fn retry(&mut self, cx: &mut Context<Self>) {
        if self.activity.active.is_none() {
            return;
        }
        let Some(market) = &mut self.market else {
            return;
        };
        let series = market.current();
        if series.loading() || self.refreshing.contains(&market.interval()) {
            return;
        }
        let current = series.fault();
        let older = series.older_fault();
        if current
            .or(older)
            .is_none_or(|f| f.limited() && !f.remaining(cx.background_executor().now()).is_zero())
        {
            return;
        }
        if current.is_some() {
            let token = market.begin_history();
            self.request_history(token, None, PAGE, false, cx);
        } else if let Some(page) = market.begin_older() {
            self.request_history(page.load, Some(page.before), page.limit, true, cx);
        }
        cx.notify();
    }
    fn load_trades(&mut self, cx: &mut Context<Self>) {
        if !self.spec.as_ref().is_some_and(|spec| spec.trades) {
            return;
        }
        let Some(instrument) = self.instrument.clone() else {
            return;
        };
        let generation = self.generation;
        let request = ui::run(&self.app, async move { api::chart_trades(instrument, 40).await });
        let task = cx.spawn(async move |weak, cx| {
            if let Ok(Ok(trades)) = request.await {
                let _ = weak.update(cx, |model, cx| {
                    if model.accepts(generation)
                        && let Some(market) = &mut model.market
                    {
                        market.push_trades(&trades);
                        cx.notify();
                    }
                });
            }
        });
        self.keep(task);
    }
    fn refresh(&mut self, interval: u32, cx: &mut Context<Self>) {
        let Some(instrument) = self.instrument.clone() else {
            return;
        };
        if !self.market.as_ref().and_then(|m| m.series(interval)).is_some_and(|s| {
            s.ready()
                && s.fault().is_none_or(|f| f.remaining(cx.background_executor().now()).is_zero())
        }) || !self.refreshing.insert(interval)
        {
            return;
        }
        let generation = self.generation;
        let epoch = self.market_epoch;
        let request =
            ui::run(
                &self.app,
                async move { api::chart_history(instrument, interval, None, 3).await },
            );
        let task = cx.spawn(async move |weak, cx| {
            let result = request.await;
            let _ = weak.update(cx, |model, cx| {
                if !model.accepts(generation) || model.market_epoch != epoch {
                    return;
                }
                model.refreshing.remove(&interval);
                let Some(market) = &mut model.market else {
                    return;
                };
                match result {
                    Ok(Ok(candles)) => {
                        market.merge_latest(interval, &candles);
                        model.sync_analysis_candles();
                        model.viewport_changed(cx);
                    }
                    failed => {
                        let reason = Reason::from_failure(
                            failed.as_ref().ok().and_then(|r| r.as_ref().err()),
                        );
                        market.fail_refresh(interval, reason, cx.background_executor().now());
                        cx.notify();
                    }
                }
            });
        });
        self.keep(task);
    }
    fn start_refresh_timer(&mut self, cx: &mut Context<Self>) {
        let generation = self.generation;
        let refresh_secs = self.spec.as_ref().map_or(30, |spec| spec.refresh_secs).max(1);
        let task = cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(u64::from(refresh_secs))).await;
                if weak
                    .update(cx, |model, cx| {
                        if model.accepts(generation) {
                            model.complete_volume(cx);
                            let intervals: Vec<_> = model
                                .market
                                .as_ref()
                                .map(|m| {
                                    m.intervals().filter(|i| !i.aligned).map(|i| i.secs).collect()
                                })
                                .unwrap_or_default();
                            for interval in intervals {
                                model.refresh(interval, cx);
                            }
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        self.keep(task);
    }
    fn update_history_bounds(&mut self) {
        if let Some(market) = &self.market {
            let s = market.current();
            self.viewport.set_history(
                s.candles().first().map(|c| c.time).or_else(|| s.live().map(|c| c.time)),
                s.exhausted(),
            );
        }
    }
    fn sync_analysis_candles(&mut self) {
        let Some(market) = &self.market else { return };
        let series = market.current();
        let revision = (market.interval(), series.history_revision(), series.revision());
        if self.analysis_revision == Some(revision) {
            return;
        }
        if self
            .analysis_revision
            .is_some_and(|(secs, history, _)| (secs, history) == (revision.0, revision.1))
            && let Some(live) = series.live()
            && self.analysis.replace_last(live)
        {
            self.analysis_revision = Some(revision);
            return;
        }
        self.volume.update(
            series.candles(),
            self.generation,
            market.interval(),
            self.spec.as_ref(),
        );
        let mut candles = Vec::with_capacity(series.candles().len() + 1);
        candles.extend_from_slice(series.candles());
        if let Some(live) = series.live() {
            candles.push(live);
        }
        self.analysis.set_candles(candles);
        self.analysis_revision = Some(revision);
        self.fit_overview();
    }
}

fn pick_interval(intervals: &[IntervalSpec], desired: u32) -> Option<IntervalSpec> {
    intervals
        .iter()
        .copied()
        .find(|i| i.secs == desired)
        .or_else(|| intervals.iter().copied().find(|i| i.secs == 60))
        .or_else(|| intervals.first().copied())
}
fn now() -> f64 {
    crate::calendar::now().as_secs_f64()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interval(secs: u32) -> IntervalSpec {
        IntervalSpec { secs, mode: ChartMode::Candle, aligned: true, regular_only: false }
    }

    #[test]
    fn removing_instrument_resets_window_state_without_network() {
        use crate::model::{Settings, Shared};
        use gpui_kit::{AppContext, TestAppContext};
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let mut cx = TestAppContext::single();
        let (shared, _) = Shared::new(
            Settings::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        let app = cx.update(|cx| App::new(cx, runtime.handle().clone(), shared));
        let instrument = app.shared().model().settings.watchlist[0].clone();
        let spec = api::chart_spec(&instrument);
        let market = Market::new(spec.intervals[0]);
        let model = cx.new(|_| ChartModel::with_market(app, Some(instrument), spec, market));
        model.update(&mut cx, |model, cx| {
            model.viewport.view.end = Some(1.0);
            model.analysis.tool =
                super::super::analysis::Tool::Drawing(super::super::model::DrawingKind::Level);
            model.last_direction = 1;
            let old_token = model.market.as_mut().unwrap().begin_history();
            let old_interval = model.market.as_ref().unwrap().current().interval();
            let generation = model.generation();
            model.target = None;
            model.sync_instrument(cx);
            assert!(model.instrument().is_none());
            assert!(model.market().is_none());
            assert!(model.viewport().live());
            assert_eq!(model.analysis().tool, super::super::analysis::Tool::Cursor);
            assert_eq!(model.last_direction(), 0);
            assert_ne!(model.generation, generation);

            let mut next_market = Market::new(old_interval);
            let new_token = next_market.begin_history();
            assert_eq!(old_token, new_token);
            model.market = Some(next_market);
            let candle = |time| Candle {
                time,
                open: 1.0,
                high: 1.0,
                low: 1.0,
                close: 1.0,
                turnover: Default::default(),
                origin: Default::default(),
            };
            assert!(!model.accept_history(generation, old_token, vec![candle(60.0)], false));
            assert!(!model.market.as_ref().unwrap().current().ready());
            assert!(model.accept_history(
                model.generation(),
                new_token,
                vec![candle(60.0), candle(120.0)],
                false
            ));
            let page = model.begin_older().unwrap();
            assert_eq!(page.before, 60.0);
            assert_eq!(page.limit, PAGE);
            assert!(model.begin_older().is_none());
        });
    }

    #[test]
    fn remembered_interval_falls_back_to_one_minute_then_first() {
        let intervals = [interval(5), interval(60), interval(300)];
        assert_eq!(pick_interval(&intervals, 300).unwrap().secs, 300);
        assert_eq!(pick_interval(&intervals, 900).unwrap().secs, 60);
        assert_eq!(pick_interval(&intervals[..1], 900).unwrap().secs, 5);
        assert!(pick_interval(&[], 60).is_none());
    }
}
