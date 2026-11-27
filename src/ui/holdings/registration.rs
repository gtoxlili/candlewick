//! Registering a holding kept somewhere the app does not sync: pick the
//! instrument whose quotes value it, then where it is held, how much and,
//! optionally, at what unit cost. The same dialog edits and removes a record.

use crate::{
    api,
    app::App,
    manual::{Holding, Input},
    model::Instrument,
    ui::{
        self,
        instrument_picker::{InstrumentPicker, Selected},
        theme::Palette,
    },
};
use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window,
    component::{
        Disableable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        input::{Input as TextInput, InputEvent, InputState},
        tag::Tag,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

/// What the dialog works on.
pub enum Target {
    New,
    /// An existing record; its instrument stays.
    Edit(Box<Holding>),
}

pub struct RegistrationForm {
    app: App,
    editing: Option<Holding>,
    picker: Entity<InstrumentPicker>,
    /// Platform, quantity, unit cost.
    inputs: [Entity<InputState>; 3],
    platforms: Vec<String>,
    problem: Option<SharedString>,
    confirming_removal: bool,
    _subscriptions: Vec<Subscription>,
}

/// Opens the registration dialog over `window`.
pub fn open(
    app: &App,
    target: Target,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> Entity<RegistrationForm> {
    let form = cx.new(|cx| RegistrationForm::new(app.clone(), target, window, cx));
    let title = if form.read(cx).editing.is_some() {
        t!("holdings.manual.editTitle")
    } else {
        t!("holdings.manual.title")
    };
    let focus = form.read(cx).first_focus(cx);
    let content = form.clone();
    // The window's own fill lets the desktop through; a dialog sits on the
    // popup surface instead, so what is under it does not show.
    let palette_app = app.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let form = content.clone();
        dialog
            .w(px(440.))
            .bg(Palette::current(&palette_app, cx).popover.alpha(1.))
            .title(title)
            .content(move |content, _, _| content.child(form.clone()))
    });
    window.defer(cx, move |window, cx| window.focus(&focus, cx));
    form
}

impl RegistrationForm {
    fn new(app: App, target: Target, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editing = match target {
            Target::New => None,
            Target::Edit(holding) => Some(*holding),
        };
        let mut subscriptions = Vec::new();
        let values = editing.as_ref().map(|holding| {
            [
                holding.input.platform.clone(),
                holding.input.amount.to_string(),
                holding.input.cost.map(|cost| cost.to_string()).unwrap_or_default(),
            ]
        });
        let placeholders = [
            t!("holdings.manual.platformPlaceholder"),
            t!("holdings.manual.amountPlaceholder"),
            t!("holdings.manual.costPlaceholder"),
        ];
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
                        this.problem = None;
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => this.save(window, cx),
                    _ => {}
                },
            ));
            input
        });
        let picker = cx.new(|cx| {
            InstrumentPicker::new(
                app.clone(),
                "register",
                t!("holdings.manual.search").to_owned(),
                window,
                cx,
            )
        });
        subscriptions.push(cx.subscribe_in(
            &picker,
            window,
            |this, _, _: &Selected, window, cx| {
                this.problem = None;
                let platform = this.inputs[0].clone();
                window.defer(cx, move |window, cx| window.focus(&platform.focus_handle(cx), cx));
                cx.notify();
            },
        ));
        let mut platforms: Vec<String> = Vec::new();
        for value in &api::get_portfolio(&app).manual_holdings {
            let platform = &value.holding.input.platform;
            if !platforms.contains(platform) {
                platforms.push(platform.clone());
            }
        }
        Self {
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

    #[cfg(all(target_os = "macos", feature = "test-support"))]
    pub(crate) fn picker(&self) -> Entity<InstrumentPicker> {
        self.picker.clone()
    }

    fn first_focus(&self, cx: &gpui_kit::App) -> gpui_kit::FocusHandle {
        if self.editing.is_some() {
            self.inputs[1].focus_handle(cx)
        } else {
            self.picker.read(cx).focus_handle(cx)
        }
    }

    fn instrument(&self, cx: &gpui_kit::App) -> Option<Instrument> {
        match &self.editing {
            Some(holding) => Some(holding.input.instrument.clone()),
            None => self.picker.read(cx).selection().cloned(),
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(instrument) = self.instrument(cx) else { return };
        let values: Vec<String> =
            self.inputs.iter().map(|input| input.read(cx).value().trim().to_owned()).collect();
        let number = |text: &str| {
            text.replace(',', "")
                .parse::<f64>()
                .map_err(|_| t!("holdings.manual.invalidNumber").to_owned())
        };
        let result = (|| {
            let input = Input {
                platform: values[0].clone(),
                instrument,
                amount: number(&values[1])?,
                cost: if values[2].is_empty() { None } else { Some(number(&values[2])?) },
            };
            match &self.editing {
                Some(holding) => api::replace_manual_holding(&self.app, &holding.id, input),
                None => api::create_manual_holding(&self.app, input),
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
        match api::remove_manual_holding(&self.app, &holding.id) {
            Ok(()) => window.close_dialog(cx),
            Err(error) => {
                self.problem = Some(error.to_string().into());
                cx.notify();
            }
        }
    }
}

fn instrument_title(instrument: &Instrument, p: Palette) -> impl IntoElement {
    let (name, code) = instrument.row_label();
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_baseline()
                .gap(px(6.))
                .overflow_hidden()
                .whitespace_nowrap()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child(name),
                )
                .child(div().text_xs().text_color(p.muted).child(code.trim().to_owned())),
        )
        .child(Tag::secondary().small().child(instrument.provider.name()))
}

impl Render for RegistrationForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let instrument = self.instrument(cx);
        let field = |label: String, input: &Entity<InputState>| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_xs().text_color(p.muted).whitespace_nowrap().child(label.clone()))
                .child(TextInput::new(input).aria_label(label))
        };
        let mut body = div().flex().flex_col().gap_3().text_size(px(13.)).text_color(p.foreground);
        body = match (&self.editing, &instrument) {
            (Some(_), Some(instrument)) => body.child(instrument_title(instrument, p)),
            _ => body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div().text_xs().text_color(p.muted).child(t!("holdings.manual.instrument")),
                    )
                    .child(self.picker.clone()),
            ),
        };
        if let Some(instrument) = &instrument {
            let metadata = instrument.metadata();
            let unit = ui::widgets::quantity_unit(metadata.quantity_unit);
            let typed = self.inputs[0].read(cx).value().trim().to_lowercase();
            let suggestions: Vec<String> = self
                .platforms
                .iter()
                .filter(|platform| {
                    platform.to_lowercase() != typed && platform.to_lowercase().contains(&typed)
                })
                .take(6)
                .cloned()
                .collect();
            body = body
                .child(field(t!("holdings.manual.platform").to_owned(), &self.inputs[0]))
                .when(!suggestions.is_empty(), |body| {
                    body.child(div().flex().flex_wrap().gap_1().mt(px(-6.)).children(
                        suggestions.into_iter().enumerate().map(|(index, platform)| {
                            let input = self.inputs[0].clone();
                            let value = platform.clone();
                            Button::new(("platform", index))
                                .xsmall()
                                .ghost()
                                .label(platform)
                                .on_click(move |_, window, cx| {
                                    input.update(cx, |input, cx| {
                                        input.set_value(value.clone(), window, cx)
                                    });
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
                            t!("holdings.manual.cost", currency = instrument.quote.as_str()),
                            &self.inputs[2],
                        ))),
                );
        }
        if let Some(problem) = &self.problem {
            body = body.child(
                div()
                    .id("registration-problem")
                    .text_xs()
                    .text_color(p.red)
                    .whitespace_normal()
                    .child(problem.clone()),
            );
        }
        let complete = instrument.is_some()
            && self.inputs[..2].iter().all(|input| !input.read(cx).value().trim().is_empty());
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
                .pt_2()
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
                        .disabled(!complete)
                        .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                ),
        )
    }
}
