//! The secondary ruler is a local reading of the same physical price
//! scale. Its zero is an explicit frozen price, never the moving left
//! edge of the viewport. Nothing here writes a setting or an alert.
mod paint;
pub(super) use paint::paint;

use super::{
    ChartView,
    analysis::Tool,
    geometry::{self, Frame, Point},
    labels,
    model_state::ChartModel,
    volume,
};
use crate::{format, market::Candle, ui::theme::Palette};
use gpui_kit::{
    Context, Div, InteractiveElement as _, ParentElement as _, Styled as _, Window,
    assets::IconName,
    component::{
        Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

pub(super) fn inset(width: f64) -> f64 {
    (width * 0.13).clamp(59., 78.)
}

pub(super) fn required(available: bool) -> f64 {
    if available { 100. } else { 66. }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Datum {
    pub price: f64,
    origin: Origin,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Origin {
    Level,
    Cost,
    Alert,
    Candle { start: f64, seconds: u32, offset: i64, field: Field, live: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Field {
    Open,
    High,
    Low,
    Close,
    Nav,
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Self::Open => t!("chart.ohlc.open"),
            Self::High => t!("chart.ohlc.high"),
            Self::Low => t!("chart.ohlc.low"),
            Self::Close => t!("chart.ohlc.close"),
            Self::Nav => t!("chart.overview.unitNav"),
        }
    }

    fn value(self, c: Candle) -> f64 {
        match self {
            Self::Open => c.open,
            Self::High => c.high,
            Self::Low => c.low,
            Self::Close | Self::Nav => c.close,
        }
    }
}

impl Datum {
    fn read(m: &ChartModel, c: Candle, field: Field) -> Option<Self> {
        let market = m.market()?;
        let start = c.time;
        let seconds = market.interval();
        let offset = m.spec().map_or(0, |s| s.date_offset());
        let nav = m.presentation() == crate::market::Presentation::NetAssetValue;
        let field = if nav { Field::Nav } else { field };
        let live = !nav && market.current().live().is_some_and(|q| q.time == start);
        let price = field.value(c);
        (price.is_finite() && price > 0.).then_some(Self {
            price,
            origin: Origin::Candle { start, seconds, offset, field, live },
        })
    }

    fn title(self) -> &'static str {
        match self.origin {
            Origin::Level => t!("chart.calibration.level"),
            Origin::Cost => t!("chart.costBasis"),
            Origin::Alert => t!("chart.calibration.alert"),
            Origin::Candle { live: true, .. } => t!("chart.calibration.snapshot"),
            Origin::Candle { field, .. } => field.name(),
        }
    }

    fn detail(self, m: &ChartModel) -> String {
        let tick = m.instrument().and_then(|i| i.decimals);
        let price = format::threshold(self.price, tick);
        let title = self.title();
        match self.origin {
            Origin::Candle { start, seconds, offset, field, live } => {
                let time = labels::candle_label(start, seconds, offset);
                let interval = super::interval_label(seconds);
                let kind = if live { format!("{} · {title}", field.name()) } else { title.into() };
                format!("{time}  {interval}  {kind}  {price}")
            }
            _ => format!("{title}  {price}"),
        }
    }

    fn initial(m: &ChartModel) -> Option<Self> {
        let f = m.frame.get()?;
        let bars = m.analysis().candles();
        let map = geometry::dated(&f, bars);
        let c = if let Some(p) = m.analysis().pointer.filter(|&p| map.plot().contains(p)) {
            // A calendar gap has no close of its own.
            map.hover(p.x)?
        } else {
            let mid = |c: &Candle| c.time + f.candle_width * 0.5;
            let i = bars.partition_point(|c| mid(c) < f.left);
            bars.get(i).copied().filter(|c| mid(c) <= f.right)?
        };
        Self::read(m, c, Field::Close)
    }

    /// When a hand crosses into the plot it can pick one of the actual
    /// four prices. A free level is rounded once to the display increment.
    pub fn pick(
        m: &ChartModel,
        f: Frame,
        p: Point,
        free: bool,
        marks: &[(f64, crate::alerts::Direction)],
    ) -> Option<Self> {
        let map = geometry::dated(&f, m.analysis().candles());
        let y = p.y.clamp(f.plot_y, f.plot_y + f.plot_h);
        if !free {
            let dist = |price| (map.y(price) - y).abs();
            if let Some(c) = f.hover {
                let nearest = [Field::Close, Field::Open, Field::High, Field::Low]
                    .into_iter()
                    .min_by(|a, b| dist(a.value(c)).total_cmp(&dist(b.value(c))))?;
                if dist(nearest.value(c)) < 8. {
                    return Self::read(m, c, nearest);
                }
            } else if let Some((price, origin)) = m
                .cost_basis()
                .map(|q| (q, Origin::Cost))
                .into_iter()
                .chain(marks.iter().map(|(q, _)| (*q, Origin::Alert)))
                .filter(|(q, _)| *q > 0. && q.is_finite() && dist(*q) < 6.)
                .min_by(|a, b| dist(a.0).total_cmp(&dist(b.0)))
            {
                return Some(Self { price, origin });
            }
        }
        let raw = map.price(y);
        if raw <= 0. || !raw.is_finite() {
            return None;
        }
        let decimals = format::decimals(raw, m.instrument()?.decimals);
        let price = format::parse_number(&format::measured_value(raw, decimals))?;
        (price > 0.).then_some(Self { price, origin: Origin::Level })
    }
}

pub(super) fn rail(m: &ChartModel, p: Point) -> bool {
    if m.analysis().tool != Tool::Cursor || m.analysis().dragging() {
        return false;
    }
    let Some(f) = m.frame.get() else { return false };
    let on_side = p.x > f.plot_x + f.plot_w || (p.x < f.plot_x && m.datum.is_some());
    on_side
        && (0.0..=f.width).contains(&p.x)
        && (f.plot_y..=f.plot_y + f.plot_h).contains(&p.y)
        && f.settled >= 0.98
}

pub(super) fn command(m: &mut ChartModel, k: &str, cx: &mut Context<ChartModel>) {
    if m.analysis().dragging() {
        return;
    }
    match k {
        "l" => m.logarithmic = !m.logarithmic,
        "0" => m.datum = if m.datum.is_some() { None } else { Datum::initial(m) },
        "q" => {
            volume::key(m, "q", false, cx);
            return;
        }
        _ => return,
    }
    cx.notify();
}

impl ChartView {
    pub(super) fn axis_keys(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let m = self.model.read(cx);
        let log = m.logarithmic;
        let value = m.datum;
        let activity = m.volume.available();
        let shown = m.volume.shown();
        let hint = if let Some(value) = value {
            format!("{}\n{}    0", value.detail(m), t!("chart.calibration.clear"))
        } else {
            format!("{}    0\n{}", t!("chart.calibration.start"), t!("chart.calibration.drag"))
        };
        let choice = |id: &'static str,
                      label: &'static str,
                      key: &'static str,
                      active: bool,
                      width: f32,
                      hint: String| {
            Button::new(id)
                .xsmall()
                .ghost()
                .w(px(width))
                .h(px(21.))
                .rounded(px(4.))
                .selected(active)
                .toggled(active)
                .label(label)
                .accessibility_label(hint.clone())
                .tooltip(hint)
                .text_color(match (active, key) {
                    (true, "0") => p.brass,
                    (true, _) => p.glow,
                    _ => p.muted,
                })
                .on_click(cx.listener(move |this, _, w: &mut Window, cx| {
                    w.focus(&this.overlay.read(cx).focus_handle(), cx);
                    this.model.update(cx, |m, cx| command(m, key, cx));
                }))
        };
        let mode = if log { t!("chart.calibration.linear") } else { t!("chart.calibration.log") };
        div()
            .absolute()
            .right(px(4.))
            .bottom(px(3.))
            .occlude()
            .flex()
            .items_center()
            .gap(px(1.))
            .child(choice("axis-zero", "%", "0", value.is_some(), 24., hint))
            .child(choice(
                "axis-log",
                "LOG",
                "l",
                log,
                34.,
                format!("{mode}    L\n{}", t!("chart.calibration.explain")),
            ))
            .when(activity, |s| {
                s.child(
                    choice(
                        "activity-switch",
                        "Q",
                        "q",
                        shown,
                        36.,
                        format!(
                            "{}    Q\n{}",
                            t!("chart.activity.switch"),
                            t!("chart.activity.guide")
                        ),
                    )
                    .icon(IconName::ChartNoAxesColumn),
                )
            })
    }
}
#[cfg(feature = "test-support")]
impl ChartModel {
    pub(in crate::ui) fn axis_test(&self) -> (bool, Option<f64>) {
        (self.logarithmic, self.datum.map(|d| d.price))
    }
}
