use super::*;
use crate::{
    calendar::{civil, local},
    ui::{
        chart::interval_label,
        optics::{self, Align, Plate},
        theme::Palette,
    },
};
use gpui_kit::{
    Entity, Hsla, InteractiveElement as _, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    assets::IconName,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

impl Stamp {
    fn label(self, utc: bool) -> String {
        if self.period >= DAY {
            let d = civil(self.mark * i64::from(DAY));
            return format!("{}/{}/{}", d.year, d.month, d.day);
        }
        let d = if utc { civil(self.mark) } else { local(self.mark) };
        if utc {
            format!(
                "{}/{}/{} {:02}:{:02}:{:02} UTC",
                d.year, d.month, d.day, d.hour, d.minute, d.second
            )
        } else if self.period < 60 {
            format!("{}/{} {:02}:{:02}:{:02}", d.month, d.day, d.hour, d.minute, d.second)
        } else {
            format!("{}/{} {:02}:{:02}", d.month, d.day, d.hour, d.minute)
        }
    }
}

struct Cell {
    title: String,
    value: String,
    note: String,
    ink: Hsla,
}

impl Cell {
    fn new(
        title: impl Into<String>,
        value: impl Into<String>,
        note: impl Into<String>,
        ink: Hsla,
    ) -> Self {
        Self { title: title.into(), value: value.into(), note: note.into(), ink }
    }
    fn draw(&self, g: &mut Plate, cx: &mut App, x: f32, width: f32, p: Palette) {
        let pad = (width * 0.072).clamp(4., 11.);
        let y = g.h * 0.5;
        let width = width - 2. * pad;
        for (t, text, ink, size) in [
            (-17., &self.title, p.muted, 11.),
            (0.5, &self.value, self.ink, 13.5),
            (17., &self.note, p.muted, 10.5),
        ] {
            g.fit((x + pad, y + t), text.clone(), (size, width), ink, Align::Start, cx);
        }
    }
}

impl Reading {
    fn caption(self, end: Option<Endpoint>) -> &'static str {
        if end.is_none() {
            t!("chart.ruler.absent")
        } else if self.nav {
            t!("chart.overview.unitNav")
        } else if end.is_some_and(|v| v.live) {
            t!("chart.ruler.forming")
        } else {
            t!("chart.ohlc.close")
        }
    }

    fn cells(self, model: &ChartModel, precision: usize, p: Palette) -> Vec<Cell> {
        let a = self.span.a;
        let b = self.span.b;
        let price = |v: f64| format::price(v, precision);
        let period = interval_label(a.period);
        let base = if a.period >= DAY { t!("chart.ruler.date") } else { t!("chart.ruler.local") };
        let state = if self.fixed && model.frame.get().is_some_and(|f| self.outside(f)) {
            t!("chart.ruler.locate")
        } else if self.fixed {
            t!("chart.ruler.pinned")
        } else {
            t!("chart.ruler.drag")
        };
        let first =
            Cell::new(base, format!("{} · {period}", t!("chart.ruler.short")), state, p.glow);
        let marker = |tag: &str, stamp: Stamp, end: Option<Endpoint>, ink: Hsla| {
            Cell::new(
                if tag.is_empty() {
                    stamp.label(false)
                } else {
                    format!("{tag}  {}", stamp.label(false))
                },
                end.map_or_else(|| "—".into(), |v| price(v.row.close)),
                self.caption(end),
                ink,
            )
        };
        if self.span.pair() {
            let pct = self.change();
            let change = self.first.zip(self.last).map(|(a, b)| b.row.close - a.row.close);
            return vec![
                first,
                marker("A", a, self.first, p.brass),
                marker("B", b, self.last, p.glow),
                Cell::new(
                    t!("chart.ruler.change"),
                    pct.map_or_else(|| "—".into(), format::measured_pct),
                    change.map_or_else(|| "—".into(), |v| format::measured_delta(v, precision)),
                    pct.map_or(p.faint, |v| p.measured(v)),
                ),
            ];
        }
        let Some(end) = self.last else {
            return vec![first, Cell::new(b.label(false), "—", t!("chart.ruler.absent"), p.muted)];
        };
        let c = end.row;
        if self.nav {
            let rows = model.analysis().candles();
            let last = rows.last().copied();
            let then = model
                .analysis()
                .index_of(c.time)
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| rows.get(i))
                .copied();
            let prior = then.and_then(|t| format::change_pct(c.close, t.close));
            let since = last.and_then(|t| format::change_pct(t.close, c.close));
            let label = |bar: Option<Candle>| {
                bar.and_then(|bar| Stamp::at(model, bar))
                    .map_or_else(|| "—".into(), |t| t.label(false))
            };
            return vec![
                first,
                marker("", b, self.last, p.glow),
                Cell::new(
                    t!("chart.readout.vsPrior"),
                    prior.map_or_else(|| "—".into(), format::measured_pct),
                    label(then),
                    prior.map_or(p.faint, |v| p.measured(v)),
                ),
                Cell::new(
                    t!("chart.readout.since"),
                    since.map_or_else(|| "—".into(), format::measured_pct),
                    label(last),
                    since.map_or(p.faint, |v| p.measured(v)),
                ),
            ];
        }
        let diff = format::change_pct(c.close, c.open);
        vec![
            first,
            Cell::new(t!("chart.ohlc.open"), price(c.open), a.label(false), p.foreground),
            Cell::new(t!("chart.ohlc.high"), price(c.high), "", p.foreground),
            Cell::new(t!("chart.ohlc.low"), price(c.low), "", p.foreground),
            Cell::new(
                self.caption(self.last),
                price(c.close),
                diff.map_or_else(|| "—".into(), format::measured_pct),
                diff.map_or(p.faint, |v| p.measured(v)),
            ),
        ]
    }

    pub(in crate::ui::chart) fn strip(
        self,
        m: Entity<ChartModel>,
        d: usize,
        p: Palette,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let model = m.read(cx);
        let sec = self.span.a.period;
        let can_switch = self.fixed
            && !self.compatible
            && model.spec().is_some_and(|spec| spec.intervals.iter().any(|i| i.secs == sec));
        let label = interval_label(sec);
        let stamps = if self.span.pair() {
            format!("{} → {}", self.span.a.label(true), self.span.b.label(true))
        } else {
            self.span.a.label(true)
        };
        let hint = if sec >= DAY { t!("chart.ruler.byDate") } else { t!("chart.ruler.byTime") };
        let locatable = if self.fixed {
            self.first.zip(self.last).map(|(a, b)| (a.row.time, b.row.time))
        } else {
            None
        };
        let fields = if self.compatible {
            self.cells(model, d, p)
        } else {
            vec![Cell::new(
                t!("chart.ruler.title"),
                t!("chart.ruler.different", period = label.clone()),
                stamps.clone(),
                p.brass,
            )]
        };
        let state = if !self.compatible {
            "ruler-period"
        } else if self.first.is_none() || self.last.is_none() {
            "ruler-empty"
        } else if self.span.pair() {
            "ruler-range"
        } else {
            "ruler-point"
        };
        let mut hint = format!("{stamps}\n{hint}");
        for item in &fields {
            hint.push_str(&format!("\n{}   {}  {}", item.title, item.value, item.note));
        }
        if locatable.is_some() {
            hint.push_str(&format!("\n{}", t!("chart.ruler.focus")));
        }
        let instrument = m.clone();
        div()
            .size_full()
            .flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    .id(state)
                    .test_support()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .rounded(px(6.))
                    .when_some(locatable, |b, (a, b_time)| {
                        b.cursor_pointer().hover(move |s| s.bg(p.fill)).on_click(move |_, _, cx| {
                            instrument.update(cx, |m, cx| m.center_ruler(a, b_time, cx))
                        })
                    })
                    .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
                    .child(
                        optics::plate(move |g, cx| {
                            let h = g.h;
                            let chip = if g.w >= 535. { 33. } else { 13. };
                            let x = chip * 0.5;
                            let y = h * 0.5;
                            if chip > 18. {
                                for (u, color, s) in
                                    [(x - 4.2, p.brass, 1.), (x + 4.2, p.glow, -1.)]
                                {
                                    g.arc((u, y), 8., (-1.36, 4.62), 0.95, color.opacity(0.88));
                                    g.bloom((u, y + s * 7.9), 6., color.opacity(0.72));
                                    g.dot((u, y + s * 7.9), 2.18, color);
                                }
                            } else {
                                g.fill(x - 0.45, y - 10., 0.9, 20., p.input);
                                g.dot((x, y - 10.), 2.3, p.glow);
                                g.dot((x, y + 10.), 2.3, p.brass);
                            }
                            let cell = (g.w - chip) / fields.len() as f32;
                            for (i, f) in fields.iter().enumerate() {
                                let x = chip + i as f32 * cell;
                                if i > 0 {
                                    g.fill(x, 9., 0.73, h - 18., p.border);
                                }
                                f.draw(g, cx, x, cell, p);
                            }
                        })
                        .size_full(),
                    ),
            )
            .when(can_switch, |s| {
                s.child(
                    Button::new("ruler-switch")
                        .small()
                        .ghost()
                        .label(t!("chart.ruler.switch", period = label))
                        .on_click(move |_, _, cx| m.update(cx, |m, cx| m.select_interval(sec, cx))),
                )
            })
            .when(self.fixed, |b| {
                b.child(
                    Button::new("ruler-clear")
                        .small()
                        .ghost()
                        .icon(IconName::Close)
                        .accessibility_label(t!("chart.ruler.release"))
                        .tooltip(t!("chart.ruler.release"))
                        .on_click(|_, _, cx| {
                            clear(cx);
                        }),
                )
            })
    }
}
