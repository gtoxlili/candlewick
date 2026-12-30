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
        popover::Popover,
        scroll::ScrollableElement as _,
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
    ui::{self, alarms::editor::Editor, theme::Palette},
};

pub struct AlertsPanel {
    app: App,
    model: Entity<ChartModel>,
    editor: Option<Entity<Editor>>,
    load_error: Option<String>,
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
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![cx.observe(&model, |this, model, cx| {
            let id = model.read(cx).instrument().map(|instrument| instrument.id());
            if id != this.shown {
                this.editor = None;
                this.reload(cx);
                cx.notify();
            }
        })];
        let observers = vec![ui::observe(&app, Topic::Alerts, cx, |this, cx| this.reload(cx))];
        let mut panel = Self {
            app,
            model,
            editor: None,
            load_error: None,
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
        let result = id.as_ref().map(|id| api::get_instrument_alerts(&self.app, id)).transpose();
        let alerts = match result {
            Ok(rows) => {
                self.load_error = None;
                rows.unwrap_or_default()
            }
            Err(e) => {
                self.load_error = Some(e.to_string());
                Vec::new()
            }
        };
        self.shown = id;
        if alerts != self.alerts {
            self.alerts = alerts;
            cx.notify();
        }
    }

    /// Whether an alert of the instrument still waits for its price.
    pub fn marks(&self) -> Vec<(f64, Direction)> {
        let mut targets: Vec<_> = self
            .alerts
            .iter()
            .filter(|a| a.triggered.is_none())
            .map(|a| (a.target, a.direction))
            .collect();
        targets.sort_by(|a, b| b.0.total_cmp(&a.0));
        targets
    }

    pub fn aim(&mut self, price: f64, w: &mut Window, cx: &mut Context<Self>) {
        self.open(true, w, cx);
        if let Some(editor) = self.editor.as_ref() {
            editor.update(cx, |e, cx| e.suggest_price(price, w, cx));
        }
    }

    pub fn armed(&self) -> bool {
        self.alerts.iter().any(|alert| alert.triggered.is_none())
    }

    /// The chart's own price, while its stream is live.
    fn live(&self, cx: &gpui_kit::App) -> Option<f64> {
        let market = self.model.read(cx).market()?;
        (market.feed() == crate::market::FeedState::Live).then(|| market.price()).flatten()
    }

    fn open(&mut self, visible: bool, window: &mut Window, cx: &mut Context<Self>) {
        if visible == self.editor.is_some() {
            return;
        }
        self.problem = None;
        self.editor = None;
        if visible {
            self.reload(cx);
            let item = self.model.read(cx).instrument().cloned();
            self.editor = item.map(|item| {
                cx.new(|cx| {
                    Editor::new(self.app.clone(), item, Some(self.model.clone()), window, cx)
                })
            });
        }
        cx.notify();
    }

    fn row(&self, alert: &Alert, palette: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let decimals = alert.instrument.decimals;
        let (arrow, color) = match alert.direction {
            Direction::Above => ("↑", palette.up),
            Direction::Below => ("↓", palette.down),
        };
        let detail = match &alert.triggered {
            Some(trigger) => t!(
                "chart.alertFired",
                time = super::labels::candle_label(trigger.fired_at / 1000., 1, 0),
                price = format::quote(trigger.price, decimals)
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
                            .truncate()
                            .child(format::threshold(alert.target, decimals)),
                    ))
                    .child(
                        div().text_xs().text_color(palette.muted).whitespace_normal().child(detail),
                    ),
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
        let mut rows = Vec::with_capacity(self.alerts.len());
        for alert in &self.alerts {
            rows.push(self.row(alert, palette, cx).into_any_element());
        }
        div()
            .w(px(322.))
            .flex()
            .flex_col()
            .gap_2()
            .text_size(px(13.))
            .text_color(palette.foreground)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(t!("chart.alerts")))
                    .child(Icon::new(IconName::Bell).size(px(15.)).text_color(palette.brass)),
            )
            .children(self.editor.clone())
            .children(self.load_error.clone().map(|note| {
                div().text_xs().text_color(palette.red).whitespace_normal().child(note)
            }))
            .children(self.problem.clone().map(|note| {
                div().text_xs().text_color(palette.red).whitespace_normal().child(note)
            }))
            .when(!rows.is_empty(), |panel| {
                panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .pt_1()
                        .max_h(px(170.))
                        .overflow_y_scrollbar()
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
pub struct Bell(pub Entity<AlertsPanel>);

impl Bell {
    pub fn new(panel: Entity<AlertsPanel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&panel, |_, _, cx| cx.notify()).detach();
        Self(panel)
    }
}
impl Render for Bell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = &self.0;
        let palette = Palette::current(&panel.read(cx).app, cx);
        let armed = panel.read(cx).armed();
        let content = panel.clone();
        let prepare = panel.clone();
        Popover::new("chart-alerts")
            .open(panel.read(cx).editor.is_some())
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
                    ),
            )
            .on_open_change(move |visible, window, cx| {
                prepare.update(cx, |panel, cx| panel.open(*visible, window, cx));
            })
            .content(move |_, _, _| content.clone())
    }
}
