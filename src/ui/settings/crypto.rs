//! Exchange used for cryptocurrency quotes.

use super::parts;
use crate::{
    api,
    app::{App, Topic},
    market::ProviderId,
    ui::{self, theme::Palette},
};
use gpui_kit::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled,
    Subscription, Task, Window,
    component::{
        IndexPath,
        select::{Select, SelectEvent, SelectItem, SelectState},
    },
    div, px,
};

#[derive(Clone)]
struct ExchangeChoice(ProviderId);

impl SelectItem for ExchangeChoice {
    type Value = ProviderId;

    fn title(&self) -> SharedString {
        self.0.name().into()
    }

    fn value(&self) -> &ProviderId {
        &self.0
    }
}

pub struct ExchangeRow {
    app: App,
    select: Entity<SelectState<Vec<ExchangeChoice>>>,
    error: Option<String>,
    _observers: Vec<Task<()>>,
    _subscription: Subscription,
}

impl ExchangeRow {
    pub fn new(app: App, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let exchange = api::get_settings(&app).exchange;
        let selected = ProviderId::EXCHANGES.iter().position(|id| *id == exchange);
        let select = cx.new(|cx| {
            SelectState::new(
                ProviderId::EXCHANGES.into_iter().map(ExchangeChoice).collect(),
                selected.map(IndexPath::new),
                window,
                cx,
            )
        });
        let subscription = cx.subscribe_in(
            &select,
            window,
            |this, _, event: &SelectEvent<Vec<ExchangeChoice>>, window, cx| {
                if let SelectEvent::Confirm(Some(exchange)) = event {
                    this.error = parts::update_settings(&this.app, |settings| {
                        settings.switch_exchange(*exchange)
                    })
                    .err();
                    this.sync(window, cx);
                    cx.notify();
                }
            },
        );
        let observers = vec![
            ui::observe_in(&app, Topic::Settings, window, cx, Self::sync),
            ui::observe(&app, Topic::Locale, cx, |_, _| {}),
        ];
        Self { app, select, error: None, _observers: observers, _subscription: subscription }
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let exchange = api::get_settings(&self.app).exchange;
        if self.select.read(cx).selected_value() != Some(&exchange) {
            self.select.update(cx, |select, cx| select.set_selected_value(&exchange, window, cx));
        }
    }
}

impl Render for ExchangeRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let label = t!("settings.crypto.exchange");
        let p = Palette::current(&self.app, cx);
        let settings = api::get_settings(&self.app);
        let lists = div().flex().px_3().pb_2().gap(px(16.)).text_size(px(11.)).children(
            ProviderId::EXCHANGES.map(|id| {
                let selected = id == settings.exchange;
                let ink = if selected { p.glow } else { p.muted };
                let n = settings.pair_count(id);
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(ink)
                    .child(div().size(px(5.)).rounded_full().bg(if selected {
                        p.glow
                    } else {
                        p.input
                    }))
                    .child(id.name())
                    .child(ui::tabular(div().child(n.to_string())))
            }),
        );
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                parts::group(&self.app, cx)
                    .child(parts::picker_row(
                        label,
                        Select::new(&self.select)
                            .id("exchange-select")
                            .accessibility_label(label)
                            .w(px(170.)),
                    ))
                    .child(lists)
                    .children(self.error.as_ref().map(|error| {
                        div().px_3().pb_2().child(parts::problem("exchange-error", error.clone()))
                    })),
            )
            .child(div().px_1().text_xs().text_color(p.muted).child(t!("settings.crypto.footnote")))
    }
}
