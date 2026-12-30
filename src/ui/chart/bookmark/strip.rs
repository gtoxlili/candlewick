use super::{Bookmark, Clock, Mark, Origin, Placement};
use crate::{
    format,
    market::Presentation,
    ui::{
        chart::{ChartView, interval_label, labels, ruler},
        optics::{self, Align},
        theme::Palette,
    },
};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _,
    assets::IconName,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
        tooltip::Tooltip,
    },
    div, px,
};

impl Clock {
    fn stamp(self, mark: Mark) -> String {
        match self {
            Self::Receipt(_) => {
                let t = labels::candle_label(mark.at as f64 / 1000., 1, 0);
                format!("{t}.{:03}", mark.at % 1000)
            }
            Self::Close(period) => labels::candle_label(mark.at as f64, period, 0),
        }
    }

    fn title(self, presentation: Presentation) -> String {
        match self {
            Self::Receipt(Origin::Watch) => t!("bookmark.received").into(),
            Self::Receipt(Origin::Alert) => t!("bookmark.alert").into(),
            Self::Receipt(Origin::Valuation { cached: false }) => t!("bookmark.valuation").into(),
            Self::Receipt(Origin::Valuation { cached: true }) => t!("bookmark.cached").into(),
            Self::Close(_) if presentation == Presentation::NetAssetValue => {
                t!("chart.overview.navDate").into()
            }
            Self::Close(period) => t!("bookmark.closed", interval = interval_label(period)),
        }
    }
}

impl ChartView {
    pub(in crate::ui::chart) fn can_link_bookmark(&self, cx: &gpui_kit::App) -> bool {
        let m = self.model.read(cx);
        m.bookmark.is_some_and(|mark| matches!(mark.placement(m), Placement::Bars { .. }))
    }

    pub(in crate::ui::chart) fn link_bookmark(&self, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            if let Some(mark) = m.bookmark
                && let Placement::Bars { times, .. } = mark.placement(m)
            {
                m.locate(times[0], times[1], cx);
                ruler::link(cx.entity_id(), m, times, cx);
            }
        });
    }

    pub(in crate::ui::chart) fn bookmark_strip(
        &self,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let m = self.model.read(cx);
        let mark @ Bookmark { clock, marks: [a, b] } = m.bookmark?;
        let result = mark.placement(m);
        let matched = matches!(result, Placement::Bars { .. });
        let differing = matches!(result, Placement::Bars { different: true, .. });
        let title = clock.title(m.presentation());
        let action = match result {
            Placement::Loading => t!("bookmark.loading"),
            Placement::Incompatible if m.spec().and_then(|s| mark.preferred(s)).is_some() => {
                t!("bookmark.restore")
            }
            Placement::Incompatible => t!("bookmark.separate"),
            Placement::Absent => t!("bookmark.absent"),
            Placement::Unverified => t!("bookmark.unverified"),
            Placement::Bars { different: true, .. } => t!("bookmark.revised"),
            Placement::Bars { .. } => t!("bookmark.locate"),
        };
        let decimals = m.instrument().and_then(|i| i.decimals);
        let prices =
            [a, b].map(|m| format::measured_value(m.price, format::decimals(m.price, decimals)));
        let stamps = [a, b].map(|m| clock.stamp(m));
        let pair = a != b;
        let delta = format::change_pct(b.price, a.price)?;
        let note = match clock {
            Clock::Receipt(_) => t!("bookmark.receiptGuide"),
            Clock::Close(_) => t!("bookmark.closeGuide"),
        };
        let value = |i: usize| {
            format!("{}   {}", stamps[i], format::threshold(mark.marks[i].price, decimals))
        };
        let detail = if pair { format!("{}  →  {}", value(0), value(1)) } else { value(0) };
        let hint = format!("{title}   ·   {detail}\n{note}");
        let strip = div()
            .id("chart-bookmark")
            .test_support()
            .flex()
            .items_center()
            .gap_1()
            .mx_4()
            .px_1()
            .h(px(41.))
            .flex_none()
            .rounded(px(7.))
            .bg(p.brass.opacity(0.055))
            .child(
                div()
                    .id("bookmark-focus")
                    .test_support()
                    .h_full()
                    .min_w_0()
                    .flex_1()
                    .cursor_pointer()
                    .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.overlay.read(cx).focus_handle(), cx);
                        this.model.update(cx, |m, cx| {
                            m.revisit(cx);
                            if result == Placement::Unverified {
                                m.retry(cx)
                            }
                        });
                    }))
                    .child(
                        optics::plate(move |g, cx| {
                            let w = g.w;
                            let head = (w * 0.236).min(154.);
                            let tail = if pair { (w * 0.189).clamp(70., 108.) } else { 0. };
                            let half = if pair { (w - head - tail) * 0.5 } else { w - head - tail };
                            let ink = if differing {
                                p.amber
                            } else if matched {
                                p.glow
                            } else {
                                p.muted
                            };
                            g.fill(5., 7., 1.6, g.h - 14., p.brass);
                            g.fit((14., 12.5), title, (11., head - 17.), p.brass, Align::Start, cx);
                            g.fit((14., 28.), action, (10.5, head - 17.), ink, Align::Start, cx);
                            for i in 0..if pair { 2 } else { 1 } {
                                let x = head + (i as f32 + 0.5) * half;
                                g.fit(
                                    (x, 12.),
                                    stamps[i].clone(),
                                    (10.5, half - 9.),
                                    p.muted,
                                    Align::Center,
                                    cx,
                                );
                                g.numeral(
                                    (x, 28.),
                                    prices[i].clone(),
                                    (13., half - 10.),
                                    p.foreground,
                                    Align::Center,
                                    cx,
                                );
                            }
                            if pair {
                                let k = head + half;
                                g.stroke(
                                    [(k - 1.8, 16.5), (k + 1.8, 20.5), (k - 1.8, 24.5)],
                                    1.1,
                                    p.brass,
                                );
                                g.numeral(
                                    (w - 3., 20.5),
                                    format::measured_pct(delta),
                                    (14., tail - 6.),
                                    p.measured(delta),
                                    Align::End,
                                    cx,
                                );
                            }
                        })
                        .size_full(),
                    ),
            );
        let strip = if matched {
            strip.child(
                Button::new("bookmark-link")
                    .small()
                    .ghost()
                    .icon(IconName::Link)
                    .tooltip(format!("{}   G", t!("bookmark.link")))
                    .accessibility_label(t!("bookmark.link"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.overlay.read(cx).focus_handle(), cx);
                        this.link_bookmark(cx);
                    })),
            )
        } else {
            strip
        };
        Some(
            strip.child(
                Button::new("bookmark-close")
                    .small()
                    .ghost()
                    .icon(IconName::Close)
                    .accessibility_label(t!("bookmark.dismiss"))
                    .tooltip(t!("bookmark.dismiss"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.overlay.read(cx).focus_handle(), cx);
                        this.model.update(cx, |m, cx| m.dismiss_bookmark(cx));
                    })),
            ),
        )
    }
}
