//! Amounts, valuation basis and the controls for the current view.
//! A change of unit never looks like a price flash.

use super::*;

pub(super) fn day_pct(total: Option<f64>, change: Option<f64>) -> Option<f64> {
    let value = total?;
    format::change_pct(value, value - change?)
}

impl HoldingsView {
    pub(super) fn currencies(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let mut units = div()
            .id("units")
            .role(Role::Group)
            .aria_label(t!("capital.fxHint"))
            .test_support()
            .flex()
            .items_center()
            .gap(px(1.))
            .rounded(px(7.))
            .p(px(2.))
            .bg(p.fill)
            .tooltip(|w, cx| Tooltip::new(t!("capital.fxHint")).build(w, cx));
        for unit in Currency::ALL {
            let selected = self.currency() == unit;
            let enabled = unit == Currency::Usd || self.book.rates.snapshot.is_some();
            let id = SharedString::from(format!("view-{}", unit.code()));
            units = units.child(
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(unit.code())
                    .aria_toggled(selected.into())
                    .aria_disabled(!enabled)
                    .test_support()
                    .h(px(21.))
                    .flex()
                    .items_center()
                    .rounded(px(5.))
                    .px(px(7.))
                    .text_size(px(10.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if selected {
                        p.glow
                    } else if enabled {
                        p.muted
                    } else {
                        p.faint
                    })
                    .when(selected, |s| s.bg(p.glow.alpha(0.125)))
                    .when(enabled, |s| {
                        s.cursor_pointer().hover(move |s| s.bg(p.fill_strong)).on_click(
                            cx.listener(move |this, _, w, cx| {
                                this.unit = (unit != this.app.shared().model().settings.currency)
                                    .then_some(unit);
                                this.refresh(false, cx);
                                w.focus(&this.focus, cx);
                            }),
                        )
                    })
                    .child(unit.code()),
            );
        }
        div().flex().items_center().child(units)
    }

    pub(super) fn hero(
        &mut self,
        h: f32,
        p: Palette,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let compact = h < 265.;
        let width = (self.width * 0.36).clamp(261., 435.);
        let f = &self.book.funds;
        let sums = &self.overview.figures;
        let total = self.amount(f.total);
        let live = if let Some((clock, up)) = self.flash {
            let at = clock.phase(405., w, cx);
            ui::mix_color(if up { p.up } else { p.down }, p.foreground, f64::from(ui::ease_out(at)))
        } else {
            p.foreground
        };
        let header = if f.partial && f.total.is_some() {
            t!("watch.subtotal")
        } else {
            t!("common.holdings.total")
        };
        let movement = f.movement();
        let pct = movement.pct;
        let move_label = if movement.complete || movement.known.is_none() {
            t!("common.holdings.dayPnl")
        } else {
            t!("capital.knownMove")
        };
        let unit = self.currency().code();
        let size = (width / (total.len().max(1) as f32 * 0.61 + 1.9))
            .clamp(16., if compact { 30. } else { 39. });
        let declared = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_1()
            .child(div().text_color(p.muted).text_size(px(12.)).truncate().child(header))
            .child(self.currencies(p, cx));
        let number = ui::tabular(
            div()
                .id("capital-total")
                .role(Role::Label)
                .aria_label(header)
                .aria_value(format!("{total} {unit}"))
                .test_support()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_color(live)
                .child(
                    div()
                        .min_w_0()
                        .text_size(px(size))
                        .line_height(px(size * 1.17))
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .child(total),
                )
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child(unit),
                ),
        );
        let change = self.movement(movement.known);
        let percent = pct.map(format::measured_pct);
        let mark = div()
            .id("price-basis")
            .role(Role::Label)
            .aria_label(move_label)
            .aria_value(format!("{change} {unit} {}", percent.as_deref().unwrap_or_default()))
            .aria_description(t!("capital.moveHint"))
            .test_support()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(11.))
            .tooltip(|w, cx| Tooltip::new(t!("capital.moveHint")).build(w, cx))
            .child(div().text_color(p.muted).whitespace_nowrap().child(move_label))
            .child(Icon::new(IconName::Info).size(px(12.)).text_color(p.faint));
        let moves = ui::tabular(
            div()
                .flex()
                .items_baseline()
                .gap(px(10.))
                .text_color(p.amount(movement.known))
                .child(
                    div()
                        .min_w_0()
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(if compact { 15. } else { 18. }))
                        .truncate()
                        .child(change),
                )
                .children(percent.map(|v| div().text_size(px(13.)).child(v))),
        );
        let metric = |name: &'static str, value: String, ink| {
            ui::tabular(
                div()
                    .id(name)
                    .role(Role::Label)
                    .aria_label(name)
                    .aria_value(value.clone())
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(p.muted)
                            .child(name),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(ink)
                            .text_size(px(12.))
                            .whitespace_nowrap()
                            .child(value),
                    ),
            )
        };
        let figure = if self.sort == Sort::Change {
            metric(
                t!("accounts.positionMove"),
                self.movement(sums.positions_change),
                p.amount(sums.positions_change),
            )
        } else {
            let pnl = if f.positions.is_empty() && !sums.partial_pnl {
                t!("holdings.noPositions").to_owned()
            } else {
                self.movement(sums.positions_pnl)
            };
            metric(
                if sums.partial_pnl { t!("capital.partialPnl") } else { t!("holdings.unrealized") },
                pnl,
                p.amount(sums.positions_pnl),
            )
        };
        let stats = div()
            .flex()
            .flex_col()
            .gap(px(if compact { 3. } else { 7. }))
            .child(metric(
                t!("holdings.crypto"),
                self.amount(f.total.map(|_| sums.risk)),
                p.foreground,
            ))
            .child(metric(
                t!("holdings.stablecoins"),
                self.amount(f.total.map(|_| sums.cash)),
                p.foreground,
            ))
            .child(figure);
        let stats = if let Some(series) = self.highlighted()
            && let Some(share) = self.overview.shares.iter().find(|s| s.series == series)
        {
            let caption = share.name.label().to_owned();
            div()
                .flex()
                .flex_col()
                .gap(px(if compact { 3. } else { 7. }))
                .child(metric(t!("holdings.asset"), caption, series_color(series, p)))
                .child(metric(
                    t!("capital.weight"),
                    summary::weight(share.pct, self.overview.shares.len(), true),
                    p.foreground,
                ))
                .child(metric(t!("capital.nowValue"), self.amount(Some(share.value)), p.foreground))
        } else {
            stats
        };
        let info = div()
            .w(px(width))
            .h_full()
            .pl(px(21.))
            .pr(px(4.))
            .py(px(if compact { 9. } else { 17. }))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(if compact { 3. } else { 7. }))
            .flex_shrink_0()
            .child(declared)
            .child(number)
            .child(mark)
            .child(moves)
            .child(
                div()
                    .my(px(if compact { 3. } else { 8. }))
                    .h(px(1.))
                    .bg(optics::gradient(90., p.input, p.border)),
            )
            .child(stats);
        let chart = self.distribution(h, p, w, cx);
        div().w_full().h(px(h)).flex_shrink_0().flex().gap(px(11.)).child(info).child(chart)
    }

    pub(super) fn status(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let funds = &self.book.funds;
        let valuation = &funds.valuation;
        let mut exchange = if self.book.requested != self.currency() {
            t!("capital.fxMissing", currency = self.book.requested.code())
        } else if let Some(date) = valuation.date.as_ref() {
            let basis = if valuation.error.is_some() {
                format!("{} · {date}", t!("capital.fxOld"))
            } else {
                t!("capital.fxDate", date = date)
            };
            format!(
                "{basis}  ·  1 USD = {} {}",
                format::amount(valuation.rate),
                self.currency().code()
            )
        } else {
            t!("capital.fxUnit").to_owned()
        };
        if self.unit.is_some() {
            exchange = format!("{}  ·  {exchange}", t!("capital.mode"));
        }
        let mut notes = Vec::new();
        if let Some(note) = &self.book.note {
            notes.push(note.clone());
        }
        if self.overview.unpriced > 0 {
            notes.push(t!("capital.unpriced", count = self.overview.unpriced));
        }
        if notes.is_empty()
            && let Some(t) = funds.accounts.iter().filter_map(|a| a.updated).min_by(f64::total_cmp)
        {
            notes.push(t!(
                "capital.brokerTime",
                time = ui::chart::labels::candle_label(t / 1000., 1, 0)
            ));
        }
        let review = self.inspected.is_none() && self.overview.unpriced > 0;
        let amber = self.book.note.is_some();
        let state = notes.join("  ·  ");
        let fx_warning = valuation.error.is_some() || self.book.requested != self.currency();
        let extra = valuation.error.as_deref().unwrap_or("");
        let prompt = if review { t!("capital.review") } else { "" };
        let tip = format!(
            "{state} {prompt}\n{exchange} {extra}\n{}\n{}",
            t!("capital.equityHint"),
            t!("capital.moveHint")
        );
        div()
            .id("capital-basis")
            .role(if review { Role::Button } else { Role::Label })
            .aria_label(if review {
                if self.pending { t!("capital.all") } else { t!("capital.review") }
            } else {
                t!("capital.status")
            })
            .aria_value(format!("{state} {exchange} {extra}"))
            .aria_description(t!("capital.equityHint"))
            .test_support()
            .when(review, |s| {
                s.cursor_pointer().hover(move |s| s.bg(p.fill)).on_click(cx.listener(
                    |this, _, w, cx| {
                        this.pending = !this.pending;
                        this.tab = Tab::Assets;
                        this.hover = None;
                        this.scroll = UniformListScrollHandle::new();
                        this.rebuild();
                        w.focus(&this.focus, cx);
                        cx.notify();
                    },
                ))
            })
            .flex()
            .items_center()
            .gap_2()
            .px_5()
            .h(px(36.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(p.border)
            .text_size(px(11.))
            .text_color(p.muted)
            .tooltip(move |w, cx| Tooltip::new(tip.trim().to_string()).build(w, cx))
            .child(Icon::new(IconName::Info).size(px(12.)).text_color(if amber {
                p.amber
            } else {
                p.muted
            }))
            .child(
                div().flex_1().min_w_0().truncate().when(amber, |s| s.text_color(p.amber)).child(
                    if self.pending && review {
                        t!("capital.all").to_owned()
                    } else if state.is_empty() {
                        t!("capital.status").into()
                    } else if review {
                        format!("{state}  ›")
                    } else {
                        state
                    },
                ),
            )
            .child(ui::tabular(
                div()
                    .whitespace_nowrap()
                    .when(fx_warning, |s| s.text_color(p.amber))
                    .child(exchange),
            ))
    }
}
