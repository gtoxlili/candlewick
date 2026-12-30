//! An unsaved preview in the quote unit, even when the workspace uses a
//! different currency. Only established quotes can supply the right rail.

use super::*;
use crate::{
    format,
    model::Quote,
    ui::{
        optics::{self, Align},
        watch,
    },
};

#[derive(Clone, Copy)]
pub(super) struct Print {
    price: f64,
    source: Option<f64>,
    received: f64,
    intraday: bool,
    epoch: crate::model::AccountEpoch,
}

impl Print {
    pub(super) fn from_chart(
        app: &App,
        item: &Instrument,
        model: &ui::chart::model_state::ChartModel,
    ) -> Option<Self> {
        let market = model.market()?;
        if market.feed() != crate::market::FeedState::Live
            || app.shared().model().current_quote(item, &item.id()).is_some()
        {
            return None;
        }
        let control = app.shared().control.borrow();
        let access = control.access(item.provider);
        if !access.enabled || control.paused != 0 || model.access().is_some_and(|a| a != access) {
            return None;
        }
        let stats = market.stats()?;
        crate::alerts::valid_price(stats.last).then(|| Self {
            price: stats.last,
            source: stats.source_time,
            received: market.received().unwrap_or_default(),
            intraday: stats.intraday,
            epoch: control.chart_epoch(item.provider),
        })
    }
    pub(super) fn eligible(self, app: &App, item: &Instrument) -> bool {
        let control = app.shared().control.borrow();
        control.paused == 0
            && control.enabled(item.provider)
            && control.chart_epoch(item.provider) == self.epoch
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Figures {
    cost: Option<f64>,
    value: Option<f64>,
    pnl: Option<f64>,
    pub(super) invalid: bool,
}

impl Figures {
    fn read(amount: &str, unit_cost: &str, price: Option<f64>) -> Self {
        let quantity = format::parse_number(amount).filter(|&n| n > 0.);
        let unit = format::parse_number(unit_cost).filter(|&n| n >= 0.);
        let product =
            |n: Option<f64>| quantity.zip(n).map(|(a, b)| a * b).filter(|n| n.is_finite());
        let cost = product(unit);
        Self {
            cost,
            value: product(price),
            pnl: product(price.zip(unit).map(|(a, b)| a - b)),
            invalid: (!amount.trim().is_empty() && quantity.is_none())
                || (!unit_cost.trim().is_empty() && unit.is_none())
                || (unit.is_some() && quantity.is_some() && cost.is_none()),
        }
    }
}

fn formatted(n: Option<f64>, signed: bool) -> String {
    let Some(n) = n else { return "—".into() };
    if signed { format::measured_delta(n, 2) } else { format::measured_value(n, 2) }
}

impl RegistrationForm {
    pub(super) fn quote(app: &App, item: &Instrument) -> Option<Quote> {
        let model = app.shared().model();
        let control = app.shared().control.borrow();
        if control.paused != 0 || !control.enabled(item.provider) {
            return None;
        }
        model.current_quote(item, &item.id())
    }
    fn chart_print(&self) -> Option<Print> {
        let from = self.origin.as_ref()?;
        from.print.filter(|q| q.eligible(&self.app, &from.instrument))
    }

    fn price(&self) -> Option<f64> {
        self.current.map(|q| q.last).or_else(|| self.chart_print().map(|f| f.price))
    }

    pub(super) fn figures(&self, cx: &gpui_kit::App) -> Figures {
        Figures::read(
            &self.inputs[1].read(cx).value(),
            &self.inputs[2].read(cx).value(),
            self.price(),
        )
    }

    pub(super) fn receipt(
        &self,
        item: &Instrument,
        figures: Figures,
        p: Palette,
    ) -> impl IntoElement + use<> {
        let caption = if let Some(q) = self.current {
            watch::quote_stamp(item, q)
        } else if let Some(q) = self.chart_print() {
            format!(
                "{}  ·  {}",
                t!("holdings.manual.chartPrice"),
                watch::price_stamp(item, q.source, q.received, q.intraday)
            )
        } else if self.editing.is_some() {
            t!("holdings.manual.noQuote").into()
        } else {
            t!("capital.quoteLater").into()
        };
        let price =
            self.price().map(|q| format::measured_value(q, format::decimals(q, item.decimals)));
        let measure = |name: &'static str, text: String, ink| {
            let full = text.clone();
            div()
                .id(name)
                .role(gpui_kit::Role::Label)
                .aria_label(name)
                .aria_value(full.clone())
                .tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(format!("{name}   {full}"))
                        .build(w, cx)
                })
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .max_w(px(87.))
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .truncate()
                        .child(name),
                )
                .child(optics::numeric_line(text, ink, 13., Align::End).flex_1().min_w_0())
        };
        let ink = p.amount(figures.pnl);
        let band = optics::plate(move |g, cx| {
            let origin = 10.;
            let length = g.w - 5. - origin;
            let max = figures.value.into_iter().chain(figures.cost).fold(0.0, f64::max);
            let line =
                |g: &mut optics::Plate, y: f32, value: Option<f64>, color: gpui_kit::Hsla| {
                    g.fill(origin, y - 0.4, length, 0.8, p.input);
                    let Some(value) = value else { return };
                    let size = if max <= 0. { 0. } else { (value / max) as f32 * length };
                    let x = origin + size;
                    g.fill(
                        origin,
                        y - 2.,
                        size,
                        4.,
                        optics::gradient(90., color.alpha(0.09), color.alpha(0.46)),
                    );
                    g.fill(origin, y - 0.5, size, 1., color);
                    g.bloom((x, y), 6., color.opacity(0.53));
                    g.dot((x, y), 2., color);
                };
            for n in 0..=32 {
                let x = (n as f32 / 32.) * length + origin;
                let h = if n % 8 == 0 {
                    7.
                } else if n % 4 == 0 {
                    4.
                } else {
                    2.
                };
                g.fill(x, 12. - h * 0.5, 0.7, h, if n % 8 == 0 { p.faint } else { p.input });
            }
            line(g, 4., figures.cost, p.brass);
            line(g, 20., figures.value, p.glow);
            if let (Some(a), Some(b)) = (figures.cost, figures.value)
                && max > 0.
            {
                let x = |n: f64| origin + (n / max) as f32 * length;
                g.stroke([(x(a), 4.), (x(b), 20.)], 0.7, p.muted.opacity(0.74));
            }
            g.label((3.5, 12.), "0", 10., p.muted, Align::Center, cx);
        })
        .w_full()
        .h(px(25.));
        div()
            .flex()
            .flex_col()
            .gap(px(7.))
            .w(px(202.))
            .flex_shrink_0()
            .relative()
            .rounded(px(10.))
            .overflow_hidden()
            .bg(p.plot.opacity(0.89))
            .p(px(13.))
            .child(optics::ground(p, (0.84, 0.)).absolute().inset_0())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(optics::emblem(crate::ui::prism::identity(item), p, 21.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .child(t!("capital.checkAmount", currency = item.quote.clone())),
                    ),
            )
            .child(measure(t!("capital.totalCost"), formatted(figures.cost, false), p.brass))
            .child(band)
            .child(measure(t!("capital.nowValue"), formatted(figures.value, false), p.glow))
            .child(measure(t!("capital.pnl"), formatted(figures.pnl, true), ink))
            .child(div().h(px(1.)).bg(p.border))
            .children(price.map(|price| {
                measure(
                    if item.metadata().asset_class == crate::market::AssetClass::Fund {
                        t!("capital.nav")
                    } else {
                        t!("capital.unitPrice")
                    },
                    price,
                    p.foreground,
                )
            }))
            .child(div().text_size(px(11.)).whitespace_normal().text_color(p.muted).child(caption))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optional_price_cost_and_real_zero_are_independent() {
        let draft = Figures::read("1,000", "2.5", Some(3.));
        assert_eq!(
            draft,
            Figures { cost: Some(2500.), value: Some(3000.), pnl: Some(500.), invalid: false }
        );
        let loss = Figures::read("7.5", "4", Some(2.));
        assert_eq!(loss.pnl, Some(-15.));
        assert_eq!(Figures::read("7.5", "", Some(2.)).pnl, None);
        assert_eq!(Figures::read("7.5", "0", Some(2.)).pnl, Some(15.));
        assert_eq!(Figures::read("7.5", "0", None).value, None);
        assert!(Figures::read("7,5", "100", None).invalid);
        assert!(Figures::read("1e150", "1e201", None).invalid);
        assert!(!Figures::read("", "", None).invalid);
    }
}
