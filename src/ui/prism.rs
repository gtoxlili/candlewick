//! Window-local, lazily allocated optical instruments. The same texture is
//! reused for every frame. Ordinary redraws and motion elsewhere in a
//! window cost one sprite, with no new projection or upload.

#[cfg(any(windows, feature = "test-support", test))]
pub(crate) mod device;
mod shutter;
pub(crate) use shutter::{Pose, Shutter};

use std::{cell::RefCell, rc::Rc, sync::Arc};

use candlewick_prism::{
    Cut, Form, Glass, Reading, Renderer, View, distribution, orbit,
    relief::{Projection, Relief},
    signals::Field,
};
use gpui_kit::{Bounds, DevicePixels, DynamicTexture, Hsla, IntoElement, Rgba, Styled, size};

use super::{
    optics::{self, Plate},
    theme::Palette,
};
use crate::{format, market::AssetClass};

#[derive(Default, Clone)]
pub struct Prism(Rc<RefCell<Surface>>);

#[derive(Clone, PartialEq)]
enum Content {
    Instrument(Glass),
    Keyboard(candlewick_prism::keyboard::Keyboard),
    Clock(candlewick_prism::venue::Clock),
    Gold(Arc<candlewick_prism::bullion::Book>, candlewick_prism::bullion::Pose),
    Trial(Arc<candlewick_prism::wings::Wings>),
    Waterfall(candlewick_prism::waterfall::Waterfall),
    Coating(candlewick_prism::Coating),
    Breadth(Arc<candlewick_prism::breadth::Field>),
    Rack(Arc<candlewick_prism::rack::Bank>, [[f32; 3]; 2]),
    Focus(candlewick_prism::rack::Focus),
    Section(Arc<candlewick_prism::breadth::Field>, f32, usize, f32),
    Turnover(Arc<candlewick_prism::turnover::Axis>),
    Minute(Arc<candlewick_prism::minute::Ribbon>),
    Dial(Arc<candlewick_prism::dial::Band>, candlewick_prism::dial::Hand),
    Exposure(Arc<candlewick_prism::exposure::Strip>, candlewick_prism::exposure::Pose),
    Horizon(Arc<candlewick_prism::horizon::Field>, candlewick_prism::horizon::Pose),
    Rewind(Arc<candlewick_prism::rewind::Page>, candlewick_prism::rewind::Pose),
    Strip(Arc<candlewick_prism::breadth::Strip>, [[f32; 3]; 2], f32),
    Sweep(Arc<candlewick_prism::sweep::Sweep>),
    Orbit(Arc<orbit::Orbit>, orbit::Projection),
    Distribution(Arc<distribution::Distribution>, distribution::Projection, Option<usize>),
    Relief(Arc<Relief>, Projection),
    Signals(Field),
    Capital(candlewick_prism::capital::Lens),
}

#[derive(Default)]
struct Surface {
    buffer: Renderer,
    texture: Option<DynamicTexture>,
    #[cfg(any(windows, feature = "test-support"))]
    device: u64,
    last: Option<(View, Content)>,
}

impl Drop for Surface {
    fn drop(&mut self) {
        if let Some(texture) = self.texture.take() {
            texture.remove();
        }
    }
}

impl Surface {
    fn paint(&mut self, g: &mut Plate, view: View, content: Content) {
        #[cfg(any(windows, feature = "test-support"))]
        if device::DEVICE.refresh(&mut self.device) {
            self.last = None;
        }
        if self.last.as_ref().is_none_or(|(v, c)| *v != view || *c != content) {
            let mut changed = 0..view.width;
            let size_for =
                |w: usize, h: usize| size(DevicePixels(w as i32), DevicePixels(h as i32));
            let size = size_for(view.width, view.height);
            let stride = view.width as u32 * 4;
            let pixels = match &content {
                Content::Distribution(data, space, selected) => {
                    self.buffer.distribution(view, data, *space, *selected)
                }
                Content::Coating(kind) => self.buffer.tint(view, *kind),
                Content::Rack(data, colors) => self.buffer.rack(view, data, *colors),
                Content::Focus(field) => self.buffer.focus(view, field),
                Content::Sweep(data) => self.buffer.sweep(view, data),
                Content::Section(data, at, h, k) => self.buffer.section(view, data, *at, *h, *k),
                Content::Breadth(data) => {
                    let from = match &self.last {
                        Some((previous, Content::Breadth(old))) if *previous == view => {
                            Some(old.as_ref())
                        }
                        _ => None,
                    };
                    let (region, bytes) = self.buffer.breadth_update(view, from, data);
                    changed = region;
                    bytes
                }
                Content::Minute(ribbon) => self.buffer.minute(view, ribbon),
                Content::Dial(band, hand) => self.buffer.dial(view, band, *hand),
                Content::Exposure(data, pose) => self.buffer.exposure(view, data, *pose),
                Content::Horizon(field, pose) => self.buffer.horizon(view, field, *pose),
                Content::Turnover(axis) => self.buffer.turnover(view, axis),
                Content::Rewind(page, pose) => self.buffer.rewind(view, page, *pose),
                Content::Strip(data, colors, unit) => self.buffer.strip(view, data, *colors, *unit),
                Content::Orbit(data, space) => self.buffer.orbit(view, data, *space),
                Content::Capital(lens) => self.buffer.capital(view, lens),
                Content::Signals(field) => self.buffer.signals(view, field),
                Content::Keyboard(board) => self.buffer.keyboard(view, *board),
                Content::Instrument(glass) => self.buffer.render(view, *glass),
                Content::Clock(model) => self.buffer.venue(view, model),
                Content::Gold(book, pose) => self.buffer.bullion(view, book, *pose),
                Content::Trial(field) => self.buffer.wings(view, field),
                Content::Waterfall(flow) => self.buffer.waterfall(view, flow),
                Content::Relief(planes, space) => self.buffer.relief(view, planes, *space),
            };
            let same_size = self
                .last
                .as_ref()
                .is_some_and(|(last, _)| last.width == view.width && last.height == view.height);
            let updated = same_size
                && self.texture.is_some_and(|texture| {
                    g.window
                        .update_dynamic_texture(
                            texture,
                            Bounds::new(
                                gpui_kit::point(
                                    DevicePixels(changed.start as i32),
                                    DevicePixels(0),
                                ),
                                size_for(changed.len(), view.height),
                            ),
                            &pixels[changed.start * 4..],
                            stride,
                        )
                        .is_ok()
                });
            // A burst of draws without a presentation can exhaust Metal's
            // per-texture staging budget. A fresh texture receives the
            // complete latest frame synchronously. Never paint the previous
            // geometry under a new price label if the upload was refused.
            if !updated {
                let Ok(texture) = g.window.create_dynamic_texture(size, pixels, stride) else {
                    self.last = None;
                    return;
                };
                if let Some(previous) = self.texture.replace(texture) {
                    previous.remove();
                }
            }
            self.last = Some((view, content));
        }
        if let Some(texture) = self.texture
            && g.window.paint_dynamic_texture(g.bounds, texture).is_err()
        {
            self.last = None;
        }
    }
}

impl Prism {
    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn discard_upload(&self) {
        // Keep the projection cache intact, just lose its GPU allocation.
        self.0.borrow().texture.expect("a previous upload").remove();
    }

    pub fn keyboard(
        &self,
        g: &mut Plate,
        board: candlewick_prism::keyboard::Keyboard,
        dark: bool,
        open: f32,
    ) {
        let scale = g.window.scale_factor().min(2.).min(1480. / g.w);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: 0.,
            pitch: 0.,
            open,
        };
        self.0.borrow_mut().paint(g, view, Content::Keyboard(board));
    }
    pub fn coat(&self, g: &mut Plate, p: Palette, kind: candlewick_prism::Coating) {
        let mut cache = self.0.borrow_mut();
        let view = View {
            width: (g.w * 0.5).round().max(2.) as usize,
            height: (g.h * 0.5).round().max(2.) as usize,
            dark: p.dark,
            yaw: 0.,
            pitch: 0.,
            open: 1.,
        };
        cache.paint(g, view, Content::Coating(kind));
        if cache.last.is_none() {
            g.fill(0., 0., g.w, g.h, p.background.alpha(0.78));
        }
    }
    pub fn strip(&self, g: &mut Plate, data: Arc<candlewick_prism::breadth::Strip>, p: Palette) {
        let scale = g.window.scale_factor().min(2.5);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark: p.dark,
            yaw: 0.,
            pitch: 0.,
            open: 1.,
        };
        self.0.borrow_mut().paint(g, view, Content::Strip(data, [rgb(p.up), rgb(p.down)], scale));
    }

    fn breadth_view(g: &Plate, dark: bool, spread: f32) -> View {
        let scale = g.window.scale_factor().min(2.).min(1440. / g.w).min(748. / g.h);
        View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: (1. - spread) * 1.48,
            pitch: (spread - 1.) * 2.,
            open: spread,
        }
    }

    pub fn section(
        &self,
        g: &mut Plate,
        data: Arc<candlewick_prism::breadth::Field>,
        dark: bool,
        spread: f32,
        at: f32,
        reveal: f32,
    ) {
        let view = Self::breadth_view(g, dark, spread);
        let y = data.projection.y(at);
        let h = 74.;
        let slice = View { height: (h * view.width as f32 / g.w).round().max(2.) as usize, ..view };
        let bounds = g.rect(0., y - h * 0.5, g.w, h);
        let mut strip = Plate { window: g.window, bounds, w: g.w, h };
        self.0.borrow_mut().paint(
            &mut strip,
            slice,
            Content::Section(data, at, view.height, reveal),
        );
    }

    pub fn breadth(
        &self,
        g: &mut Plate,
        data: Arc<candlewick_prism::breadth::Field>,
        dark: bool,
        spread: f32,
    ) {
        let view = Self::breadth_view(g, dark, spread);
        self.0.borrow_mut().paint(g, view, Content::Breadth(data));
    }
    pub fn focus(&self, g: &mut Plate, data: candlewick_prism::rack::Focus, p: Palette, open: f32) {
        let scale = g.window.scale_factor().min(2.);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark: p.dark,
            yaw: 0.,
            pitch: 0.,
            open,
        };
        self.0.borrow_mut().paint(g, view, Content::Focus(data));
    }

    pub fn rack(
        &self,
        g: &mut Plate,
        data: Arc<candlewick_prism::rack::Bank>,
        p: Palette,
        open: f32,
    ) {
        let scale = g.window.scale_factor().min(2.);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark: p.dark,
            yaw: 0.,
            pitch: 0.,
            open,
        };
        let colors = [rgb(p.down), rgb(p.up)];
        self.0.borrow_mut().paint(g, view, Content::Rack(data, colors));
    }

    pub fn dial(
        &self,
        g: &mut Plate,
        band: Arc<candlewick_prism::dial::Band>,
        hand: candlewick_prism::dial::Hand,
        dark: bool,
        open: f32,
    ) {
        let scale = g.window.scale_factor().min(2.5);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: 0.,
            pitch: 0.,
            open,
        };
        self.0.borrow_mut().paint(g, view, Content::Dial(band, hand));
    }
    pub fn minute(
        &self,
        g: &mut Plate,
        ribbon: Arc<candlewick_prism::minute::Ribbon>,
        dark: bool,
        open: f32,
    ) {
        let scale = g.window.scale_factor().min(2.);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: 0.,
            pitch: 0.,
            open,
        };
        self.0.borrow_mut().paint(g, view, Content::Minute(ribbon));
    }

    pub fn exposure(
        &self,
        g: &mut Plate,
        data: Arc<candlewick_prism::exposure::Strip>,
        dark: bool,
        pose: candlewick_prism::exposure::Pose,
    ) {
        let scale = g.window.scale_factor().min(2.).min(1560. / g.w).min(860. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: 0.,
            pitch: 0.,
            open: pose.open,
        };
        self.0.borrow_mut().paint(g, view, Content::Exposure(data, pose));
    }

    pub fn horizon(
        &self,
        g: &mut Plate,
        data: Arc<candlewick_prism::horizon::Field>,
        p: Palette,
        pose: candlewick_prism::horizon::Pose,
    ) {
        let scale = g.window.scale_factor().min(2.).min(1380. / g.w).min(828. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark: p.dark,
            pitch: pose.tilt,
            yaw: pose.turn,
            open: 1.,
        };
        self.0.borrow_mut().paint(g, view, Content::Horizon(data, pose));
    }
    pub fn turnover(
        &self,
        g: &mut Plate,
        axis: Arc<candlewick_prism::turnover::Axis>,
        dark: bool,
        mix: f32,
    ) {
        let scale = g.window.scale_factor().min(2.5).min(1920. / g.w).min(360. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: 0.,
            pitch: 0.,
            open: mix,
        };
        self.0.borrow_mut().paint(g, view, Content::Turnover(axis));
    }

    pub fn rewind(
        &self,
        g: &mut Plate,
        page: Arc<candlewick_prism::rewind::Page>,
        p: Palette,
        focus: f32,
        flip: f32,
        open: f32,
    ) {
        let scale = g.window.scale_factor().min(2.5).min(960. / g.w).min(792. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark: p.dark,
            yaw: 0.,
            pitch: 0.,
            open,
        };
        let pose = candlewick_prism::rewind::Pose {
            width: g.w,
            focus,
            flip,
            ink: [rgb(p.up), rgb(p.down)],
        };
        self.0.borrow_mut().paint(g, view, Content::Rewind(page, pose));
    }

    pub fn sweep(
        &self,
        g: &mut Plate,
        data: Arc<candlewick_prism::sweep::Sweep>,
        dark: bool,
        open: f32,
        orbit: (f32, f32),
    ) {
        let scale = g.window.scale_factor().min(2.5).min(920. / g.w).min(640. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: orbit.0,
            pitch: orbit.1,
            open,
        };
        self.0.borrow_mut().paint(g, view, Content::Sweep(data));
    }

    pub fn orbit(
        &self,
        g: &mut Plate,
        data: Arc<orbit::Orbit>,
        dark: bool,
        open: f32,
    ) -> orbit::Projection {
        let scale = g.window.scale_factor().min(2.).min(1512. / g.w).min(1240. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: 0.,
            pitch: 0.,
            open,
        };
        let space = orbit::Projection::new(g.w, g.h, open);
        self.0.borrow_mut().paint(g, view, Content::Orbit(data, space));
        space
    }

    pub fn distribution(
        &self,
        g: &mut Plate,
        data: Arc<distribution::Distribution>,
        space: distribution::Projection,
        selected: Option<usize>,
        dark: bool,
        open: f32,
    ) {
        let scale = g.window.scale_factor().min(2.).min(1300. / g.w).min(820. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: 0.,
            pitch: 0.,
            open,
        };
        self.0.borrow_mut().paint(g, view, Content::Distribution(data, space, selected));
    }
    pub fn capital(
        &self,
        g: &mut Plate,
        lens: candlewick_prism::capital::Lens,
        dark: bool,
        yaw: f32,
        pitch: f32,
        open: f32,
    ) {
        let scale = g.window.scale_factor().min(2.).min(1220. / g.w).min(660. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw,
            pitch,
            open,
        };
        self.0.borrow_mut().paint(g, view, Content::Capital(lens));
    }
    pub fn signals(&self, g: &mut Plate, field: Field, dark: bool, open: f32) {
        let scale = g.window.scale_factor().min(2.).min(1480. / g.w).min(460. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: 0.,
            pitch: 0.,
            open,
        };
        self.0.borrow_mut().paint(g, view, Content::Signals(field));
    }

    pub fn venue(
        &self,
        g: &mut Plate,
        clock: candlewick_prism::venue::Clock,
        dark: bool,
        orbit: (f32, f32),
        open: f32,
    ) {
        let scale = g.window.scale_factor().min(2.).min(925. / g.w).min(575. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: orbit.0,
            pitch: orbit.1,
            open,
        };
        self.0.borrow_mut().paint(g, view, Content::Clock(clock));
    }

    pub fn bullion(
        &self,
        g: &mut Plate,
        book: Arc<candlewick_prism::bullion::Book>,
        pose: candlewick_prism::bullion::Pose,
        dark: bool,
    ) {
        let scale = g.window.scale_factor().min(2.).min(1330. / g.w).min(570. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: 0.,
            pitch: 0.,
            open: 1.,
        };
        self.0.borrow_mut().paint(g, view, Content::Gold(book, pose));
    }

    pub fn wings(
        &self,
        g: &mut Plate,
        data: Arc<candlewick_prism::wings::Wings>,
        dark: bool,
        open: f32,
    ) {
        let scale = g.window.scale_factor().min(2.).min(1472. / g.w).min(650. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: 0.,
            pitch: 0.,
            open,
        };
        self.0.borrow_mut().paint(g, view, Content::Trial(data));
    }

    pub fn waterfall(
        &self,
        g: &mut Plate,
        data: candlewick_prism::waterfall::Waterfall,
        p: Palette,
        open: f32,
    ) {
        let scale = g.window.scale_factor().min(2.).min(1536. / g.w).min(610. / g.h);
        let view = View {
            width: (scale * g.w).round().max(2.) as usize,
            height: (scale * g.h).round().max(2.) as usize,
            open,
            dark: p.dark,
            yaw: 0.,
            pitch: 0.,
        };
        self.0.borrow_mut().paint(g, view, Content::Waterfall(data));
    }
    pub fn relief(&self, g: &mut Plate, planes: Arc<Relief>, dark: bool, spread: f32) {
        let scale = g.window.scale_factor().min(2.).min(1536. / g.w).min(760. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark,
            yaw: 0.,
            pitch: 0.,
            open: spread,
        };
        let space = Projection::new(g.w, g.h, spread, planes.lines.len());
        self.0.borrow_mut().paint(g, view, Content::Relief(planes, space));
    }

    pub fn element(
        &self,
        glass: Glass,
        p: Palette,
        phase: f32,
        orbit: (f32, f32),
    ) -> impl IntoElement + Styled + use<> {
        let surface = self.clone();
        optics::plate(move |g, _| surface.paint(g, glass, p, phase, orbit))
    }

    pub fn paint(&self, g: &mut Plate, glass: Glass, p: Palette, phase: f32, orbit: (f32, f32)) {
        // Large monitors get more samples without allocating a texture
        // the size of the screen on every resize step.
        let scale = g.window.scale_factor().min(2.5).min(920. / g.w).min(640. / g.h);
        let view = View {
            width: (g.w * scale).round().max(2.) as usize,
            height: (g.h * scale).round().max(2.) as usize,
            dark: p.dark,
            yaw: orbit.0,
            pitch: orbit.1,
            open: phase,
        };
        self.0.borrow_mut().paint(g, view, Content::Instrument(glass));
    }
}

pub fn identity(item: &crate::model::Instrument) -> Cut {
    let data = item.metadata();
    Gauge::cut(data.asset_class, &data.asset_id)
}

pub fn rgb(ink: Hsla) -> [f32; 3] {
    let c: Rgba = ink.into();
    [c.r, c.g, c.b]
}

/// The scale advances in repeatable steps, so consecutive small changes can
/// move the tip without making it jump to the end of the axis.
pub fn scale_for(magnitude: f64) -> f64 {
    let max = magnitude.max(0.1);
    let base = 10_f64.powf(max.log10().floor());
    let candidates = [1., 1.25, 1.5, 2., 2.5, 3., 4., 5., 6., 7.5, 8., 10.];
    candidates.into_iter().map(|factor| base * factor).find(|limit| *limit >= max).unwrap_or(max)
}

#[derive(Clone, Copy)]
pub struct Gauge {
    pub glass: Glass,
    /// Symmetric percent extent, above and below the chosen base.
    pub extent: Option<f64>,
}

impl Gauge {
    pub fn form(class: AssetClass) -> Form {
        match class {
            AssetClass::Crypto => Form::Exchange,
            AssetClass::Token => Form::Pool,
            AssetClass::Stock => Form::Equity,
            AssetClass::Index => Form::Index,
            AssetClass::ListedFund => Form::Basket,
            AssetClass::Fund => Form::Fund,
            AssetClass::Gold => Form::Metal,
        }
    }

    pub fn cut(class: AssetClass, asset: &str) -> Cut {
        Cut::for_asset(Self::form(class), asset)
    }

    pub fn quote(cut: Cut, pct: Option<f64>, range: Option<(f64, f64)>, p: Palette) -> Self {
        Self::sized(cut, pct, range, 0., p)
    }

    /// A local trail may extend past the source's latest move. Let it
    /// widen the scale without turning its extrema into exchange highs.
    pub fn sized(
        cut: Cut,
        pct: Option<f64>,
        range: Option<(f64, f64)>,
        trail: f64,
        p: Palette,
    ) -> Self {
        let mut extent = None;
        let reading = pct.filter(|pct| pct.is_finite()).map(|pct| {
            let magnitude =
                range.map_or(pct.abs(), |(lo, hi)| pct.abs().max(lo.abs()).max(hi.abs()));
            let limit = scale_for(magnitude.max(trail));
            extent = Some(limit);
            let color = match format::direction(pct) {
                format::Direction::Flat => p.glow,
                _ => p.movement(Some(pct)),
            };
            Reading {
                last: (pct / limit) as f32,
                range: range.map(|(a, b)| ((a / limit) as f32, (b / limit) as f32)),
                color: rgb(color),
            }
        });
        Self { glass: Glass::Quote(cut, reading), extent }
    }
}

impl Gauge {
    pub(crate) fn focus(&mut self, pose: Pose) {
        if let Some(angle) = pose.spin
            && let Glass::Quote(_, reading) = self.glass
        {
            self.glass = Glass::Focus(pose.cut, angle, reading);
        }
    }

    /// A direct sight line joins the reading to the calibrated price axis.
    pub fn ruler(self, p: Palette) -> impl IntoElement + Styled {
        self.sight(p, 1.)
    }

    pub fn sight(self, p: Palette, pulse: f32) -> impl IntoElement + Styled {
        optics::plate(move |g, _| {
            let reading = match self.glass {
                Glass::Quote(_, Some(q)) | Glass::Focus(_, _, Some(q)) => q,
                _ => return,
            };
            let axis = Reading::axis(g.w, g.h);
            let mid = g.h * 0.5;
            let core = g.w * 0.5;
            let right = g.w - 21.;
            let y = mid - reading.last * axis;
            let [r, green, b] = reading.color;
            let ink: Hsla = Rgba { r, g: green, b, a: 1. }.into();
            g.fill(
                core,
                mid,
                right - core,
                0.7,
                optics::gradient(90., p.foreground.alpha(0.33), p.input),
            );
            g.fill(
                core,
                y,
                right - core,
                0.85,
                optics::gradient(90., ink.alpha(0.86), ink.alpha(0.26)),
            );
            if pulse < 1. {
                // Only horizontal travel. The height stays at the true
                // current price even as another trade arrives mid-pulse.
                let reach = right - core;
                let x = core + reach * (1. - (1. - pulse).powi(2));
                let start = (x - reach * 0.36).max(core);
                let fade = 1. - pulse.powi(3);
                let light = if p.dark { gpui_kit::white() } else { p.glow };
                g.fill(
                    start,
                    y - 0.45,
                    x - start,
                    1.2,
                    optics::gradient(90., light.alpha(0.), light.alpha(fade)),
                );
                g.bloom((x, y), 10., p.glow.alpha(fade));
                g.sparkle((x, y), 4.5 * fade, light.alpha(fade));
            }
            g.fill(right, mid - axis, 0.75, 2. * axis, p.input);
            for tick in -20i32..=20 {
                let major = tick % 10 == 0;
                let w = if major {
                    7.
                } else if tick % 5 == 0 {
                    4.
                } else {
                    2.
                };
                let y = mid + (tick as f32 / 20.) * axis;
                g.fill(right - w, y, w, 0.8, if major { p.faint } else { p.input });
            }
            if let Some((lo, hi)) = reading.range {
                g.fill(right - 1., mid - hi * axis, 2., (hi - lo) * axis, p.glow.opacity(0.37));
                for endpoint in [lo, hi] {
                    let y = mid - endpoint * axis;
                    g.fill(right - 3., y - 0.5, 6., 1., p.foreground.opacity(0.68));
                }
            }
            // A hairline at the exact sample stays readable on either
            // glass colour, including the zero return.
            let head = axis * 0.122;
            g.fill(core - head, y - 0.6, head * 2., 1.2, ink);
            if !p.dark {
                g.fill(core - head * 0.7, y.min(mid), head * 1.4, (mid - y).abs(), ink.alpha(0.29));
            }
            g.dot((core, y), 2.2, ink);
            g.dot((core, y), 1.2, if p.dark { gpui_kit::white() } else { p.background });
            g.bloom((right, y), 8., ink.alpha(0.65));
            g.shape([(right - 1., y), (right + 5., y - 3.), (right + 5., y + 3.)], ink);
        })
    }
}
