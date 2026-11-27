//! The chart's price alerts: a bell in the title bar whose popover lists the
//! instrument's alerts and sets a new one at a typed price. The direction
//! follows from the price now, which the popover states before it is set.

use gpui_kit::{
    AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Task, Window,
    assets::IconName,
    component::{
        Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
        popover::Popover,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::model_state::ChartModel;
use crate::{
    alerts::{Alert, Direction},
    api,
    app::{App, Topic},
    format,
    ui::{self, theme::Palette},
};

pub struct AlertsPanel {
    app: App,
    model: Entity<ChartModel>,
    input: Entity<InputState>,
    /// The instrument the alerts were read for; the chart's frequent
    /// updates only reread them when it changes.
    shown: Option<String>,
    alerts: Vec<Alert>,
    problem: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
    _observers: Vec<Task<()>>,
}

impl AlertsPanel {
    pub fn new(
        app: App,
        model: Entity<ChartModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t!("chart.alertPrice")));
        let subscriptions =
            vec![
                cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                    match event {
                        InputEvent::Change => {
                            this.problem = None;
                            cx.notify();
                        }
                        InputEvent::PressEnter { .. } => this.add(window, cx),
                        _ => {}
                    }
                }),
                cx.observe(&model, |this, model, cx| {
                    let id = model.read(cx).instrument().map(|instrument| instrument.id());
                    if id != this.shown {
                        this.reload(cx);
                    }
                }),
            ];
        let observers = vec![ui::observe(&app, Topic::Alerts, cx, |this, cx| this.reload(cx))];
        let mut panel = Self {
            app,
            model,
            input,
            shown: None,
            alerts: Vec::new(),
            problem: None,
            _subscriptions: subscriptions,
            _observers: observers,
        };
        panel.reload(cx);
        panel
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let id = self.model.read(cx).instrument().map(|instrument| instrument.id());
        let alerts = id
            .as_ref()
            .and_then(|id| api::get_instrument_alerts(&self.app, id).ok())
            .unwrap_or_default();
        self.shown = id;
        if alerts != self.alerts {
            self.alerts = alerts;
            cx.notify();
        }
    }

    /// Whether an alert of the instrument still waits for its price.
    pub fn armed(&self) -> bool {
        self.alerts.iter().any(|alert| alert.triggered.is_none())
    }

    /// The chart's own price, while its stream is live.
    fn live(&self, cx: &gpui_kit::App) -> Option<f64> {
        let market = self.model.read(cx).market()?;
        (market.feed() == crate::market::FeedState::Live).then(|| market.price()).flatten()
    }

    /// What an alert set now is measured against, as creating it will be.
    fn last(&self, cx: &gpui_kit::App) -> Option<f64> {
        let instrument = self.model.read(cx).instrument()?.clone();
        api::alert_baseline(&self.app, &instrument, self.live(cx))
    }

    fn decimals(&self, price: f64, cx: &gpui_kit::App) -> usize {
        let tick = self.model.read(cx).instrument().and_then(|instrument| instrument.decimals);
        format::decimals(price, tick)
    }

    /// Fills the price field with the price now, ready to adjust.
    pub fn prepare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self
            .last(cx)
            .map(|last| format::price(last, self.decimals(last, cx)).replace(',', ""))
            .unwrap_or_default();
        self.problem = None;
        self.input.update(cx, |input, cx| input.set_value(value, window, cx));
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(instrument) = self.model.read(cx).instrument().cloned() else { return };
        let text = self.input.read(cx).value().trim().replace(',', "");
        let result = text
            .parse::<f64>()
            .map_err(|_| t!("alerts.invalidPrice").to_owned())
            .and_then(|target| {
                api::create_alert(&self.app, instrument, target, self.live(cx))
                    .map_err(|error| error.to_string())
            });
        match result {
            Ok(_) => {
                self.problem = None;
                self.input.update(cx, |input, cx| input.set_value("", window, cx));
                self.reload(cx);
            }
            Err(error) => self.problem = Some(error.into()),
        }
        cx.notify();
    }

    fn row(&self, alert: &Alert, palette: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let decimals = self.decimals(alert.target, cx);
        let (arrow, color) = match alert.direction {
            Direction::Above => ("↑", palette.up),
            Direction::Below => ("↓", palette.down),
        };
        let detail = match &alert.triggered {
            Some(trigger) => t!(
                "chart.alertFired",
                time = format::clock(trigger.fired_at),
                price = format::price(trigger.price, self.decimals(trigger.price, cx))
            ),
            None => match alert.direction {
                Direction::Above => t!("chart.alertWhenAbove").to_owned(),
                Direction::Below => t!("chart.alertWhenBelow").to_owned(),
            },
        };
        let id = alert.id.clone();
        let rearm = alert.triggered.is_some().then(|| {
            let id = id.clone();
            Button::new(SharedString::from(format!("alert-rearm-{id}")))
                .ghost()
                .xsmall()
                .label(t!("chart.alertRearm"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Err(error) = api::rearm_alert(&this.app, &id, this.live(cx)) {
                        this.problem = Some(error.to_string().into());
                    }
                    cx.notify();
                }))
        });
        div()
            .flex()
            .items_center()
            .gap_2()
            .py_1()
            .child(div().w(px(12.)).text_color(color).child(arrow))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(ui::tabular(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .when(alert.triggered.is_some(), |price| {
                                price.text_color(palette.muted)
                            })
                            .child(format::price(alert.target, decimals)),
                    ))
                    .child(div().text_xs().text_color(palette.muted).child(detail)),
            )
            .children(rearm)
            .child(
                Button::new(SharedString::from(format!("alert-remove-{id}")))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .accessibility_label(t!("chart.alertRemove"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(error) = api::remove_alert(&this.app, &id) {
                            this.problem = Some(error.to_string().into());
                        }
                        cx.notify();
                    })),
            )
    }
}

impl Render for AlertsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::current(&self.app, cx);
        let last = self.last(cx);
        let typed = self.input.read(cx).value().trim().replace(',', "").parse::<f64>().ok();
        let hint = match (typed, last) {
            (Some(target), Some(last)) if target > last => t!("chart.alertWhenAbove").to_owned(),
            (Some(target), Some(last)) if target < last => t!("chart.alertWhenBelow").to_owned(),
            (_, Some(last)) => {
                t!("chart.alertNow", price = format::price(last, self.decimals(last, cx)))
            }
            (_, None) => t!("alerts.noQuote").to_owned(),
        };
        let alerts = self.alerts.clone();
        let mut rows = Vec::with_capacity(alerts.len());
        for alert in &alerts {
            rows.push(self.row(alert, palette, cx).into_any_element());
        }
        div()
            .w(px(280.))
            .flex()
            .flex_col()
            .gap_2()
            .text_size(px(13.))
            .text_color(palette.foreground)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(t!("chart.alerts")))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.input).small()))
                    .child(
                        Button::new("alert-add")
                            .small()
                            .label(t!("chart.alertAdd"))
                            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                    ),
            )
            .child(match &self.problem {
                Some(problem) => div()
                    .text_xs()
                    .text_color(palette.red)
                    .whitespace_normal()
                    .child(problem.clone()),
                None => div().text_xs().text_color(palette.muted).child(hint),
            })
            .when(!rows.is_empty(), |panel| {
                panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .pt_1()
                        .border_t_1()
                        .border_color(palette.border)
                        .children(rows),
                )
            })
            .child(
                div()
                    .text_xs()
                    .text_color(palette.faint)
                    .whitespace_normal()
                    .child(t!("chart.alertNote")),
            )
    }
}

/// The title bar's bell: rings while an alert is armed; opens the panel.
pub fn bell(panel: &Entity<AlertsPanel>, palette: Palette, cx: &gpui_kit::App) -> Popover {
    let armed = panel.read(cx).armed();
    let content = panel.clone();
    let prepare = panel.clone();
    Popover::new("chart-alerts")
        .trigger(
            Button::new("chart-alerts-trigger")
                .ghost()
                .small()
                .accessibility_label(t!("chart.alerts"))
                .tooltip(t!("chart.alerts"))
                .child(
                    Icon::new(if armed { IconName::BellRing } else { IconName::Bell })
                        .size(px(14.))
                        .when(armed, |icon| icon.text_color(palette.amber)),
                )
                .on_click(move |_, window, cx| {
                    prepare.update(cx, |panel, cx| panel.prepare(window, cx));
                }),
        )
        .content(move |_, _, _| content.clone())
}
