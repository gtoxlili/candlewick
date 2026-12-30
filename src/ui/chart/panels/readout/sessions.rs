//! Each session owns a clock and a reference. Four needles share the
//! price axis, so a gap remains visible without joining unrelated days.

use super::*;
use crate::{market::longbridge::Sessions, model::Session};
use gpui_kit::{AnyElement, prelude::FluentBuilder as _, px};

const PERIODS: [Option<Session>; 4] =
    [Some(Session::Overnight), Some(Session::Pre), None, Some(Session::Post)];

fn name(session: Option<Session>) -> &'static str {
    session.map_or_else(|| t!("session.regular"), Session::label)
}

fn span(quotes: &Sessions) -> (f64, f64) {
    PERIODS.iter().filter_map(|&s| quotes.get(s)).fold(
        (f64::INFINITY, f64::NEG_INFINITY),
        |(low, high), q| {
            (
                low.min(q.low.unwrap_or(q.last)).min(q.last),
                high.max(q.high.unwrap_or(q.last)).max(q.last),
            )
        },
    )
}

struct Slice {
    period: Option<Session>,
    latest: bool,
    price: String,
    delta: String,
    date: String,
    clock: String,
    details: Vec<(&'static str, String)>,
    quote: Option<Stats>,
    extent: (f64, f64),
}

impl Slice {
    fn new(q: &Sessions, period: Option<Session>, decimals: usize) -> Self {
        let quote = q.get(period);
        let num = |v: Option<f64>| v.map_or_else(|| "—".into(), |v| format::price(v, decimals));
        let qty = |v: Option<f64>| v.map_or_else(|| "—".into(), format::compact);
        let time = q.exchange_time(period);
        Self {
            period,
            latest: period == q.session(),
            price: num(quote.map(|v| v.last)),
            delta: quote
                .and_then(|v| v.change_pct)
                .map_or_else(|| "—".into(), format::change_signed),
            date: time.map_or_else(String::new, |v| format!("{}/{}", v.month, v.day)),
            clock: time.map_or_else(String::new, |v| format!("{:02}:{:02} ET", v.hour, v.minute)),
            details: vec![
                (t!("session.reference"), num(quote.and_then(|s| Some(s.last - s.change?)))),
                (t!("chart.ohlc.low"), num(quote.and_then(|s| s.low))),
                (t!("chart.ohlc.high"), num(quote.and_then(|s| s.high))),
                (t!("session.volume"), qty(quote.and_then(|s| s.volume))),
                (t!("session.turnover"), qty(quote.and_then(|s| s.turnover))),
            ],
            quote,
            extent: span(q),
        }
    }

    fn tip(&self) -> String {
        let mut text = format!(
            "{}   {}   {}\n{}  {}   {}",
            name(self.period),
            self.price,
            self.delta,
            t!("session.clock"),
            self.date,
            self.clock
        );
        for (title, value) in &self.details {
            text.push_str(&format!("\n{title}    {value}"));
        }
        format!("{text}\n\n{}\n{}", t!("session.range"), t!("session.inspect"))
    }

    fn needle(&self, g: &mut Plate, p: Palette, x: f32) {
        let Some(q) = self.quote else { return };
        let (lo, hi) = self.extent;
        let height = g.h - 18.;
        let at = |price: f64| {
            9. + height * if hi > lo { ((hi - price) / (hi - lo)) as f32 } else { 0.5 }
        };
        let ink = if self.latest { p.glow } else { p.muted };
        let y = at(q.last);
        g.fill(x - 0.4, 8., 0.8, height + 2., p.border);
        for j in 0..=8 {
            let len = if j % 4 == 0 { 4. } else { 2. };
            g.fill(x - len - 3., 9. + height * j as f32 / 8., len, 0.8, p.faint.opacity(0.66));
        }
        if let Some((low, high)) = q.low.zip(q.high).filter(|(l, h)| h >= l) {
            let w = 4.;
            let d = (at(low) - at(high)).max(0.9);
            g.fill(
                x - w,
                at(high),
                w * 2.,
                d,
                optics::gradient(90., ink.opacity(0.12), ink.opacity(0.52)),
            );
            g.fill(x, at(high), 1., d, ink);
            for end in [at(high), at(low)] {
                g.fill(x - w, end, w * 2., 0.85, ink);
            }
        }
        g.bloom((x, y), 9., ink.opacity(0.65));
        g.dot((x, y), 3.75, p.background);
        g.dot((x, y), 2.85, ink);
        g.dot((x, y), 1.1, p.foreground);
    }

    fn compact(&self, g: &mut Plate, p: Palette, cx: &mut gpui_kit::App) {
        if self.latest {
            g.fill(
                0.,
                0.,
                g.w,
                g.h,
                optics::gradient(180., p.glow.opacity(0.13), p.glow.opacity(0.015)),
            );
            g.fill(0., 0., g.w, 1., p.glow);
        }
        g.fill(0., 7., 0.65, g.h - 14., p.border);
        let narrow = g.w < 118.;
        let x = if narrow { 7. } else { 29. };
        let w = g.w - x - 5.;
        let text = name(self.period);
        let y = g.h * 0.5;
        let ink = if self.latest { p.glow } else { p.muted };
        if !narrow {
            self.needle(g, p, 14.);
        }
        let left = if narrow { w } else { w - 31. };
        g.label((x, y - 17.), text, fit(left, text, 11.), ink, Align::Start, cx);
        g.label(
            (x, y),
            self.price.clone(),
            fit(w, &self.price, 13.5),
            p.foreground,
            Align::Start,
            cx,
        );
        let color = p.movement(self.quote.and_then(|s| s.change_pct));
        g.label(
            (x, y + 17.),
            self.delta.clone(),
            fit(left, &self.delta, 11.),
            color,
            Align::Start,
            cx,
        );
        if !narrow {
            g.label((g.w - 7., y - 17.), self.date.clone(), 10., p.muted, Align::End, cx);
            if w > 104. {
                g.label((g.w - 7., y + 17.), self.clock.clone(), 10., p.muted, Align::End, cx);
            }
        } else if w > 72. {
            g.label((g.w - 5., y + 17.), self.date.clone(), 9., p.muted, Align::End, cx);
        }
    }

    fn detail(&self, g: &mut Plate, p: Palette, phase: f32, cx: &mut gpui_kit::App) {
        let y = g.h * 0.5;
        let first = (g.w * 0.22).clamp(102., 158.);
        let tail = (g.w - first) / self.details.len() as f32;
        g.fill(
            0.,
            0.,
            first,
            g.h,
            optics::gradient(90., p.glow.opacity(0.13), p.glow.opacity(0.015)),
        );
        self.needle(g, p, 14.);
        let title = format!("‹  {}", name(self.period));
        let stamp = format!("{}  {}", self.date, self.clock);
        for (label, dy, size, ink) in [
            (title, -17., 11.5, p.glow),
            (self.price.clone(), 0., 13.5, p.foreground),
            (stamp, 17., 10., p.muted),
        ] {
            let font = fit(first - 32., &label, size);
            g.label((28., y + dy), label, font, ink, Align::Start, cx);
        }
        for (i, (caption, value)) in self.details.iter().enumerate() {
            let t = ((phase * 1.35 - i as f32 * 0.08).clamp(0., 1.) - 1.).powi(3) + 1.;
            let x = first + tail * i as f32;
            let pad = (tail * 0.1).clamp(3., 10.);
            g.fill(x, y - 20., 0.65, 40., p.border);
            g.label(
                (x + pad, y - 10.),
                *caption,
                fit(tail - 2. * pad, caption, 11.),
                p.muted.opacity(t),
                Align::Start,
                cx,
            );
            g.label(
                (x + pad, y + 10. + (1. - t) * 6.),
                value.clone(),
                fit(tail - 2. * pad, value, 13.),
                p.foreground.opacity(t),
                Align::Start,
                cx,
            );
        }
    }
}

impl Readout {
    pub(in crate::ui::chart) fn cycle_session(&mut self, cx: &mut Context<Self>) -> bool {
        let model = self.model.read(cx);
        let Some(q) = model.market().and_then(|m| m.sessions()).filter(|q| q.extended()) else {
            return false;
        };
        let generation = model.generation();
        let from = self.session.filter(|(g, _, _)| *g == generation).map_or(0, |(_, i, _)| i + 1);
        self.session = (from..PERIODS.len())
            .find(|i| q.get(PERIODS[*i]).is_some())
            .map(|i| (generation, i, optics::Reveal::start(cx)));
        cx.notify();
        true
    }

    pub(super) fn session_row(
        &self,
        quotes: &Sessions,
        generation: u64,
        decimals: usize,
        p: Palette,
        w: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        if let Some((_, i, started)) =
            self.session.filter(|(g, i, _)| *g == generation && quotes.get(PERIODS[*i]).is_some())
        {
            let slice = Slice::new(quotes, PERIODS[i], decimals);
            let phase = started.phase(280., w, cx);
            return div()
                .id("session-detail")
                .test_support()
                .size_full()
                .cursor_pointer()
                .hover(|s| s.bg(p.fill))
                .on_click(cx.listener(|r, _, _, cx| {
                    r.session = None;
                    cx.notify();
                }))
                .tooltip(|w, cx| Tooltip::new(t!("session.resume")).build(w, cx))
                .child(optics::plate(move |g, cx| slice.detail(g, p, phase, cx)).size_full())
                .into_any_element();
        }
        div()
            .flex()
            .size_full()
            .children(PERIODS.into_iter().enumerate().map(|(i, period)| {
                let slice = Slice::new(quotes, period, decimals);
                let tip = slice.tip();
                div()
                    .id(gpui_kit::SharedString::from(format!("session-{i}")))
                    .test_support()
                    .min_w_0()
                    .flex_1()
                    .h_full()
                    .when(slice.quote.is_some(), |s| {
                        s.cursor_pointer()
                            .hover(|s| s.bg(p.fill))
                            .on_click(cx.listener(move |r, _, _, cx| {
                                r.session = Some((generation, i, optics::Reveal::start(cx)));
                                cx.notify();
                            }))
                            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                    })
                    .child(optics::plate(move |g, cx| slice.compact(g, p, cx)).size_full())
            }))
            .gap(px(1.))
            .into_any_element()
    }
}
