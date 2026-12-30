use super::*;
use crate::ui::{optics::Plate, prism};
use candlewick_prism::{
    Reading,
    breadth::{Column, Field},
};
use gpui_kit::{App as GpuiApp, CursorStyle};

pub(super) const ARRIVAL: f32 = 724.;

// Make room for the source caption gradually. The plot and the pointer
// projection must stay continuous across fractional device pixels.
fn caption_room(h: f32) -> f32 {
    let t = ((h - 292.) / 78.).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn plot_height(h: f32, venues: bool) -> f32 {
    // Reserve the same label band across a mixed row, including on a
    // compact desk. Both pointer projection and accessibility use it.
    let room = if venues { 1. } else { caption_room(h) };
    (h - 38. - 28. * room).max(1.)
}

/// The canvas has a single hitbox. Give each instrument its own stable
/// position in the accessibility tree. These are the readings behind
/// the surface, independent of any intermediate pose of the animation.
fn descriptions(view: &Overview, stations: &[Station]) -> Vec<(String, String, String)> {
    stations
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let row = &view.watch.rows[i];
            let name =
                format!("{}  {}", row.instrument.pair_label(), row.instrument.provider.name());
            let mut words = vec![v.basis.clone()];
            if let Some(m) = view.measure(i) {
                let price = |v| format::quote(v, row.instrument.decimals);
                words.push(format!("{}  {}", price(m.price), v.change));
                let basis = match view.section.origin {
                    Origin::Reference => t!("breadth.basis"),
                    Origin::Low => t!("breadth.lowPrice"),
                    Origin::High => t!("breadth.highPrice"),
                };
                words.push(format!("{basis}  {}", price(m.base)));
                if let Some(range) = m.prices {
                    words.push(format!(
                        "{}  {}  {}  {}",
                        t!("breadth.lowPrice"),
                        price(range.low),
                        t!("breadth.highPrice"),
                        price(range.high)
                    ));
                }
                if let Some((a, b)) = m.observed {
                    words.push(t!(
                        "study.time",
                        from = format::clock_ms(a),
                        to = format::clock_ms(b)
                    ));
                } else if let Some(pair) = &v.pair {
                    words.push(format!("{}  →  {}", pair.reference.full, pair.latest.full));
                }
            } else if !matches!(view.basis, Basis::Cut(..)) {
                if row.quote.is_some() {
                    words.push(format!("{} {}  {}", row.price, row.instrument.quote, row.stamp()));
                } else {
                    words.push(t!("watch.waiting").to_owned());
                }
            }
            if let Some(line) = &view.level {
                words.push(line.description(i, row));
            }
            (row.id.clone(), name, words.join(", "))
        })
        .collect()
}

pub(super) struct Layout {
    projection: Projection,
    bounds: Bounds<Pixels>,
    plot_height: f32,
    venues: bool,
    ends: Vec<(usize, Origin, Bounds<Pixels>)>,
}

struct Positions {
    bounds: (f32, f32),
    marks: Vec<Option<Reading>>,
}

pub(super) struct Transfer {
    from: Positions,
    motion: Tween,
}

impl Transfer {
    pub(super) fn unsettled(&self, cx: &GpuiApp) -> bool {
        self.motion.sample(cx) < 1.
    }
}

impl Section {
    pub(super) fn ink(&self, m: Option<Measure>, p: Palette) -> Hsla {
        if self.precise {
            m.map_or(p.faint, |v| p.measured(v.change))
        } else {
            p.movement(m.map(|v| v.change))
        }
    }
    pub(super) fn change(&self, m: Measure) -> String {
        if self.precise { format::measured_pct(m.change) } else { format::change_signed(m.change) }
    }
    fn positions(&self, p: Palette, transfer: Option<&Transfer>, phase: f32) -> Positions {
        let norm = |value: f64| (value / self.limit) as f32;
        let mut next = Positions {
            bounds: self.bounds,
            marks: self
                .quotes
                .iter()
                .map(|m| {
                    m.map(|m| Reading {
                        last: norm(m.change),
                        range: m.range.map(|(lo, hi)| (norm(lo), norm(hi))),
                        color: prism::rgb(self.ink(Some(m), p)),
                    })
                })
                .collect(),
        };
        if let Some(Transfer { from, .. }) = transfer.filter(|_| phase < 1.) {
            // Only the projection is in transit. No intermediate percent is
            // ever printed, used as an anchor or supplied to another window.
            let mix = |a: f32, b: f32| a + (b - a) * phase;
            let pair = |(l, h), (lo, hi)| (mix(l, lo), mix(h, hi));
            next.bounds = pair(from.bounds, next.bounds);
            for (mark, start) in next.marks.iter_mut().zip(&from.marks) {
                if let (Some(b), Some(a)) = (mark, start) {
                    b.last = mix(a.last, b.last);
                    b.range = b.range.zip(a.range).map(|(end, start)| pair(start, end));
                    b.color = std::array::from_fn(|i| mix(a.color[i], b.color[i]));
                }
            }
        }
        next
    }
}

#[derive(Clone, Copy)]
struct Head {
    /// X of the requested time and the preceding receipt can differ.
    cursor: Option<f32>,
    receipt: Option<(f32, f32)>,
}

impl Head {
    fn hairline(self, g: &mut Plate, layout: &Layout, slot: Slot, p: Palette, cx: &mut GpuiApp) {
        let Some(cursor) = self.cursor else { return };
        let Slot { i, open, active, locked, .. } = slot;
        if open < 0.01 {
            return;
        }
        let proj = layout.projection;
        let x = proj.x(i);
        let hair = x + proj.offset(cursor, open);
        let color = if active == i || locked { p.brass } else { p.glow };
        let height = layout.plot_height;
        let alpha = if active == i { 0.85 } else { 0.49 };
        // Only the vertical hairline is a clock. Leave windows in it
        // for the engraved extrema, which are also click targets.
        let mut top = height * 0.064;
        let end = height * 0.936;
        let abs = g.bounds.left() + px(hair);
        let rail = color.opacity(alpha * open);
        for &(index, _, area) in &layout.ends {
            if i == index && abs >= area.left() && abs <= area.right() {
                let bottom = f32::from(area.top() - g.bounds.top());
                g.fill(hair - 0.48, top, 0.96, bottom.min(end) - top, rail);
                top = f32::from(area.bottom() - g.bounds.top()).max(top);
            }
        }
        g.fill(hair - 0.48, top, 0.96, end - top, rail);
        g.fill(hair - 2., end, 4., 1.6, color.opacity(open));
        if let Some((u, y)) = self.receipt {
            let px = x + proj.offset(u, open);
            if hair - px > 4. {
                g.fill(px, proj.y(y) - 0.45, hair - px, 0.9, color.opacity(0.78 * open));
            }
        } else {
            g.label((hair, height * 0.5), "×", 11., color, Align::Center, cx);
        }
    }
}

/// Labels for distinct endpoints. These never register the high/low
/// click targets used for a reported or observed range.
struct Endpoint {
    full: String,
    value: String,
}

impl Endpoint {
    fn new(when: String, value: String) -> Self {
        Self { full: format!("{when}  {value}"), value }
    }
}

struct Pair {
    reference: Endpoint,
    latest: Endpoint,
}

impl Pair {
    fn read(row: &Row, basis: Basis, measure: Measure) -> Option<Self> {
        let quote = row.quote?;
        if measure.range.is_some() || matches!(basis, Basis::Cut(..)) {
            return None;
        }
        let kind = row.instrument.metadata().price_kind;
        let date = |at| ui::watch::nav_date(kind, at);
        let prior = if basis == Basis::Since {
            row.since.and_then(|mark| mark.nav_date)
        } else {
            quote.time.previous_nav
        };
        let start = date(prior).unwrap_or_else(|| {
            if basis == Basis::Since { t!("breadth.look") } else { t!("breadth.basis") }.to_owned()
        });
        let end = date(quote.time.source).unwrap_or_else(|| {
            if quote.time.intraday {
                t!("breadth.minutePrint")
            } else {
                t!("chart.overview.latestQuote")
            }
            .to_owned()
        });
        let price = |v| format::quote(v, row.instrument.decimals);
        Some(Self {
            reference: Endpoint::new(start, price(measure.base)),
            latest: Endpoint::new(end, price(measure.price)),
        })
    }
}

struct Station {
    pair: Option<Pair>,
    head: Option<Head>,
    column: Column,
    change: String,
    ends: Option<(String, String)>,
    name: String,
    venue: Option<String>,
    basis: String,
    ink: Hsla,
}

impl Station {
    fn new(view: &Overview, i: usize, mut reading: Option<Reading>, p: Palette, open: f32) -> Self {
        let row = &view.watch.rows[i];
        let basis = view.basis;
        let section = &view.section;
        let origin = section.origin;
        let quote = view.measure(i);
        let ink = section.ink(quote, p);
        let head = section.sweep.as_ref().map(|sweep| {
            let receipt = quote.and_then(|m| {
                let range = m.prices?;
                let (lo, hi) = reading?.range?;
                let y = if range.high > range.low {
                    let u = (m.price - range.low) / (range.high - range.low);
                    lo + (hi - lo) * u as f32
                } else {
                    lo
                };
                Some((sweep.fraction(m.observed?.1), y))
            });
            let cursor = view.probe.map(|at| sweep.fraction(at));
            // The cached open surface doesn't change under the read head.
            // Only a fold needs the sampled bar as its destination.
            if open < 1.
                && cursor.is_some()
                && let Some(v) = &mut reading
            {
                if let Some((_, y)) = receipt {
                    v.last = y;
                    v.color = prism::rgb(ink);
                } else {
                    reading = None;
                }
            }
            Head { cursor, receipt }
        });
        let title = match basis {
            Basis::Source if origin != Origin::Reference => ui::watch::range_caption(row),
            Basis::Source => row.basis(),
            Basis::Since => t!("breadth.look"),
            Basis::Cut(..) => row.instrument.provider.name(),
        };
        let nav = head.is_some() && row.class == crate::market::AssetClass::Fund;
        let basis = if quote.is_some() {
            title
        } else if matches!(basis, Basis::Cut(..)) {
            t!("watch.noSample")
        } else if row.stale {
            t!("watch.old")
        } else if origin != Origin::Reference && row.quote.is_some() {
            t!("breadth.unreported")
        } else if row.quote.is_none() {
            t!("watch.waiting")
        } else if basis == Basis::Source {
            t!("session.waiting")
        } else if row.class == crate::market::AssetClass::Fund && basis == Basis::Since {
            t!("watch.awaitNav")
        } else {
            t!("watch.awaitNext")
        };
        let ends = section.quotes[i].and_then(|m| {
            let range = m.prices?;
            let d = format::decimals(m.price, row.instrument.decimals);
            (range.high > range.low)
                .then(|| (format::price(range.high, d), format::price(range.low, d)))
        });
        let (name, venue) =
            row.instrument.compact_parts(view.watch.rows.iter().map(|r| &r.instrument));
        Self {
            pair: section.quotes[i].and_then(|m| Pair::read(row, view.basis, m)),
            head,
            ends,
            column: Column { cut: row.cut, reading, calibration: 1. },
            name,
            venue: venue.or_else(|| row.show_source.then(|| row.instrument.source_label())),
            basis: if nav && !row.stale && row.quote.is_some() {
                row.nav_date().unwrap_or_else(|| row.stamp())
            } else if quote.is_some() && !row.instrument.quote.is_empty() {
                format!("{basis} · {}", row.instrument.quote)
            } else if head.is_none() && row.quote.is_none() {
                format!("{} · {}", row.instrument.provider.name(), row.instrument.quote)
            } else {
                basis.to_owned()
            },
            ink,
            change: quote.map_or_else(|| "—".into(), |m| section.change(m)),
        }
    }

    fn label(&self, g: &mut Plate, layout: &mut Layout, slot: Slot, p: Palette, cx: &mut GpuiApp) {
        let Slot { i, active, locked, settled, over, open, scanning } = slot;
        let proj = layout.projection;
        let x = proj.x(i);
        let broad = proj.stride > 100.;
        let tiny = proj.stride < 58.;
        let ink = self.ink;
        let selected = active == i;
        let w = proj.stride;
        let caption = if layout.venues && !tiny {
            1.
        } else {
            caption_room(g.h).min(((w - 86.) / 14.).clamp(0., 1.))
        };
        let dy = g.h - if tiny { 13. } else { 14. + 20. * caption };
        let calibration = if w >= 96. && g.h > 241. { self.column.calibration } else { 1. };
        let waiting = calibration == 0. && self.column.reading.is_none();
        let dy = if calibration < 1. {
            let h = layout.plot_height;
            let size = (w * 0.48).min(h * 0.39);
            let length = (size * 1.55).min(h * 0.588);
            let y = h * 0.46 + length * 0.69;
            g.fill(x - 0.4, y + 4., 0.8, 10., p.border.opacity(1. - calibration));
            let from = (y + 32.).min(g.h - 36.);
            from + (dy - from) * calibration
        } else {
            dy
        };
        let line_y = dy - if broad { 22. } else { 17. };
        if settled && !tiny && calibration > 0.67 {
            g.numeral(
                (x, line_y),
                self.change.clone(),
                (if broad { 16. } else { 12. }, w - 4.),
                ink.opacity(((calibration - 0.67) / 0.33).min(1.)),
                Align::Center,
                cx,
            );
        }
        if selected {
            g.fill(x - w * 0.38, g.h - 1.5, w * 0.76, 1.4, if locked { p.brass } else { p.glow });
        }
        let text = if tiny
            && (self.venue.is_some()
                || !self.name.is_ascii()
                || self.name.len() as f32 * 6.75 >= w - 3.)
        {
            format!("{:02}", i + 1)
        } else {
            self.name.clone()
        };
        let name = if selected { if locked { p.brass } else { p.glow } } else { p.foreground };
        g.fit(
            (x, dy),
            text,
            (
                if waiting {
                    15.
                } else if broad {
                    13.
                } else if tiny {
                    10.
                } else {
                    11.
                },
                w - 3.,
            ),
            name,
            Align::Center,
            cx,
        );
        // Do not leave a partially transparent caption on a stationary
        // window. Wait until there is a full line of clear space.
        if waiting || caption >= 0.7 {
            let mut caption = self.basis.clone();
            if let Some(venue) = &self.venue
                && !caption.starts_with(venue)
            {
                let combined = format!("{venue} · {caption}");
                caption = if optics::text_width(g.window, combined.clone(), 10.5) <= w - 7. {
                    combined
                } else {
                    venue.clone()
                };
            }
            g.fit((x, dy + 16.), caption, (10.5, w - 7.), p.muted, Align::Center, cx);
        }
        if let Some(reading) = self.column.reading {
            let point = self.head.and_then(|h| h.receipt);
            let last = proj.y(point.map_or(reading.last, |(_, y)| y));
            let sign = if last <= proj.zero { -1. } else { 1. };
            if let Some((lo, hi)) = reading.range {
                let a = proj.y(hi);
                let b = proj.y(lo);
                if b - a > 0.9 {
                    if self.head.is_none() || open < 0.05 {
                        let (start, stop) =
                            (a.max(last.max(proj.zero)), b.min(last.min(proj.zero)));
                        if a < stop {
                            g.fill(x - 0.46, a, 0.92, stop - a, p.muted.opacity(0.76));
                        }
                        if start < b {
                            g.fill(x - 0.46, start, 0.92, b - start, p.muted.opacity(0.76));
                        }
                        for py in [a, b] {
                            g.fill(
                                x - 3.2,
                                py - 0.46,
                                6.4,
                                0.92,
                                if selected { p.brass } else { p.muted },
                            );
                        }
                    }
                    if settled
                        && self.column.calibration > 0.84
                        && (broad || selected && !tiny)
                        && let Some((high, low)) = &self.ends
                    {
                        let edge = if w > 200. { 18. } else { 14. };
                        let range_ink = if selected { p.brass } else { p.muted };
                        for (py, text, origin) in
                            [(a - edge, high, Origin::High), (b + edge, low, Origin::Low)]
                        {
                            let ring =
                                if self.head.is_some() { 0. } else { (0.061 * w).min(0.045 * g.h) };
                            let py = if (py - proj.zero).abs() < ring + 8. {
                                proj.zero
                                    + if origin == Origin::High {
                                        -(ring + 11.)
                                    } else {
                                        ring + 11.
                                    }
                            } else {
                                py
                            };
                            let hover = over == Some((i, origin));
                            let ww = g.numeral(
                                (x, py),
                                text.clone(),
                                (if selected { 11.5 } else { 10.5 }, w - 8.),
                                if hover { p.foreground } else { range_ink },
                                Align::Center,
                                cx,
                            );
                            let area = g.rect(x - ww * 0.5 - 4., py - 9.5, ww + 8., 19.);
                            layout.ends.push((i, origin, area));
                            if hover {
                                g.fill(x - ww * 0.5, py + 8., ww, 1., p.brass);
                            }
                        }
                    }
                }
            }
            if let Some(pair) = &self.pair
                && settled
                && self.column.calibration > 0.84
                && w >= 108.
                && layout.plot_height > 159.
            {
                let height = (w * 0.061).min(0.048 * g.h);
                let edge = height + 11.;
                let font = if selected { 11.5 } else { 10.5 };
                for (py, text, color) in [
                    (proj.zero - sign * edge, &pair.reference, p.muted),
                    (
                        last + sign * edge,
                        &pair.latest,
                        if selected { p.brass } else { p.foreground },
                    ),
                ] {
                    let available = w - 8.;
                    let full = optics::text_width(g.window, text.full.clone(), 9.5) <= available;
                    let label = if full { &text.full } else { &text.value };
                    g.numeral((x, py), label.clone(), (font, available), color, Align::Center, cx);
                }
            }
            if let Some(head) = self.head {
                head.hairline(g, layout, slot, p, cx);
            }
            if self.head.is_some() && point.is_none() {
                return;
            }
            let x = x + point.map_or(0., |(u, _)| proj.offset(u, open));
            let probing = self.head.is_some_and(|h| h.cursor.is_some());
            let cap = if last == proj.zero { p.foreground } else { ink };
            if probing {
                g.dot((x, last), 4.2, p.plot);
                g.dot((x, last), 3.35, if selected { p.brass } else { p.glow });
            }
            g.dot((x, last), 2.5, cap);
            g.dot((x, last), 1.3, if p.dark { gpui_kit::white() } else { p.plot });

            if settled && tiny && selected && !scanning {
                let tx = x.clamp(40., g.w.max(80.) - 40.);
                let y = last + sign * 17.;
                g.fill(x - 0.46, y.min(last), 0.92, (last - y).abs(), ink.opacity(0.78));
                g.window.paint_quad(gpui_kit::quad(
                    g.rect(tx - 36., y - 9.5, 72., 19.),
                    px(9.),
                    p.plot.opacity(0.94),
                    px(0.75),
                    ink.opacity(0.4),
                    Default::default(),
                ));
                g.numeral((tx, y), self.change.clone(), (11.5, 64.), ink, Align::Center, cx);
            }
        } else if !waiting && !scanning {
            // Empty sockets have no price mark at zero.
            g.label((x, (proj.zero - 26.).max(10.)), "—", 13., p.muted, Align::Center, cx);
        }
    }
}

#[derive(Clone, Copy)]
struct Slot {
    over: Option<(usize, Origin)>,
    i: usize,
    active: usize,
    locked: bool,
    settled: bool,
    open: f32,
    scanning: bool,
}

fn grid(
    g: &mut Plate,
    p: Palette,
    proj: Projection,
    cap: f64,
    bounds: (f32, f32),
    scanning: bool,
    cx: &mut GpuiApp,
) {
    let top = proj.y(bounds.1);
    let end = proj.y(bounds.0);
    let left = proj.left.max(18.);
    let width = g.w - left * 2.;
    for i in 0..=24 {
        let t = i as f32 / 24.;
        let y = top + (end - top) * t;
        let size = if i % 6 == 0 { 6. } else { 2.5 };
        g.fill(left - 3., y, size, 0.8, p.faint.opacity(0.65));
        g.fill(g.w - left + 3. - size, y, size, 0.8, p.faint.opacity(0.65));
    }
    for (value, y) in [(bounds.1, top), (bounds.0, end)] {
        if value == 0. {
            continue;
        }
        let label = format!("{}%", format::compact(value as f64 * cap));
        let x = if left < 36. || scanning { 2. } else { left - 7. };
        let y_label = if scanning {
            if value > 0. { (y - 21.).max(7.) } else { y + 21. }
        } else if proj.stride < 105. {
            if value > 0. { 9. } else { y + 7. }
        } else {
            y - 13.
        };
        g.label((x, y_label), label, 10., p.muted, Align::Start, cx);
        g.fill(left + 8., y, width - 16., 0.5, p.border.opacity(0.48));
    }
    g.label(
        ((left - if scanning { 18. } else { 9. }).max(8.), proj.zero),
        "0",
        10.,
        p.muted,
        Align::End,
        cx,
    );
    g.fill(left, proj.zero, width, 0.85, p.brass.opacity(0.44));
}

impl Overview {
    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn ruler_point(&self, fraction: f32) -> gpui_kit::Point<Pixels> {
        let field = self.field.borrow();
        let layout = field.as_ref().unwrap();
        let pr = layout.projection;
        layout.bounds.origin + gpui_kit::point(px(pr.left - 6.), px(pr.y(fraction)))
    }

    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn high_label(&self, index: usize) -> gpui_kit::Point<Pixels> {
        self.field
            .borrow()
            .as_ref()
            .unwrap()
            .ends
            .iter()
            .find_map(|&(i, o, b)| (i == index && o == Origin::High).then(|| b.center()))
            .expect("high price visible")
    }

    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn trace_position(&self, i: usize, u: f32) -> gpui_kit::Point<Pixels> {
        let layout = self.field.borrow();
        let layout = layout.as_ref().unwrap();
        let p = layout.projection;
        gpui_kit::point(
            layout.bounds.left() + px(p.x(i) + p.offset(u, 1.)),
            layout.bounds.top() + px(layout.plot_height * 0.084),
        )
    }

    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn observation(&self, i: usize) -> Option<(u64, u64, f64)> {
        let m = self.measure(i)?;
        Some((self.probe?, m.observed?.1, m.price))
    }

    pub(super) fn on_plot(&self, point: gpui_kit::Point<Pixels>) -> bool {
        self.field.borrow().as_ref().is_some_and(|layout| {
            let dy = f32::from(point.y - layout.bounds.top());
            (0.09..=0.95).contains(&(dy / layout.plot_height))
        })
    }

    pub(super) fn hit_scale(
        &self,
        point: gpui_kit::Point<Pixels>,
    ) -> Option<(bool, f64, Option<usize>)> {
        let field = self.field.borrow();
        let layout = field.as_ref()?;
        let pr = layout.projection;
        let x = f32::from(point.x - layout.bounds.left());
        let y = f32::from(point.y - layout.bounds.top());
        let ax = x.min(f32::from(layout.bounds.size.width) - x);
        let near = (ax - pr.left).abs() < 15. && (0.06..=0.94).contains(&(y / layout.plot_height));
        let level = f64::from((pr.zero - y) / pr.scale) * self.section.limit;
        Some((near, level, pr.pick(x)))
    }

    fn at_field(&self, x: Pixels) -> Option<usize> {
        let field = self.field.borrow();
        let layout = field.as_ref()?;
        layout.projection.pick(f32::from(x - layout.bounds.left()))
    }

    fn read_at(&self, point: gpui_kit::Point<Pixels>, index: usize, cx: &GpuiApp) -> Option<u64> {
        let sweep = self.section.sweep.as_ref()?;
        if self.open.sample(cx) < 1. || self.end_at(point).is_some() {
            return None;
        }
        let field = self.field.borrow();
        let layout = field.as_ref()?;
        let y = f32::from(point.y - layout.bounds.top()) / layout.plot_height;
        let x = f32::from(point.x - layout.bounds.left());
        (0.04..=0.96).contains(&y).then(|| sweep.time(layout.projection.fraction(index, x)))
    }

    fn end_at(&self, point: gpui_kit::Point<Pixels>) -> Option<(usize, Origin)> {
        self.field
            .borrow()
            .as_ref()?
            .ends
            .iter()
            .find_map(|&(i, origin, area)| area.contains(&point).then_some((i, origin)))
    }

    pub(super) fn transfer_from_current(&self, cx: &GpuiApp) -> Transfer {
        let p = Palette::current(&self.app, cx);
        let phase = self.transfer.as_ref().map_or(1., |t| t.motion.sample(cx));
        let from = self.section.positions(p, self.transfer.as_ref(), phase);
        Transfer { from, motion: Tween::new(0., 1., 355., cx) }
    }

    pub(super) fn surface(&self, p: Palette, open: f32, w: &Window, cx: &mut Context<Self>) -> Div {
        let phase = self.transfer.as_ref().map_or(1., |transfer| transfer.motion.frame(w, cx));
        let settled = phase >= 1.;
        let Positions { bounds, marks } = self.section.positions(p, self.transfer.as_ref(), phase);
        let limit = self.section.limit;
        let stations: Vec<_> = self
            .watch
            .rows
            .iter()
            .zip(marks)
            .enumerate()
            .map(|(i, (row, mark))| {
                let mut station = Station::new(self, i, mark, p, open);
                if self.level.is_some() {
                    station.ends = None;
                    station.pair = None;
                } else if self.basis == Basis::Source && self.section.origin == Origin::Reference {
                    if calibrating(row) {
                        station.column.calibration = 0.;
                    } else if let Some((_, start)) =
                        self.arrivals.iter().find(|(id, _)| *id == row.id)
                    {
                        let t = start.phase(ARRIVAL, w, cx);
                        station.column.calibration = t * t * (3. - 2. * t);
                    }
                }
                station
            })
            .collect();
        let blade = self.level.as_ref().map(|line| line.projection(self, w, cx));
        let spoken = w.is_a11y_active().then(|| descriptions(self, &stations));
        let scale = w.scale_factor();
        let active = self.selected;
        let locked = self.locked && blade.is_none();
        let over = self.over;
        let glass = self.glass.clone();
        let measure = self.field.clone();
        let available = self.section.quotes.iter().any(Option::is_some);
        let tracks = self.section.sweep.as_ref().map(|v| v.tracks.clone());
        let venues = stations.iter().any(|s| s.venue.is_some());
        let body = optics::plate(move |g, cx| {
            let height = plot_height(g.h, venues);
            let proj = Projection::new(g.w, height, stations.len(), bounds);
            let mut layout = Layout {
                projection: proj,
                bounds: g.bounds,
                plot_height: height,
                venues,
                ends: Vec::with_capacity(stations.len() * 2),
            };
            let focus = proj.x(active);
            let width = proj.stride;
            let scanning = blade.is_some();
            if available && settled {
                grid(g, p, proj, limit, bounds, scanning, cx);
            } else if available {
                g.fill(proj.left, proj.zero, g.w - 2. * proj.left, 0.98, p.brass.opacity(0.74));
            }
            let tint = if locked { p.brass } else { p.glow };
            g.fill(
                focus - width * 0.5,
                0.,
                width,
                g.h,
                optics::gradient(180., tint.opacity(0.), tint.opacity(0.042)),
            );
            if locked && tracks.is_none() {
                g.fill(focus - 0.45, 14., 0.9, height - 8., tint.opacity(0.52));
            }
            let field = Field {
                focus: tracks.is_none().then_some(active),
                tracks,
                columns: stations.iter().map(|v| v.column).collect(),
                projection: proj,
                width: g.w,
                height,
            };
            let field = Arc::new(field);
            glass.breadth(g, field.clone(), p.dark, open);
            for (i, item) in stations.iter().enumerate() {
                item.label(
                    g,
                    &mut layout,
                    Slot { over, i, active, locked, settled, open, scanning },
                    p,
                    cx,
                );
            }
            if let Some(blade) = blade {
                blade.draw(g, field, open, p, cx);
            }
            measure.replace(Some(layout));
        });
        div().flex_1().min_h_0().px(px(10.)).child(
            div()
                .id("breadth-field")
                .when_some(spoken, |s, readings| {
                    s.role(gpui_kit::Role::List)
                        .aria_label(t!("watch.market"))
                        .aria_description(if self.level.is_some() {
                            t!("scan.help")
                        } else if self.timeline.active() {
                            t!("breadth.notes")
                        } else {
                            t!("breadth.axisHelp")
                        })
                        .a11y_synthetic_children(move |tree| {
                            use gpui_kit::accesskit::{Node, Rect, Role};
                            let Some(rect) = tree.parent_node().bounds() else {
                                return;
                            };
                            let h = plot_height(rect.height() as f32 / scale, venues);
                            let n = readings.len();
                            let proj = Projection::new(rect.width() as f32 / scale, h, n, bounds);
                            for (i, (key, title, value)) in readings.into_iter().enumerate() {
                                let mut item = Node::new(Role::ListItem);
                                let x0 = rect.x0
                                    + f64::from(scale * (proj.left + i as f32 * proj.stride));
                                item.set_bounds(Rect {
                                    x0,
                                    x1: x0 + f64::from(proj.stride * scale),
                                    ..rect
                                });
                                item.set_label(title);
                                item.set_value(value);
                                item.set_selected(i == active);
                                item.set_position_in_set(i + 1);
                                item.set_size_of_set(n);
                                let id = tree.synthetic_node_id(key);
                                tree.push_child(id, item);
                            }
                        })
                })
                .test_support()
                .relative()
                .size_full()
                .cursor(if self.level.is_some() {
                    CursorStyle::ResizeUpDown
                } else if over.is_some() {
                    CursorStyle::PointingHand
                } else {
                    CursorStyle::Crosshair
                })
                .on_hover(cx.listener(|this, hover: &bool, _, cx| {
                    if !hover {
                        let over = this.over.take();
                        let cleared = !this.locked && this.probe.take().is_some();
                        if over.is_some() || cleared {
                            cx.notify();
                        }
                    }
                }))
                .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                    if this.line_move(e, cx) {
                        return;
                    }
                    let over = this.end_at(e.position);
                    if over != this.over {
                        this.over = over;
                        cx.notify();
                    }
                    if !this.locked {
                        let slot = this.at_field(e.position.x);
                        let probe = slot.and_then(|i| this.read_at(e.position, i, cx));
                        if this.probe != probe {
                            this.probe = probe;
                            cx.notify();
                        }
                        if let Some(i) = slot {
                            this.choose(i, cx);
                        }
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &MouseDownEvent, w, cx| {
                        w.focus(&this.focus, cx);
                        if this.line_down(e, cx) {
                            return;
                        }
                        if !e.modifiers.secondary(cx)
                            && e.click_count == 1
                            && let Some((i, origin)) = this.end_at(e.position)
                        {
                            this.choose(i, cx);
                            this.toggle_origin(origin, cx);
                        } else if let Some(i) = this.at_field(e.position.x) {
                            let probe = this.read_at(e.position, i, cx);
                            this.locked = !this.locked || this.selected != i || this.probe != probe;
                            this.probe = probe;
                            this.choose(i, cx);
                            if e.click_count >= 2 || e.modifiers.secondary(cx) {
                                this.enter(e.modifiers.secondary(cx), cx);
                            }
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_up(MouseButton::Left, cx.listener(Self::line_up))
                .on_mouse_up_out(MouseButton::Left, cx.listener(Self::line_up))
                .child(body.size_full()),
        )
    }
}
