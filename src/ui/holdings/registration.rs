//! Registering a holding kept somewhere the app does not sync: pick the
//! instrument whose quotes value it, then where it is held, how much and,
//! optionally, at what unit cost. The same dialog edits and removes a record.

mod existing;
mod receipt;

use crate::{
    api,
    app::{App, Topic},
    manual::{Holding, Input},
    model::{Instrument, Quote},
    ui::{
        self,
        instrument_picker::{InstrumentPicker, Selected},
        theme::Palette,
    },
};
use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement as _, Styled, Subscription,
    Task, TestSupportExt as _, Window,
    component::{
        Disableable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        input::{Input as TextInput, InputEvent, InputState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

/// What the dialog works on.
pub enum Target {
    New,
    /// Open from a chart, keeping the provider and quote unit fixed.
    Quoted(Box<Origin>),
    /// An existing record; its instrument stays.
    Edit(Box<Holding>),
}

pub struct Origin {
    instrument: Instrument,
    // Never published into a feed. The chart may quote an item that
    // hasn't been added to any persistent subscription.
    print: Option<receipt::Print>,
}

pub struct RegistrationForm {
    app: App,
    editing: Option<Holding>,
    origin: Option<Origin>,
    existing: existing::Records,
    picker: Entity<InstrumentPicker>,
    /// Platform, quantity, unit cost.
    inputs: [Entity<InputState>; 3],
    platforms: Vec<String>,
    current: Option<Quote>,
    last_choice: Option<String>,
    _quotes: Task<()>,
    _access: Task<()>,
    _portfolio: Task<()>,
    _locale: Task<()>,
    missing_rate: bool,
    problem: Option<SharedString>,
    confirming_removal: bool,
    _subscriptions: Vec<Subscription>,
}

/// An index is quoted in points. Existing user records still round-trip
/// through Edit and the by-id API, but new registrations need actual units.
pub(in crate::ui) fn eligible(item: &Instrument) -> bool {
    item.metadata().asset_class != crate::market::AssetClass::Index
}

/// A chart may have a live price even before an instrument is subscribed
/// in the portfolio. Capture a dated snapshot for this one draft only.
pub fn from_chart(
    app: &App,
    chart: &Entity<ui::chart::model_state::ChartModel>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    let model = chart.read(cx);
    let Some(item) = model.instrument().filter(|i| eligible(i)) else { return };
    let print = receipt::Print::from_chart(app, item, model);
    open(app, Target::Quoted(Box::new(Origin { instrument: item.clone(), print })), window, cx);
}

/// Opens the registration dialog over `window`.
pub fn open(
    app: &App,
    target: Target,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> Entity<RegistrationForm> {
    let form = cx.new(|cx| RegistrationForm::new(app.clone(), target, window, cx));
    let editing = form.read(cx).editing.is_some();
    let focus = form.read(cx).first_focus(cx);
    let content = form.clone();
    // The window's own fill lets the desktop through; a dialog sits on the
    // popup surface instead, so what is under it does not show.
    let palette_app = app.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let form = content.clone();
        let title =
            if editing { t!("holdings.manual.editTitle") } else { t!("holdings.manual.title") };
        dialog
            .w(px(665.))
            .overlay_closable(false)
            // InputEvent::PressEnter validates and closes on success.
            // Propagated Enter must never dismiss a rejected edit or
            // confirm the draft below a successfully closed sheet.
            .on_ok(|_, _, _| false)
            .bg(Palette::current(&palette_app, cx).popover.alpha(1.))
            .title(title)
            .content(move |content, _, _| content.child(form.clone()))
    });
    window.defer(cx, move |window, cx| window.focus(&focus, cx));
    form
}

impl RegistrationForm {
    fn new(app: App, target: Target, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (editing, origin) = match target {
            Target::New => (None, None),
            Target::Quoted(origin) => (None, Some(*origin)),
            Target::Edit(holding) => (Some(*holding), None),
        };
        let mut subscriptions = Vec::new();
        let values = editing.as_ref().map(|holding| {
            [
                holding.input.platform.clone(),
                holding.input.amount.to_string(),
                holding.input.cost.map(|cost| cost.to_string()).unwrap_or_default(),
            ]
        });
        let placeholders = Self::placeholders();
        let inputs = std::array::from_fn(|index| {
            let value = values.as_ref().map(|values| values[index].clone()).unwrap_or_default();
            let input = cx.new(|cx| {
                InputState::new(window, cx).placeholder(placeholders[index]).default_value(value)
            });
            subscriptions.push(cx.subscribe_in(
                &input,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        this.confirming_removal = false;
                        this.problem = None;
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } if !this.confirming_removal => {
                        this.save(window, cx)
                    }
                    _ => {}
                },
            ));
            input
        });
        let picker = cx.new(|cx| {
            InstrumentPicker::new(
                app.clone(),
                "register",
                || t!("holdings.manual.search"),
                window,
                cx,
            )
        });
        subscriptions.push(cx.subscribe_in(
            &picker,
            window,
            |this, picker, _: &Selected, window, cx| {
                this.problem = None;
                if let Some(item) = picker.read(cx).selection().cloned() {
                    if this.last_choice.as_ref().is_some_and(|id| *id != item.id()) {
                        // A cost in grams, shares or a different quote unit
                        // may not silently become a cost for the next asset.
                        for input in &this.inputs[1..] {
                            input.update(cx, |state, cx| state.set_value("", window, cx));
                        }
                    }
                    this.last_choice = Some(item.id());
                    this.current = Self::quote(&this.app, &item);
                    this.existing = existing::Records::read(&this.app, &item);
                    this.missing_rate = Self::needs_rate(&this.app, &item);
                    let platform = this.inputs[0].clone();
                    window.defer(cx, move |w, cx| w.focus(&platform.focus_handle(cx), cx));
                } else {
                    this.current = None;
                    this.existing = existing::Records::default();
                }
                cx.notify();
            },
        ));
        let platforms = Self::platforms(&app);
        let fixed = origin
            .as_ref()
            .map(|form| &form.instrument)
            .or_else(|| editing.as_ref().map(|h| &h.input.instrument));
        let current = fixed.and_then(|item| Self::quote(&app, item));
        let missing_rate = fixed.is_some_and(|i| Self::needs_rate(&app, i));
        let existing = origin
            .as_ref()
            .map(|o| existing::Records::read(&app, &o.instrument))
            .unwrap_or_default();
        let quotes = ui::on_change(&app, Topic::Quotes, cx, |this, cx| {
            if let Some(item) = this.instrument(cx) {
                let current = Self::quote(&this.app, &item);
                if current.is_some()
                    && let Some(ref mut from) = this.origin
                {
                    from.print = None;
                }
                if current != this.current {
                    this.current = current;
                    cx.notify();
                } else if let Some(origin) = &mut this.origin
                    && origin.print.is_some_and(|s| !s.eligible(&this.app, &origin.instrument))
                {
                    origin.print = None;
                    cx.notify();
                }
            }
        });
        let access = ui::closes::on_source(&app, cx, |this, source, cx| {
            if this.instrument(cx).is_some_and(|item| item.provider == source) {
                this.current = None;
                if let Some(origin) = &mut this.origin {
                    origin.print = None;
                }
                cx.notify();
            }
        });
        let portfolio = ui::on_change(&app, Topic::Portfolio, cx, |this, cx| {
            let platforms = Self::platforms(&this.app);
            if platforms != this.platforms {
                this.platforms = platforms;
                cx.notify();
            }
            if let Some(item) = this.instrument(cx) {
                if this.editing.is_none() {
                    let next = existing::Records::read(&this.app, &item);
                    if next != this.existing {
                        this.existing = next;
                        cx.notify();
                    }
                }
                let needs = Self::needs_rate(&this.app, &item);
                if needs != this.missing_rate {
                    this.missing_rate = needs;
                    cx.notify();
                }
            }
        });
        let locale = ui::observe_in(&app, Topic::Locale, window, cx, |this: &mut Self, w, cx| {
            for (input, label) in this.inputs.iter().zip(Self::placeholders()) {
                input.update(cx, |input, cx| input.set_placeholder(label, w, cx));
            }
        });
        Self {
            _locale: locale,
            missing_rate,
            existing,
            origin,
            _portfolio: portfolio,
            current,
            last_choice: None,
            _quotes: quotes,
            _access: access,
            app,
            editing,
            picker,
            inputs,
            platforms,
            problem: None,
            confirming_removal: false,
            _subscriptions: subscriptions,
        }
    }

    #[cfg(feature = "test-support")]
    pub(crate) fn picker(&self) -> Entity<InstrumentPicker> {
        self.picker.clone()
    }

    fn platforms(app: &App) -> Vec<String> {
        let model = app.shared().model();
        let mut seen = std::collections::HashSet::new();
        model
            .manual
            .entries
            .iter()
            .map(|record| &record.input.platform)
            .filter(|platform| seen.insert(*platform))
            .cloned()
            .collect()
    }

    fn placeholders() -> [&'static str; 3] {
        [
            t!("holdings.manual.platformPlaceholder"),
            t!("holdings.manual.amountPlaceholder"),
            t!("holdings.manual.costPlaceholder"),
        ]
    }

    fn first_focus(&self, cx: &gpui_kit::App) -> gpui_kit::FocusHandle {
        if self.editing.is_some() {
            self.inputs[1].focus_handle(cx)
        } else if self.origin.is_some() {
            self.inputs[0].focus_handle(cx)
        } else {
            self.picker.read(cx).focus_handle(cx)
        }
    }

    fn instrument(&self, cx: &gpui_kit::App) -> Option<Instrument> {
        match &self.editing {
            Some(holding) => Some(holding.input.instrument.clone()),
            None => self
                .origin
                .as_ref()
                .map(|v| v.instrument.clone())
                .or_else(|| self.picker.read(cx).selection().cloned()),
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(instrument) = self.instrument(cx) else { return };
        let values: Vec<String> =
            self.inputs.iter().map(|input| input.read(cx).value().trim().to_owned()).collect();
        let number = |text: &str| {
            crate::format::parse_number(text)
                .ok_or_else(|| t!("holdings.manual.invalidNumber").to_owned())
        };
        let result = (|| {
            let input = Input {
                platform: values[0].clone(),
                instrument,
                amount: number(&values[1])?,
                cost: if values[2].is_empty() { None } else { Some(number(&values[2])?) },
            };
            match &self.editing {
                Some(holding) => api::edit_manual_holding(&self.app, holding, Some(input)),
                None => api::create_manual_holding(&self.app, input).map(|_| ()),
            }
            .map_err(|error| error.to_string())
        })();
        match result {
            Ok(_) => window.close_dialog(cx),
            Err(error) => {
                self.problem = Some(error.into());
                cx.notify();
            }
        }
    }

    fn remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(holding) = &self.editing else { return };
        match api::edit_manual_holding(&self.app, holding, None) {
            Ok(()) => window.close_dialog(cx),
            Err(error) => {
                self.problem = Some(error.to_string().into());
                cx.notify();
            }
        }
    }
}

impl RegistrationForm {
    fn watchlist(&self, p: Palette) -> Option<impl IntoElement + use<>> {
        let items: Vec<_> = self
            .app
            .shared()
            .model()
            .settings
            .watchlist
            .iter()
            .filter(|i| eligible(i))
            .take(5)
            .cloned()
            .collect();
        if items.is_empty() {
            return None;
        }
        let mut rows = div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .px(px(14.))
            .w(px(202.))
            .flex_shrink_0()
            .border_l_1()
            .border_color(p.border)
            .child(
                div()
                    .text_color(p.muted)
                    .text_size(px(11.))
                    .mb(px(4.))
                    .child(t!("capital.useList")),
            );
        for (index, item) in items.into_iter().enumerate() {
            let name = item.pair_label();
            let picker = self.picker.clone();
            rows = rows.child(
                div()
                    .id(("quick-register", index))
                    .test_support()
                    .h(px(29.))
                    .w_full()
                    .px(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .rounded(px(7.))
                    .hover(move |s| s.bg(p.fill))
                    .child(
                        ui::optics::emblem(crate::ui::prism::identity(&item), p, 20.)
                            .flex_shrink_0(),
                    )
                    .child(div().text_size(px(12.)).min_w_0().truncate().child(name))
                    .on_click(move |_, w, cx| {
                        picker.update(cx, |picker, cx| picker.choose(item.clone(), w, cx))
                    }),
            );
        }
        Some(rows)
    }

    fn needs_rate(app: &App, item: &Instrument) -> bool {
        app.shared().model().manual_prices().usd_rate(item, &item.metadata()).is_none()
    }

    fn duplicate(&self, item: &Instrument, platform: &str) -> bool {
        if platform.is_empty() {
            return false;
        }
        let asset = item.metadata().asset_id;
        self.app.shared().model().manual.entries.iter().any(|holding| {
            self.editing.as_ref().is_none_or(|old| old.id != holding.id)
                && holding.input.platform.to_lowercase() == platform
                && holding.input.instrument.metadata().asset_id == asset
        })
    }
}

impl Render for RegistrationForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let instrument = self.instrument(cx);
        let field = |label: String, input: &Entity<InputState>| {
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(div().text_xs().text_color(p.muted).truncate().child(label.clone()))
                .child(TextInput::new(input).aria_label(label))
        };
        let mut fields = div().flex_1().min_w_0().flex().flex_col().gap(px(13.));
        if self.editing.is_none() && self.origin.is_none() {
            fields = fields.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(
                        div().text_xs().text_color(p.muted).child(t!("holdings.manual.instrument")),
                    )
                    .child(self.picker.clone()),
            );
        }
        let mut body =
            div().flex().flex_col().gap(px(12.)).text_size(px(13.)).text_color(p.foreground);
        let mut ready = false;
        let side = if let Some(item) = &instrument {
            let meta = item.metadata();
            let unit = ui::widgets::quantity_unit(meta.quantity_unit);
            let typed = self.inputs[0].read(cx).value().trim().to_lowercase();
            let suggestions: Vec<String> = self
                .platforms
                .iter()
                .filter(|s| s.to_lowercase() != typed && s.to_lowercase().contains(&typed))
                .take(4)
                .cloned()
                .collect();
            let name = if self.editing.is_some() || self.origin.is_some() {
                item.pair_label()
            } else {
                item.symbol.clone()
            };
            fields = fields
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(p.muted)
                                .child(item.provider.name()),
                        ),
                )
                .children(self.existing.rows(&self.app, p))
                .child(field(t!("holdings.manual.platform").to_owned(), &self.inputs[0]))
                .when(!suggestions.is_empty(), |b| {
                    b.child(div().flex().gap_1().mt(px(-6.)).children(
                        suggestions.into_iter().enumerate().map(|(index, platform)| {
                            let input = self.inputs[0].clone();
                            let quantity = self.inputs[1].clone();
                            div()
                                .id(("platform", index))
                                .min_w_0()
                                .rounded(px(5.))
                                .px(px(7.))
                                .py(px(3.))
                                .text_color(p.glow)
                                .text_size(px(11.))
                                .truncate()
                                .cursor_pointer()
                                .bg(p.fill)
                                .hover(move |s| s.bg(p.fill_strong))
                                .child(platform.clone())
                                .on_click(move |_, w, cx| {
                                    input.update(cx, |input, cx| {
                                        input.set_value(platform.clone(), w, cx)
                                    });
                                    w.focus(&quantity.focus_handle(cx), cx);
                                })
                        }),
                    ))
                })
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(div().flex_1().min_w_0().child(field(
                            t!("holdings.manual.amount", unit = unit),
                            &self.inputs[1],
                        )))
                        .child(div().flex_1().min_w_0().child(field(
                            t!("holdings.manual.cost", currency = item.quote.as_str()),
                            &self.inputs[2],
                        ))),
                );
            let figures = self.figures(cx);
            if figures.invalid && self.problem.is_none() {
                fields = fields.child(
                    div()
                        .text_xs()
                        .text_color(p.red)
                        .whitespace_normal()
                        .child(t!("holdings.manual.invalidNumber")),
                );
            }
            if self.duplicate(item, &typed) {
                fields = fields.child(
                    div()
                        .id("duplicate-notice")
                        .test_support()
                        .text_xs()
                        .text_color(p.amber)
                        .whitespace_normal()
                        .child(t!("capital.duplicate")),
                );
            } else if meta.asset_class == crate::market::AssetClass::Index {
                fields = fields.child(
                    div()
                        .text_xs()
                        .text_color(p.amber)
                        .whitespace_normal()
                        .child(t!("capital.indexHint")),
                );
            } else if self.editing.is_none() {
                fields = fields.child(
                    div()
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .whitespace_normal()
                        .child(t!("capital.formHint")),
                );
            }
            if let Some(entry) = &self.editing {
                fields = fields.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .child(t!(
                            "capital.replaceAmount",
                            amount = entry.input.amount.to_string(),
                            unit = unit
                        ))
                        .child(t!("capital.updated", time = super::detail::stamp(entry.updated))),
                );
            }
            if self.missing_rate {
                fields = fields.child(
                    div()
                        .id("missing-rate")
                        .test_support()
                        .text_xs()
                        .text_color(p.amber)
                        .whitespace_normal()
                        .child(t!("capital.notConverted", unit = item.quote.clone())),
                );
            }
            ready = !figures.invalid
                && !typed.is_empty()
                && !self.inputs[1].read(cx).value().trim().is_empty();
            Some(self.receipt(item, figures, p).into_any_element())
        } else {
            fields = fields.child(
                div()
                    .text_size(px(12.))
                    .text_color(p.muted)
                    .whitespace_normal()
                    .child(t!("capital.formHint")),
            );
            self.watchlist(p).map(IntoElement::into_any_element)
        };
        body = body.child(div().flex().gap(px(20.)).child(fields).children(side));
        if let Some(problem) = &self.problem {
            body = body.child(
                div()
                    .id("registration-problem")
                    .test_support()
                    .text_xs()
                    .text_color(p.red)
                    .whitespace_normal()
                    .child(problem.clone()),
            );
        }
        if self.confirming_removal
            && let Some(old) = &self.editing
        {
            body = body.child(
                div().text_size(px(12.)).text_color(p.amber).whitespace_normal().child(t!(
                    "capital.clearRecord",
                    name = old.input.instrument.pair_label(),
                    account = old.input.platform.clone()
                )),
            );
        }
        let removal = self.editing.is_some().then(|| {
            if self.confirming_removal {
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("registration-confirm-remove")
                            .danger()
                            .small()
                            .label(t!("holdings.manual.delete"))
                            .on_click(cx.listener(|this, _, window, cx| this.remove(window, cx))),
                    )
                    .child(
                        Button::new("registration-keep")
                            .ghost()
                            .small()
                            .label(t!("holdings.manual.keep"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirming_removal = false;
                                cx.notify();
                            })),
                    )
            } else {
                div().child(
                    Button::new("registration-remove")
                        .ghost()
                        .small()
                        .label(t!("holdings.manual.delete"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirming_removal = true;
                            cx.notify();
                        })),
                )
            }
        });
        body.child(
            div()
                .border_t_1()
                .border_color(p.border)
                .pt(px(12.))
                .flex()
                .items_center()
                .gap_2()
                .children(removal)
                .child(div().flex_1())
                .child(
                    Button::new("registration-cancel")
                        .small()
                        .label(t!("holdings.manual.cancel"))
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
                .child(
                    Button::new("registration-save")
                        .primary()
                        .small()
                        .label(t!("holdings.manual.save"))
                        .disabled(!ready || self.confirming_removal)
                        .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                ),
        )
    }
}
