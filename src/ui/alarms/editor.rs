//! Common editor for a chart and the desk. The suggested prices come from a
//! live quote. Once entered they are absolute thresholds, never moving orders.

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement, Render, Styled, Subscription, Task,
    TestSupportExt as _, Window,
    component::{
        Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    alerts::valid_price,
    api,
    app::{App, Topic},
    format,
    market::FeedState,
    model::Instrument,
    ui::{self, chart::model_state::ChartModel, theme::Palette},
};

pub struct Armed(pub String);

pub struct Editor {
    app: App,
    pub instrument: Instrument,
    chart: Option<Entity<ChartModel>>,
    input: Entity<InputState>,
    pub(in crate::ui) last: Option<f64>,
    displayed: Option<f64>,
    /// A surrounding price gauge already shows current and relative prices.
    on_scale: bool,
    problem: Option<crate::alerts::Error>,
    _subscriptions: Vec<Subscription>,
    _quotes: Task<()>,
    _locale: Task<()>,
}

impl EventEmitter<Armed> for Editor {}

fn parse(text: &str) -> Option<f64> {
    format::parse_number(text).filter(|&n| valid_price(n))
}

fn suggest(last: f64, decimals: Option<u8>, pct: i32) -> Option<String> {
    let wanted = last * (100 + pct) as f64 / 100.;
    if !valid_price(wanted) {
        return None;
    }
    let text = format::quote(wanted, decimals).replace(',', "");
    let candidate = parse(&text)?;
    if (pct > 0 && candidate <= last) || (pct < 0 && candidate >= last) {
        return None;
    }
    Some(text)
}

pub fn gap(pct: f64) -> String {
    if pct.abs() >= 1e6 || (0. < pct.abs() && pct.abs() < 0.0001) {
        format!("{pct:+.2e}%")
    } else if pct == 0. || pct.abs() >= 0.01 {
        format::change_signed(pct)
    } else {
        format!("{pct:+.4}%")
    }
}

impl Editor {
    pub fn new(
        app: App,
        instrument: Instrument,
        chart: Option<Entity<ChartModel>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(w, cx).placeholder(t!("chart.alertPrice")));
        let mut subscriptions =
            vec![cx.subscribe_in(&input, w, |this: &mut Self, _, event: &InputEvent, w, cx| {
                match event {
                    InputEvent::Change => {
                        this.problem = None;
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => this.add(w, cx),
                    _ => {}
                }
            })];
        if let Some(chart) = &chart {
            subscriptions.push(cx.observe(chart, |this, _, cx| this.refresh(cx)));
        }
        let quotes = ui::on_change(&app, Topic::Quotes, cx, |this: &mut Self, cx| this.refresh(cx));
        let locale = ui::observe_in(&app, Topic::Locale, w, cx, |this: &mut Self, w, cx| {
            this.input.update(cx, |input, cx| input.set_placeholder(t!("chart.alertPrice"), w, cx));
        });
        let mut editor = Self {
            _locale: locale,
            app,
            instrument,
            chart,
            input,
            last: None,
            displayed: None,
            on_scale: false,
            problem: None,
            _subscriptions: subscriptions,
            _quotes: quotes,
        };
        editor.refresh(cx);
        if let Some(last) = editor.last {
            editor.fill(
                format::threshold(last, editor.instrument.decimals).replace(',', ""),
                w,
                cx,
            );
        }
        editor
    }

    pub(in crate::ui) fn on_scale(mut self) -> Self {
        self.on_scale = true;
        self
    }

    fn live(&self, cx: &gpui_kit::App) -> Option<f64> {
        let chart = self.chart.as_ref()?.read(cx);
        if chart.instrument()?.id() != self.instrument.id() {
            return None;
        }
        let market = chart.market()?;
        (market.feed() == FeedState::Live).then(|| market.price()).flatten()
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let now = api::alert_baseline(&self.app, &self.instrument, self.live(cx));
        if self.last != now {
            if matches!(
                self.problem,
                Some(crate::alerts::Error::NoQuote | crate::alerts::Error::EqualPrice)
            ) {
                self.problem = None;
            }
            self.last = now;
            cx.notify();
        }
    }

    pub(in crate::ui) fn typing(&self, w: &Window, cx: &gpui_kit::App) -> bool {
        self.input.focus_handle(cx).is_focused(w)
    }

    pub(in crate::ui) fn edit(&self, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.input.focus_handle(cx), cx);
    }

    pub(in crate::ui) fn target(&self, cx: &gpui_kit::App) -> Option<f64> {
        parse(self.input.read(cx).value().as_ref())
    }

    pub(in crate::ui) fn exact(&mut self, price: f64, w: &mut Window, cx: &mut Context<Self>) {
        if valid_price(price) {
            let text = format::threshold(price, self.instrument.decimals).replace(',', "");
            if self.input.read(cx).value().as_ref() != text {
                self.fill(text, w, cx);
            }
        }
    }

    pub(in crate::ui) fn suggest_price(
        &mut self,
        price: f64,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if valid_price(price) {
            let value = format::quote(price, self.instrument.decimals).replace(',', "");
            if parse(&value).is_some() && self.input.read(cx).value().as_ref() != value {
                self.fill(value, w, cx);
            }
        }
    }

    fn fill(&mut self, text: String, w: &mut Window, cx: &mut Context<Self>) {
        self.problem = None;
        self.input.update(cx, |input, cx| input.set_value(text, w, cx));
        cx.notify();
    }

    pub(in crate::ui) fn add(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let typed = self.target(cx);
        self.refresh(cx);
        let result = typed.ok_or(crate::alerts::Error::InvalidPrice).and_then(|target| {
            let target = crate::alerts::Target { price: target, displayed: self.displayed };
            api::create_alert(&self.app, self.instrument.clone(), target, self.live(cx))
        });
        match result {
            Ok(alert) => {
                self.fill(String::new(), w, cx);
                cx.emit(Armed(alert.id));
            }
            Err(problem) => {
                self.problem = Some(problem);
                cx.notify();
            }
        }
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let last = self.last;
        self.displayed = last;
        let typed = self.target(cx);
        let decimals = self.instrument.decimals;
        let pct = typed.zip(last).and_then(|(price, base)| format::change_pct(price, base));
        let live = last.map(|value| t!("chart.alertNow", price = format::quote(value, decimals)));
        let hint = match (typed, last) {
            (Some(v), Some(q)) if v > q => Some(t!("chart.alertWhenAbove")),
            (Some(v), Some(q)) if v < q => Some(t!("chart.alertWhenBelow")),
            (_, None) => Some(t!("alerts.noQuote")),
            (Some(_), Some(_)) if self.on_scale => Some(t!("alerts.equalPrice")),
            _ => None,
        };
        let mut buttons = div().flex().gap(px(3.)).items_center().justify_between();
        for (i, bump) in [-5, -2, -1, 1, 2, 5].into_iter().enumerate() {
            let label = format!("{bump:+}%");
            let value = last.and_then(|base| suggest(base, decimals, bump));
            let color = if bump > 0 { p.up } else { p.down };
            buttons = buttons.child(
                Button::new(("alert-offset", i))
                    .ghost()
                    .small()
                    .flex_1()
                    .text_color(color)
                    .bg(color.alpha(0.066))
                    .label(label.clone())
                    .accessibility_label(label)
                    .disabled(value.is_none())
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if let Some(value) = value.clone() {
                            this.fill(value, w, cx);
                        }
                    })),
            );
        }
        ui::tabular(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap_2()
                .text_size(px(12.))
                .text_color(p.muted)
                .when(!self.on_scale, |s| {
                    s.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(live.unwrap_or_else(|| "—".into())),
                            )
                            .child(div().whitespace_nowrap().child(self.instrument.quote.clone())),
                    )
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(p.foreground)
                                .id("alert-price-input")
                                .test_support()
                                .child(Input::new(&self.input).small()),
                        )
                        .child(
                            Button::new("alert-add")
                                .primary()
                                .small()
                                .label(t!("chart.alertAdd"))
                                .accessibility_label(t!("chart.alertAdd"))
                                .disabled(
                                    last.is_none()
                                        || (self.on_scale && (typed.is_none() || last == typed)),
                                )
                                .on_click(cx.listener(|this, _, w, cx| this.add(w, cx))),
                        ),
                )
                .child(buttons)
                .when_some(self.problem.as_ref(), |s, e| {
                    s.child(div().text_color(p.red).whitespace_normal().child(e.to_string()))
                })
                .when(
                    matches!(self.problem, None | Some(crate::alerts::Error::ChangedSide)),
                    |s| {
                        s.when_some(hint, |s, hint| {
                            s.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(div().min_w_0().flex_1().whitespace_normal().child(hint))
                                    .when_some(pct.filter(|_| !self.on_scale), |s, n| {
                                        s.child(
                                            div()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(p.measured(n))
                                                .child(gap(n)),
                                        )
                                    }),
                            )
                        })
                    },
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_separators_cannot_shift_the_threshold() {
        for input in ["0", "-1", "NaN", "1,23", "01,20.0", "2.5,8", "1e999", "3,,256"] {
            assert!(parse(input).is_none(), "{input}");
        }
        assert_eq!(parse(" 10,400.01 "), Some(10400.01));
        assert_eq!(parse("0.00003"), Some(0.00003));
        for n in [0.01, 1.034032, 23450.032, 0.000000000000000001, 1.2e-28] {
            assert_eq!(parse(&format::threshold(n, Some(2))), Some(n));
        }
    }
    #[test]
    fn suggestions_cannot_round_to_the_other_side() {
        assert_eq!(suggest(100., Some(2), -2).as_deref(), Some("98.00"));
        assert!(suggest(0.01, Some(2), -5).is_none());
    }
}
