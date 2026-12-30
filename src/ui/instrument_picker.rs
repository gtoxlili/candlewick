//! Instrument picker for registered holdings.
//! Owns debouncing, cancellation, stale-result rejection and keyboard selection.

use crate::{
    api,
    app::{App, Topic},
    market::Search,
    model::Instrument,
    ui::{self, theme::Palette},
};
use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled, Subscription, Task, Window,
    component::{
        input::{Input, InputEvent, InputState},
        list::ListItem,
        popover::Popover,
    },
    div, px,
};
use std::time::Duration;

pub struct Selected;

#[derive(Default)]
struct SearchGeneration(u64);
#[derive(Clone, Copy)]
struct SearchRequest {
    generation: u64,
}
impl SearchGeneration {
    fn invalidate(&mut self) {
        self.0 = self.0.wrapping_add(1);
    }
    fn start(&mut self) -> SearchRequest {
        self.invalidate();
        SearchRequest { generation: self.0 }
    }
    fn accepts(&self, request: SearchRequest) -> bool {
        self.0 == request.generation
    }
}

pub struct InstrumentPicker {
    app: App,
    prefix: &'static str,
    input: Entity<InputState>,
    query: String,
    selected: Option<Instrument>,
    results: Option<Search>,
    excludes_index: bool,
    loading: bool,
    active: Option<usize>,
    scroll: ScrollHandle,
    generation: SearchGeneration,
    search_task: Option<Task<()>>,
    shown_exchange: crate::market::ProviderId,
    _subscriptions: Vec<Subscription>,
    _observers: Vec<Task<()>>,
}
impl EventEmitter<Selected> for InstrumentPicker {}

impl gpui_kit::Focusable for InstrumentPicker {
    fn focus_handle(&self, cx: &gpui_kit::App) -> gpui_kit::FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl InstrumentPicker {
    pub fn new(
        app: App,
        prefix: &'static str,
        placeholder: fn() -> &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder()));
        let subscription = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let query = input.read(cx).value().to_string();
                if this.selected.as_ref().is_some_and(|item| item.pair_label() == query) {
                    return;
                }
                if this.selected.take().is_some() {
                    cx.emit(Selected);
                }
                this.query = query;
                this.search(Duration::from_millis(200), cx);
            }
        });
        let observers = vec![
            ui::observe_in(&app, Topic::Locale, window, cx, move |this: &mut Self, w, cx| {
                this.input.update(cx, |input, cx| input.set_placeholder(placeholder(), w, cx));
            }),
            ui::observe(&app, Topic::Settings, cx, |this, cx| {
                let exchange = api::get_settings(&this.app).exchange;
                if exchange != this.shown_exchange {
                    this.shown_exchange = exchange;
                    if this.selected.is_none() {
                        this.search(Duration::ZERO, cx);
                    }
                }
            }),
        ];
        Self {
            shown_exchange: api::get_settings(&app).exchange,
            app,
            prefix,
            input,
            query: String::new(),
            selected: None,
            results: None,
            excludes_index: false,
            loading: false,
            active: None,
            scroll: ScrollHandle::new(),
            generation: SearchGeneration::default(),
            search_task: None,
            _subscriptions: vec![subscription],
            _observers: observers,
        }
    }

    pub fn selection(&self) -> Option<&Instrument> {
        self.selected.as_ref()
    }

    pub fn set_selection(
        &mut self,
        selected: Option<Instrument>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.generation.invalidate();
        self.excludes_index = false;
        self.search_task = None;
        self.results = None;
        self.loading = false;
        self.active = None;
        self.query = selected.as_ref().map(Instrument::pair_label).unwrap_or_default();
        let lost = self.selected.is_some() && selected.is_none();
        self.selected = selected;
        if lost {
            cx.emit(Selected);
        }
        self.input.update(cx, |input, cx| input.set_value(self.query.clone(), window, cx));
        cx.notify();
    }

    fn search(&mut self, delay: Duration, cx: &mut Context<Self>) {
        let request = self.generation.start();
        self.excludes_index = false;
        self.search_task = None;
        self.results = None;
        self.active = None;
        self.loading = !self.query.trim().is_empty();
        if !self.loading {
            cx.notify();
            return;
        }
        let app = self.app.clone();
        let exchange = self.shown_exchange;
        let query = self.query.trim().to_owned();
        self.scroll.set_offset(Default::default());
        let mut candidates = ui::discovery::local(&app.shared().model(), &query, true);
        self.filter(&mut candidates);
        self.results = Some(Search { candidates, ..Default::default() });
        let timer = cx.background_executor().timer(delay);
        self.search_task = Some(cx.spawn(async move |view, cx| {
            timer.await;
            let mut sources = ui::discovery::Sources::query(&app, exchange, query);
            while let Some((mut result, done)) = sources.next().await {
                if view
                    .update(cx, |this, cx| {
                        if !this.generation.accepts(request) {
                            return false;
                        }
                        this.loading = !done;
                        this.filter(&mut result.candidates);
                        let results = this.results.get_or_insert_with(Search::default);
                        let mut seen = results
                            .candidates
                            .iter()
                            .map(|c| c.instrument.id())
                            .collect::<std::collections::HashSet<_>>();
                        results.candidates.extend(
                            result
                                .candidates
                                .into_iter()
                                .filter(|c| seen.insert(c.instrument.id())),
                        );
                        results.notes.append(&mut result.notes);
                        cx.notify();
                        true
                    })
                    .ok()
                    != Some(true)
                {
                    break;
                }
            }
        }));
        cx.notify();
    }

    pub fn choose(&mut self, instrument: Instrument, window: &mut Window, cx: &mut Context<Self>) {
        self.set_selection(Some(instrument), window, cx);
        cx.emit(Selected);
    }

    fn filter(&mut self, items: &mut Vec<crate::market::Candidate>) {
        let original = items.len();
        items.retain(|c| ui::holdings::registration::eligible(&c.instrument));
        self.excludes_index |= original != items.len();
    }

    fn active(&self) -> Option<usize> {
        self.active.or_else(|| self.results.as_ref()?.candidates.first().map(|_| 0))
    }

    fn key(&mut self, event: &gpui_kit::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control
            || modifiers.alt
            || modifiers.platform
            || modifiers.function
            || self.query.trim().is_empty()
            || self.selected.is_some()
            // The IME owns Enter, Escape and arrows until it commits the text.
            || self.input.read(cx).is_composing()
        {
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" => self.set_selection(None, window, cx),
            "enter" => {
                if let Some(instrument) = self
                    .active()
                    .and_then(|index| self.results.as_ref()?.candidates.get(index))
                    .map(|candidate| candidate.instrument.clone())
                {
                    self.choose(instrument, window, cx);
                }
            }
            "down" | "up" => {
                let Some(last) = self
                    .results
                    .as_ref()
                    .and_then(|results| results.candidates.len().checked_sub(1))
                else {
                    return;
                };
                let at = self.active.unwrap_or(0);
                self.active = Some(if event.keystroke.key == "down" {
                    (at + 1).min(last)
                } else {
                    at.saturating_sub(1)
                });
                self.scroll.scroll_to_item(self.active.unwrap_or(0));
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn list(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div()
            .id(SharedString::from(format!("{}-search-results", self.prefix)))
            .max_h(px(260.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(4.))
            .flex()
            .flex_col()
            .gap(px(2.));
        let results = self.results.as_ref();
        if results.is_none_or(|results| results.candidates.is_empty()) {
            let text = if self.loading {
                t!("settings.watchlist.searching")
            } else {
                t!("settings.watchlist.noResults")
            };
            list = list.child(div().px_3().py_2().text_xs().text_color(p.muted).child(text));
        }
        if let Some(results) = results {
            for (index, candidate) in results.candidates.iter().enumerate() {
                let item = candidate.instrument.clone();
                let (name, sub) = candidate_labels(&item);
                let source = if candidate.manual {
                    format!("{}  ·  {}", item.provider.name(), t!("settings.watchlist.manual"))
                } else if let Some(usd) = candidate.liquidity {
                    format!(
                        "{}  ·  {}",
                        item.provider.name(),
                        t!("settings.watchlist.liquidity", value = crate::format::compact(usd))
                    )
                } else {
                    item.provider.name().to_owned()
                };
                list =
                    list.child(
                        ListItem::new(SharedString::from(format!(
                            "{}-pick-{}",
                            self.prefix,
                            item.id()
                        )))
                        .selected(self.active() == Some(index))
                        .flex_shrink_0()
                        .px(px(9.))
                        .py(px(6.))
                        .rounded(px(6.))
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(
                                    ui::optics::emblem(crate::ui::prism::identity(&item), p, 23.)
                                        .flex_shrink_0(),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .flex()
                                                .items_baseline()
                                                .gap(px(6.))
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_size(px(13.))
                                                        .text_color(p.foreground)
                                                        .child(name),
                                                )
                                                .child(
                                                    div()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_size(px(12.))
                                                        .text_color(p.muted)
                                                        .child(sub),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .truncate()
                                                .text_size(px(11.))
                                                .text_color(if candidate.manual {
                                                    p.amber
                                                } else {
                                                    p.muted
                                                })
                                                .child(source),
                                        ),
                                ),
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| this.choose(item.clone(), window, cx),
                        )),
                    );
            }
            if self.loading && !results.candidates.is_empty() {
                list = list.child(
                    div()
                        .px_3()
                        .py_1()
                        .text_xs()
                        .text_color(p.muted)
                        .child(t!("settings.watchlist.searching")),
                );
            }
            if self.excludes_index {
                list = list.child(
                    div()
                        .px_2()
                        .py_1()
                        .text_xs()
                        .text_color(p.muted)
                        .whitespace_normal()
                        .child(t!("capital.indexHint")),
                );
            }
            for note in &results.notes {
                list = list
                    .child(div().px_2().py_1().text_xs().text_color(p.amber).child(note.clone()));
            }
        }
        list
    }
}

fn candidate_labels(item: &Instrument) -> (String, String) {
    use crate::market::ProviderId;
    if item.provider == ProviderId::DexScreener {
        let mut parts = Vec::new();
        if let Some(name) = &item.name {
            parts.push(name.clone());
        }
        if let Some(venue) = &item.venue {
            match &venue.dex {
                Some(dex) => parts.push(format!("{} · {dex}", venue.chain)),
                None => parts.push(venue.chain.clone()),
            }
        }
        return (item.base.clone(), parts.join(" · "));
    }
    let (name, detail) = item.row_label();
    let detail = detail.trim();
    if let Some(pair) = item.inverse_of() {
        return (name, format!("{detail} · {}", t!("common.inversePair", pair = pair)));
    }
    let market = if item.provider == ProviderId::Ths
        || item.symbol.ends_with(".SH")
        || item.symbol.ends_with(".SZ")
    {
        Some(t!("market.CN"))
    } else if item.provider == ProviderId::Longbridge && item.symbol.ends_with(".US") {
        Some(t!("market.US"))
    } else if item.provider == ProviderId::Longbridge && item.symbol.ends_with(".HK") {
        Some(t!("market.HK"))
    } else {
        None
    };
    let sub = match (!detail.is_empty(), market) {
        (true, Some(m)) => format!("{detail} · {m}"),
        (true, None) => detail.to_owned(),
        (false, Some(m)) => m.to_owned(),
        (false, None) => String::new(),
    };
    (name, sub)
}

impl Render for InstrumentPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let open = self.selected.is_none() && !self.query.trim().is_empty();
        let view = cx.entity();
        let dismiss = cx.entity();
        let body = Popover::new("instrument-results")
            .bg(p.popover.alpha(1.))
            .w(px(420.))
            .p_0()
            .mouse_button(gpui_kit::MouseButton::Middle)
            .overlay_closable(false)
            .track_focus(&self.input.read(cx).focus_handle(cx))
            .trigger(Input::new(&self.input).cleanable(true))
            .open(open)
            .on_open_change(move |open, window, cx| {
                if !*open {
                    dismiss.update(cx, |this, cx| this.set_selection(None, window, cx));
                }
            })
            .content(move |_, _, cx| {
                view.update(cx, |this, cx| div().w(px(420.)).child(this.list(p, cx)))
            });
        div().w_full().capture_key_down(cx.listener(Self::key)).child(body)
    }
}

/// Install source results after input events settle, so render checks stay offline.
#[cfg(feature = "test-support")]
pub(crate) fn sample_results(
    cx: &mut gpui_kit::HeadlessAppContext,
    window: gpui_kit::AnyWindowHandle,
    picker: &Entity<InstrumentPicker>,
    query: &str,
    results: Search,
) {
    cx.update_window(window, |_, window, cx| {
        let input = picker.read(cx).input.clone();
        input.update(cx, |input, cx| input.set_value(query.to_owned(), window, cx));
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        picker.update(cx, |picker, cx| {
            picker.generation.invalidate();
            picker.search_task = None;
            picker.query = query.to_owned();
            let mut results = results;
            picker.filter(&mut results.candidates);
            picker.results = Some(results);
            picker.loading = false;
            cx.notify();
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn debounce_restarts_and_rejects_stale_results() {
        let mut gate = SearchGeneration::default();
        let first = gate.start();
        let second = gate.start();
        assert!(!gate.accepts(first));
        assert!(gate.accepts(second));
        gate.invalidate();
        assert!(!gate.accepts(second));
    }
    // The event tells the caller when the clicked instrument is ready to read.
    #[test]
    fn popover_waits_for_ime_and_emits_the_clicked_instrument() {
        use crate::{
            market::{Candidate, ProviderId},
            model::{Settings, Shared},
        };
        use gpui_kit::{
            Bounds, EntityInputHandler as _, TestAppContext, WindowBounds, WindowOptions, size,
            test::TestWindowExt as _,
        };
        struct Stage {
            picker: Entity<InstrumentPicker>,
            selected: Option<Instrument>,
            _subscription: Subscription,
        }
        impl Render for Stage {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().p_4().child(self.picker.clone())
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let cx = TestAppContext::single();
        cx.update(gpui_kit::init);
        let (shared, _control) = Shared::new(
            Settings::default(),
            dir.path().join("settings.json"),
            Default::default(),
            dir.path().join("credentials.json"),
        );
        let app = cx.update(|cx| App::new(cx, runtime.handle().clone(), shared));
        {
            let opening = cx.update(|cx| {
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(460.), px(400.)),
                        ))),
                        ..Default::default()
                    },
                    cx,
                    move |window, cx| {
                        let picker = cx.new(|cx| {
                            InstrumentPicker::new(app.clone(), "sample", || "Search", window, cx)
                        });
                        cx.new(|cx| {
                            let subscription = cx.subscribe(
                                &picker,
                                |this: &mut Stage, picker, _: &Selected, cx| {
                                    this.selected = picker.read(cx).selection().cloned();
                                    cx.notify();
                                },
                            );
                            Stage { picker, selected: None, _subscription: subscription }
                        })
                    },
                )
            });
            let (window, stage) = cx.foreground_executor().block_test(opening).unwrap();
            cx.update(|cx| {
                let picker = stage.read(cx).picker.clone();
                picker.update(cx, |picker, cx| {
                    picker.query = "AU9999".into();
                    picker.results = Some(Search {
                        candidates: vec![Candidate {
                            instrument: ProviderId::Eastmoney
                                .provider()
                                .bare("118.AU9999")
                                .unwrap(),
                            manual: false,
                            liquidity: None,
                        }],
                        notes: Vec::new(),
                    });
                    cx.notify();
                });
                window
                    .update(cx, |_, window, cx| {
                        // A previous result is still visible while the user
                        // confirms an IME candidate for the next query.
                        let input = picker.read(cx).input.clone();
                        input.update(cx, |state, cx| {
                            state.replace_and_mark_text_in_range(
                                None,
                                "jin",
                                Some(3..3),
                                window,
                                cx,
                            );
                        });
                        let enter = gpui_kit::KeyDownEvent {
                            keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
                            is_held: false,
                            prefer_character_input: false,
                        };
                        picker.update(cx, |picker, cx| picker.key(&enter, window, cx));
                        assert!(picker.read(cx).selection().is_none());
                        assert!(input.read(cx).is_composing());
                        window.click(SharedString::from("sample-pick-eastmoney:118.AU9999"), cx)
                    })
                    .unwrap();
            });
            cx.run_until_parked();
            cx.update(|cx| {
                assert_eq!(stage.read(cx).selected.as_ref().unwrap().id(), "eastmoney:118.AU9999")
            });
        }
    }
}
