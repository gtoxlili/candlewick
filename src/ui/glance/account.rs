//! The privacy boundary for the system bar balance.
use super::*;

pub(super) struct Balance {
    pub(super) book: wallet::Summary,
    pub(super) amount: String,
    pub(super) pct: Option<f64>,
    pub(super) caption: String,
    pub(super) difference: Option<(u64, f64, bool)>,
    pub(super) problem: Option<String>,
}

/// Hidden and absent states own no financial snapshot. Only the
/// gesture that started a temporary reveal can release it.
pub(super) enum Account {
    Empty,
    Covered,
    Open(Box<Balance>),
    Peek(Peek, Box<Balance>),
}

impl Account {
    pub(super) fn present(&self) -> bool {
        !matches!(self, Self::Empty)
    }
    pub(super) fn covered(&self) -> bool {
        matches!(self, Self::Covered | Self::Peek(..))
    }
    pub(super) fn peek(&self) -> Option<Peek> {
        if let Self::Peek(by, _) = self { Some(*by) } else { None }
    }
    pub(super) fn shown(&self) -> Option<&Balance> {
        match self {
            Self::Peek(_, data) | Self::Open(data) => Some(data),
            _ => None,
        }
    }

    pub(super) fn read(app: &App, by: Option<Peek>) -> Self {
        let model = app.shared().model();
        if !model.has_holdings() && model.manual.error.is_none() {
            return Self::Empty;
        }
        let peek = if model.settings.cover_balances {
            let Some(by) = by else { return Self::Covered };
            Some(by)
        } else {
            None
        };
        let value = model.portfolio();
        let currency = value.valuation.currency;
        let indicator = bar::Indicator::portfolio(&model, &value);
        let data = Box::new(Balance {
            caption: if value.partial && value.total.is_some() {
                t!("watch.subtotal")
            } else {
                t!("common.holdings.total")
            }
            .to_owned(),
            amount: value.total.map_or_else(
                || "—".into(),
                |amount| {
                    format!(
                        "{} {}",
                        format::measured_value(amount, currency.decimals()),
                        currency.code()
                    )
                },
            ),
            pct: value.movement().pct,
            difference: model
                .valuations
                .difference(&value)
                .filter(|(at, _, _)| *at <= crate::portfolio::now_ms() as u64),
            problem: indicator.note,
            book: wallet::Summary::new(value, model.settings.hide_below_usd),
        });
        match peek {
            Some(by) => Self::Peek(by, data),
            None => Self::Open(data),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Peek {
    Keyboard,
    Mouse,
}

impl Peek {
    /// The temporary view is read-only. Replace its navigation buttons
    /// with a sight aperture and the physical control holding it open.
    pub(super) fn header(self, p: Palette) -> Div {
        div()
            .h(px(layout::HEADER))
            .flex_shrink_0()
            .px(px(INSET))
            .flex()
            .gap_2()
            .items_center()
            .child(optics::mark(23., p))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(crate::app::NAME))
            .child(
                optics::plate(move |g, _| {
                    let y = g.h * 0.5;
                    let half = g.w * 0.5;
                    for sign in [-1., 1.] {
                        let inner = half + 12. * sign;
                        let outer = half + half * sign;
                        g.fill(inner.min(outer), y - 0.42, (half - 12.).max(0.), 0.84, p.input);
                        for k in 0..4 {
                            let x = inner + sign * (3. * k as f32);
                            g.stroke(
                                [(x, y - 3.), (x + sign * 2., y + 3.)],
                                0.85,
                                p.glow.opacity(0.8 - 0.16 * k as f32),
                            );
                        }
                        g.stroke(
                            (0..=16).map(|i| {
                                let u = i as f32 / 8. - 1.;
                                (half + u * 8.5, y + sign * 4.7 * (1. - u * u))
                            }),
                            0.9,
                            p.glow.opacity(0.81),
                        );
                    }
                    g.dot((half, y), 2.6, p.glow);
                    g.dot((half, y), 1.24, p.background);
                })
                .flex_1()
                .min_w_0()
                .h(px(18.))
                .overflow_hidden(),
            )
            .child(div().text_color(p.muted).text_size(px(12.)).child(t!("map.peek")))
            .child(match self {
                Self::Keyboard => div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .px(px(6.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(p.glow.opacity(0.65))
                    .bg(p.glow.opacity(0.13))
                    .text_color(p.glow)
                    .child("V"),
                Self::Mouse => div().child(
                    optics::plate(move |g, _| {
                        g.stroke([(1., 1.), (4., 14.), (6., 8.), (12., 6.), (1., 1.)], 1.1, p.glow);
                        g.dot((12., 13.), 1.4, p.glow);
                    })
                    .size(px(15.)),
                ),
            })
    }
}

impl Glance {
    pub(super) fn reveal(&mut self, by: Peek, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.account, Account::Covered) {
            self.account = Account::read(&self.app, Some(by));
            w.focus(&self.focus, cx);
            cx.notify();
        }
    }

    pub(super) fn cover(&mut self, by: Peek, cx: &mut Context<Self>) {
        if self.account.peek() == Some(by) {
            self.account = Account::Covered;
            cx.notify();
        }
    }

    pub(super) fn shield(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("quick-shield")
            .role(Role::Label)
            .aria_label(t!("watch.shielded"))
            .aria_description(t!("watch.peek"))
            .aria_keyshortcuts("V")
            .test_support()
            .flex_shrink_0()
            .mx_2()
            .h(px(49.))
            .px(px(INSET - 7.))
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(12.))
            .rounded(px(8.))
            .cursor_pointer()
            .bg(p.fill)
            .hover(move |s| s.bg(p.fill_strong))
            .child(Icon::new(IconName::EyeOff).size(px(16.)).text_color(p.glow))
            .child(t!("workspace.holdings"))
            .child(div().flex_1().child("••••"))
            .child(div().text_color(p.muted).child(t!("watch.peek")))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    this.reveal(Peek::Mouse, w, cx);
                    cx.stop_propagation();
                }),
            )
            .into_any_element()
    }

    pub(super) fn balance_row(
        &self,
        balance: &Balance,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id("quick-holdings")
            .role(Role::Button)
            .aria_label(balance.caption.clone())
            .aria_value(balance.amount.clone())
            .when_some(balance.problem.clone(), |s, note| s.aria_description(note))
            .aria_keyshortcuts("P")
            .test_support()
            .flex_shrink_0()
            .h(px(49.))
            .mx_2()
            .px(px(INSET - 7.))
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(13.))
            .rounded(px(8.))
            .cursor_pointer()
            .bg(p.fill)
            .hover(move |s| s.bg(p.fill_strong))
            .child(
                Icon::new(IconName::Wallet)
                    .size(px(16.))
                    .text_color(if balance.problem.is_some() { p.amber } else { p.glow }),
            )
            .child(
                div().flex_1().min_w_0().flex().flex_col().child(balance.caption.clone()).children(
                    balance.problem.as_ref().map(|s| {
                        div().text_size(px(10.)).text_color(p.amber).truncate().child(s.clone())
                    }),
                ),
            )
            .child(div().w(px(155.)).font_weight(FontWeight::MEDIUM).child(optics::numeric_line(
                balance.amount.clone(),
                p.foreground,
                13.,
                optics::Align::End,
            )))
            .children(balance.pct.map(|n| {
                ui::tabular(div().text_color(p.measured(n)).child(format::measured_pct(n)))
            }))
            .child(Icon::new(IconName::ChevronRight).size(px(13.)).text_color(p.faint))
            .on_click(cx.listener(|this, e: &ClickEvent, w, cx| {
                if e.modifiers().secondary(cx) {
                    this.open(Route::Portfolio, true, w)
                } else {
                    this.toggle_wallet(w, cx)
                }
            }))
            .into_any_element()
    }
}
