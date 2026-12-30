//! A single quote already occupies the instrument above. Use the extra
//! line for genuine starting prices, or for jumps into closed periods.
use super::*;
use crate::tape::Sample;
use gpui_kit::component::tooltip::Tooltip;

#[derive(Clone, Copy)]
pub(super) struct Start {
    sample: Sample,
    seconds: u64,
    change: f64,
}

fn starts(data: &[Sample]) -> Vec<Start> {
    let Some(end) = data.last() else { return Vec::new() };
    [1, 5, 15, 30]
        .into_iter()
        .filter_map(|minutes| {
            let cut = end.at.checked_sub(minutes * 60_000)?;
            let sample = watch::sample_at(data, cut)?;
            let change = format::change_pct(end.price, sample.price)?;
            // Match the two displayed clocks. On a sparse stream this
            // could read 5:07. It must not be advertised as 5:00.
            let seconds = end.at / 1000 - sample.at / 1000;
            Some(Start { sample, change, seconds })
        })
        .collect()
}

pub(super) enum Solo {
    Lookback(Vec<Start>),
    History(AssetClass),
}

impl Solo {
    pub(super) fn read(row: &Row) -> Self {
        if let Some(q) = row.quote.filter(|_| !row.stale)
            && row.samples.last().is_some_and(|s| s.price == q.last)
        {
            let points = starts(&row.samples);
            if points.len() >= 2 {
                return Self::Lookback(points);
            }
        }
        Self::History(row.class)
    }

    pub(super) fn title(&self) -> &'static str {
        match self {
            Self::Lookback(_) => t!("watch.elapsed"),
            Self::History(AssetClass::Fund) => t!("rewind.nav"),
            Self::History(_) => t!("watch.closing"),
        }
    }

    pub(super) fn strip(&self, this: &Glance, p: Palette, cx: &mut Context<Glance>) -> Div {
        let mut strip =
            div().h(px(ROW)).flex_shrink_0().px(px(12.)).pb(px(6.)).flex().items_center().gap_1();
        match self {
            Self::History(class) => {
                for (index, &span) in rewind::Span::options(*class).iter().enumerate() {
                    strip = strip.child(
                        div()
                            .id(("quick-period", index))
                            .test_support()
                            .h(px(32.))
                            .flex_1()
                            .flex()
                            .gap_2()
                            .justify_center()
                            .items_center()
                            .text_color(p.glow)
                            .rounded(px(8.))
                            .bg(p.fill)
                            .hover(move |s| s.bg(p.fill_strong))
                            .cursor_pointer()
                            .text_size(px(12.))
                            .child(span.title())
                            .child(Icon::new(IconName::ChartLine).size(px(12.)))
                            .on_click(
                                cx.listener(move |this, _, w, cx| this.inspect_period(span, w, cx)),
                            ),
                    );
                }
            }
            Self::Lookback(points) => {
                let scale = super::ui::prism::scale_for(
                    points.iter().map(|r| r.change.abs()).fold(0., f64::max),
                );
                let row = &this.watch.rows[0];
                let end = row.samples.last().unwrap();
                for (i, &point) in points.iter().enumerate() {
                    let Start { sample, seconds, change } = point;
                    let active = this.at() == Some(sample.at);
                    let ink = p.measured(change);
                    let mark = (0.5 * change / scale) as f32;
                    let duration = format!("{}:{:02}", seconds / 60, seconds % 60);
                    let value = |v| format::quote(v, row.instrument.decimals);
                    let tooltip = format!(
                        "{}   {}    →    {}   {}\n{}",
                        format::clock(sample.at as f64),
                        value(sample.price),
                        format::clock(end.at as f64),
                        value(end.price),
                        t!("watch.lookback"),
                    );
                    // Every window has the same endpoint and the same
                    // percentage scale. The thin central notch is zero.
                    let line = optics::plate(move |g, _| {
                        let x = g.w * 0.5;
                        let t = x + (g.w - 10.) * mark;
                        let y = 4.;
                        g.fill(4., y - 0.35, g.w - 8., 0.7, p.border);
                        g.fill(x - 0.4, 0.5, 0.8, 7., p.faint);
                        g.fill(x.min(t), y - 0.75, (x - t).abs(), 1.5, ink);
                        g.bloom((t, y), 6., ink.opacity(0.5));
                        g.dot((t, y), 1.9, ink);
                    })
                    .h(px(9.))
                    .w_full();
                    let button = div()
                        .id(("quick-back", i))
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .px(px(5.))
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(px(1.))
                        .rounded(px(7.))
                        .bg(if active { p.brass.alpha(0.13) } else { p.fill.opacity(0.68) })
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.fill_strong))
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .text_color(if active { p.brass } else { p.muted })
                                        .text_size(px(10.5))
                                        .child(duration),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(ink)
                                        .child(format::measured_pct(change)),
                                ),
                        )
                        .child(line)
                        .tooltip(move |w, cx| Tooltip::new(tooltip.clone()).build(w, cx))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if this.pinned.as_ref().is_some_and(|pin| pin.at == sample.at) {
                                    this.unpin(cx);
                                } else {
                                    this.pin(sample.at, cx);
                                }
                            }),
                        );
                    strip = strip.child(ui::tabular(button));
                }
            }
        }
        strip
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn honest_age_even_when_receipts_skip_the_minute() {
        let mut tape = [
            Sample { at: 20_010, price: 40., gap: false },
            Sample { at: 28_000, price: 41., gap: false },
            Sample { at: 265_900, price: 44., gap: false },
            Sample { at: 266_140, price: 46., gap: false },
            Sample { at: 326_000, price: 48., gap: false },
        ];
        let result = starts(&tape);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].seconds, 61);
        assert_eq!(result[0].sample.price, 44.);
        assert_eq!(result[1].seconds, 306);
        assert_eq!(result[1].change, 20.);
        tape[1].gap = true;
        assert_eq!(starts(&tape).len(), 1);
    }
}
