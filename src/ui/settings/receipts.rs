//! A receipt is local evidence. It reports what reached this client, and
//! never infers a trading session or a fresh NAV from the network state.
use super::*;
use crate::{app::Topic, market::ProviderId, model::Status};
use gpui_kit::{
    Div, Hsla, StatefulInteractiveElement as _, TestSupportExt as _, component::tooltip::Tooltip,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Quotes,
    Accounts,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Received,
    Cached,
    Waiting,
}

impl State {
    fn account(account: &crate::portfolio::Account) -> Self {
        match &account.holdings {
            None => Self::Waiting,
            Some(h) if account.error.is_some() || h.receipts.iter().any(|r| r.issue.is_some()) => {
                Self::Cached
            }
            _ => Self::Received,
        }
    }

    fn ink(self, p: Palette) -> Hsla {
        match self {
            Self::Received => p.glow,
            Self::Cached => p.brass,
            Self::Waiting => p.muted,
        }
    }
}

struct Record {
    title: String,
    source: &'static str,
    status: String,
    time: Option<f64>,
    state: State,
}

struct Reading {
    records: Vec<Record>,
}

impl Reading {
    fn snapshot(app: &App, kind: Kind) -> Self {
        let m = app.shared().model();
        let records = match kind {
            Kind::Quotes => m
                .settings
                .watchlist
                .iter()
                .map(|item| {
                    let key = item.id();
                    let feed = m.feeds.get(&item.provider);
                    let quote = m.quotes.get(&key);
                    let state = if m.current_quote(item, &key).is_some() {
                        State::Received
                    } else if quote.is_some() {
                        State::Cached
                    } else {
                        State::Waiting
                    };
                    let mut status = if item.provider == ProviderId::Ths && !m.settings.ths_enabled
                    {
                        Status::NoCredentials.caption(item.provider.name())
                    } else {
                        feed.map(|f| f.status_for(&key).caption(item.provider.name()))
                            .unwrap_or_default()
                    };
                    if status.is_empty() {
                        status = match state {
                            State::Received => t!("settings.synced"),
                            State::Waiting => t!("watch.waiting"),
                            State::Cached => t!("watch.old"),
                        }
                        .into();
                    }
                    Record {
                        title: item.pair_label(),
                        source: item.provider.name(),
                        status,
                        time: quote.map(|q| q.time.received),
                        state,
                    }
                })
                .collect(),
            Kind::Accounts => m
                .accounts
                .values()
                .map(|account| {
                    let state = State::account(account);
                    let status = account
                        .error
                        .clone()
                        .or_else(|| {
                            crate::portfolio::Receipt::issues(&account.holdings.as_ref()?.receipts)
                        })
                        .unwrap_or_else(|| {
                            if state == State::Received {
                                t!("settings.synced").into()
                            } else {
                                t!("common.holdings.reading").into()
                            }
                        });
                    Record {
                        title: account.exchange.name().to_owned(),
                        source: "",
                        time: account.updated,
                        status,
                        state,
                    }
                })
                .collect(),
        };
        Self { records }
    }
}

pub(super) struct Receipts {
    app: App,
    open: bool,
    kind: Kind,
    reading: Reading,
    _observers: Vec<Task<()>>,
}

impl Receipts {
    pub fn new(app: App, kind: Kind, cx: &mut Context<Self>) -> Self {
        let topic = if kind == Kind::Accounts { Topic::Portfolio } else { Topic::Quotes };
        let observers = [topic, Topic::Settings, Topic::Locale]
            .into_iter()
            .map(|t| {
                ui::on_change(&app, t, cx, move |this: &mut Self, cx| {
                    if !this.open && matches!(t, Topic::Quotes | Topic::Portfolio) {
                        let model = this.app.shared().model();
                        let rows = &this.reading.records;
                        let changed = match this.kind {
                            Kind::Quotes => {
                                model.settings.watchlist.len() != rows.len()
                                    || model.settings.watchlist.iter().zip(rows).any(|(i, r)| {
                                        let id = i.id();
                                        let active = model.current_quote(i, &id).is_some();
                                        active != (r.state == State::Received)
                                            || (model.quotes.contains_key(&id)
                                                != (r.state != State::Waiting))
                                    })
                            }
                            Kind::Accounts => {
                                model.accounts.len() != rows.len()
                                    || model
                                        .accounts
                                        .values()
                                        .zip(rows)
                                        .any(|(a, r)| State::account(a) != r.state)
                            }
                        };
                        if !changed {
                            return;
                        }
                    }
                    this.reading = Reading::snapshot(&this.app, this.kind);
                    cx.notify();
                })
            })
            .collect();
        Self {
            reading: Reading::snapshot(&app, kind),
            open: false,
            app,
            kind,
            _observers: observers,
        }
    }

    fn details(&self, p: Palette) -> Div {
        let rows = self.reading.records.iter().map(|r| {
            let title = if r.source.is_empty() {
                r.title.clone()
            } else {
                format!("{}    ·    {}", r.title, r.source)
            };
            let stamp = r
                .time
                .filter(|t| t.is_finite() && *t > 0.)
                .map(|time| ui::chart::labels::candle_label(time / 1000., 1, 0))
                .unwrap_or_else(|| t!("settings.notReceived").to_owned());
            div()
                .flex()
                .flex_col()
                .border_t_1()
                .border_color(p.border)
                .py(px(7.))
                .gap(px(3.))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .items_center()
                        .text_size(px(12.))
                        .child(div().size(px(6.)).flex_shrink_0().rounded_full().bg(r.state.ink(p)))
                        .child(div().flex_1().min_w_0().truncate().child(title))
                        .child(ui::tabular(
                            div().text_color(p.muted).whitespace_nowrap().child(stamp),
                        )),
                )
                .child(
                    div()
                        .ml(px(14.))
                        .text_color(if r.state == State::Received { p.muted } else { p.brass })
                        .text_size(px(11.))
                        .whitespace_normal()
                        .child(r.status.clone()),
                )
        });
        div()
            .flex()
            .flex_col()
            .px(px(12.))
            .pb_1()
            .child(
                div()
                    .text_color(p.muted)
                    .text_size(px(11.))
                    .pb_2()
                    .text_right()
                    .child(t!("settings.received")),
            )
            .children(rows)
    }
}

impl Render for Receipts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let states: Vec<_> = self.reading.records.iter().map(|r| r.state).collect();
        let all = states.len();
        let n = states.iter().filter(|&&s| s == State::Received).count();
        if all == 0 {
            return div().h(px(0.));
        }
        let title = if self.kind == Kind::Accounts {
            t!("settings.sourceAccount")
        } else {
            t!("settings.sourceWatch")
        };
        let field = optics::plate(move |g, _| {
            let cell = (g.w / all as f32).min(24.);
            let mid = g.h * 0.5;
            let length = cell * all as f32;
            for (i, state) in states.into_iter().enumerate() {
                let x = (g.w - length) * 0.5 + cell * (i as f32 + 0.5);
                let on = state != State::Waiting;
                let ink = state.ink(p);
                let w = (cell * 0.58).min(12.);
                g.fill(x - w * 0.5, mid - 5., w, 10., ink.alpha(0.11));
                for sign in [-1., 1.] {
                    g.fill(x - w * 0.5, mid + sign * 5., w, 1., ink.opacity(0.74));
                }
                if on {
                    g.bloom((x, mid), 7., ink.alpha(0.27));
                    g.fill(x - 0.85, mid - 7., 1.7, 14., ink.opacity(0.85));
                    g.fill(x - w * 0.5, mid, w, 1., ink);
                }
            }
        })
        .flex_1()
        .h(px(25.));
        let heading = div()
            .id("source-details")
            .test_support()
            .flex()
            .items_center()
            .gap_3()
            .px(px(12.))
            .h(px(39.))
            .cursor_pointer()
            .rounded(px(9.))
            .hover(move |s| s.bg(p.fill))
            .tooltip(|w, cx| Tooltip::new(t!("settings.statusTip")).build(w, cx))
            .child(div().text_size(px(12.)).font_medium().whitespace_nowrap().child(title))
            .child(field)
            .child(ui::tabular(
                div()
                    .text_size(px(12.))
                    .text_color(if n == all { p.glow } else { p.brass })
                    .child(t!("settings.available", n = n, all = all)),
            ))
            .child(
                Icon::new(if self.open { IconName::ChevronDown } else { IconName::ChevronRight })
                    .size(px(13.))
                    .text_color(p.faint),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.open = !this.open;
                if this.open {
                    this.reading = Reading::snapshot(&this.app, this.kind);
                }
                cx.notify();
            }));
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .rounded(px(9.))
            .bg(p.plot.opacity(0.78))
            .border_1()
            .border_color(p.border)
            .child(heading)
            .when(self.open, |v| v.child(self.details(p)))
    }
}
