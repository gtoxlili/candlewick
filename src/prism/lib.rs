//! Procedural optical instruments. This crate owns projection, subpixel
//! sampling and tone mapping, with no native window or network dependency.

pub mod breadth;
pub mod bullion;
pub mod capital;
mod coating;
pub use coating::Coating;
pub mod dial;
pub mod distribution;
pub mod exposure;
pub mod horizon;
pub mod keyboard;
mod level;
mod light;
mod loom;
pub mod minute;
pub use loom::{Cut, Profile};
pub mod orbit;
pub mod rack;
pub mod relief;
pub mod rewind;
pub mod signals;
mod spectrum;
pub mod sweep;
mod switch;
pub mod turnover;
mod typebar;
pub mod venue;
pub mod waterfall;
pub mod wings;

use light::{Film, V};

#[derive(Default)]
pub struct Renderer {
    film: Film,
    lanes: Option<Box<horizon::bands::Bands>>,
    engraving: loom::Engraving,
    stage: venue::Layer,
    tint: Vec<u8>,
}

/// A silhouette identifies the underlying kind of asset. The surrounding
/// material is sculptural. The axial instrument and time trace encode prices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Exchange,
    Pool,
    Equity,
    Index,
    Basket,
    Fund,
    Metal,
}

/// Fractions of the scale either side of the reference, -1..1.
/// The caller supplies the reported or observed extremes for the chosen period.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub last: f32,
    pub range: Option<(f32, f32)>,
    pub color: [f32; 3],
}

impl Reading {
    /// Distance from the centre of the projection to either end of the
    /// signed price scale. The overlay uses this same geometry.
    pub fn axis(width: f32, height: f32) -> f32 {
        height.min(width * 0.74) * 0.90 * 0.306
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glass {
    Mark,
    /// Five poses of the same engraved ribbon in preferences.
    Seal([f32; 5]),
    Switch(&'static str, f32),
    Bell,
    Quote(Cut, Option<Reading>),
    /// A fixed price plane, independent of turns and live updates.
    Level(Cut, Option<Reading>, f32, f32),
    /// The price moves to the new quote immediately. Only the cage changes shape.
    Focus(Cut, f32, Option<Reading>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub width: usize,
    pub height: usize,
    pub dark: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub open: f32,
}

#[derive(Clone, Copy)]
struct Lens {
    scale: f32,
    center: V,
    yaw: (f32, f32),
    pitch: (f32, f32),
}

impl Lens {
    fn new(view: View) -> Self {
        let w = view.width as f32;
        let h = view.height as f32;
        Self {
            scale: h.min(w * 0.74),
            center: V(w * 0.5, h * 0.5, 0.),
            yaw: view.yaw.sin_cos(),
            pitch: view.pitch.sin_cos(),
        }
    }

    #[inline]
    fn project(&self, pt: V) -> V {
        let V(x, y, z) = pt.yaw(self.yaw).pitch(self.pitch);
        let f = self.scale / (1. - z * 0.27);
        V(self.center.0 + x * f, self.center.1 + y * f, z)
    }
}

impl Renderer {
    pub fn dial(&mut self, view: View, band: &dial::Band, hand: dial::Hand) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        dial::draw(&mut self.film, view, band, hand);
        self.film.resolve_metal(view.dark)
    }

    pub fn minute(&mut self, view: View, ribbon: &minute::Ribbon) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        minute::draw(&mut self.film, view, ribbon);
        self.film.resolve(view.dark)
    }

    pub fn exposure(&mut self, view: View, strip: &exposure::Strip, pose: exposure::Pose) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        exposure::draw(&mut self.film, view, strip, pose);
        self.film.resolve(view.dark)
    }

    pub fn horizon(&mut self, view: View, field: &horizon::Field, pose: horizon::Pose) -> &[u8] {
        horizon::bands::render(&mut self.film, &mut self.lanes, view, field, pose)
    }

    pub fn keyboard(&mut self, view: View, keyboard: keyboard::Keyboard) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        keyboard::draw(&mut self.film, view, keyboard);
        self.film.resolve_metal(view.dark)
    }
    pub fn bullion(&mut self, view: View, book: &bullion::Book, pose: bullion::Pose) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        bullion::draw(&mut self.film, view, book, pose);
        self.film.resolve_metal(view.dark)
    }

    pub fn tint(&mut self, view: View, kind: Coating) -> &[u8] {
        coating::render(&mut self.tint, view, kind)
    }

    pub fn strip(
        &mut self,
        view: View,
        data: &breadth::Strip,
        colors: [[f32; 3]; 2],
        unit: f32,
    ) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        breadth::strip(&mut self.film, view, data, colors, unit);
        self.film.resolve(view.dark)
    }

    pub fn breadth(&mut self, view: View, field: &breadth::Field) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        breadth::draw(&mut self.film, view, field);
        self.film.resolve(view.dark)
    }

    pub fn venue(&mut self, view: View, data: &venue::Clock) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        venue::draw(&mut self.film, &mut self.stage, view, data);
        self.film.resolve(view.dark)
    }

    pub fn wings(&mut self, view: View, field: &wings::Wings) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        wings::draw(&mut self.film, view, field);
        self.film.resolve(view.dark)
    }

    pub fn waterfall(&mut self, view: View, flow: &waterfall::Waterfall) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        waterfall::draw(&mut self.film, view, flow);
        self.film.resolve(view.dark)
    }

    pub fn turnover(&mut self, view: View, axis: &turnover::Axis) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        turnover::draw(&mut self.film, view, axis);
        self.film.resolve_metal(view.dark)
    }

    pub fn sweep(&mut self, view: View, data: &sweep::Sweep) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        sweep::draw(&mut self.film, &mut self.engraving, view, data);
        self.film.resolve(view.dark)
    }

    pub fn rewind(&mut self, view: View, page: &rewind::Page, pose: rewind::Pose) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        rewind::draw(&mut self.film, view, page, pose);
        self.film.resolve(view.dark)
    }

    pub fn orbit(&mut self, view: View, data: &orbit::Orbit, space: orbit::Projection) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        orbit::draw(&mut self.film, view, data, space);
        self.film.resolve(view.dark)
    }

    pub fn distribution(
        &mut self,
        view: View,
        data: &distribution::Distribution,
        space: distribution::Projection,
        selected: Option<usize>,
    ) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        distribution::draw(&mut self.film, view, data, space, selected);
        self.film.resolve(view.dark)
    }
    pub fn capital(&mut self, view: View, lens: &capital::Lens) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        capital::draw(&mut self.film, view, lens);
        self.film.resolve(view.dark)
    }

    pub fn signals(&mut self, view: View, field: &signals::Field) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        signals::draw(&mut self.film, view, field);
        self.film.resolve(view.dark)
    }

    pub fn relief(
        &mut self,
        view: View,
        lines: &relief::Relief,
        space: relief::Projection,
    ) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        relief::draw(&mut self.film, view, lines, space);
        self.film.resolve(view.dark)
    }

    /// The returned pixels are BGRA8 with straight alpha, ready to upload
    /// into one reusable GPUI dynamic texture.
    pub fn render(&mut self, view: View, glass: Glass) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        let lens = Lens::new(view);
        match glass {
            Glass::Switch(key, stroke) => {
                switch::draw(&mut self.film, &lens, view, key, stroke);
                return self.film.resolve_metal(view.dark);
            }
            Glass::Bell => signals::bell(&mut self.film, &lens, view),
            Glass::Mark => spectrum::spectrum(&mut self.film, &lens, view, [1., 0., 0., 0., 0.]),
            Glass::Seal(weights) => spectrum::spectrum(&mut self.film, &lens, view, weights),
            Glass::Quote(form, quote) => {
                self.engraving.draw(&mut self.film, view, None, form, quote, None)
            }
            Glass::Level(form, quote, at, phase) => {
                self.engraving.draw(&mut self.film, view, None, form, quote, None);
                level::draw(&mut self.film, view, at, phase);
            }
            Glass::Focus(form, phase, quote) => {
                self.engraving.draw(&mut self.film, view, Some(phase), form, quote, None)
            }
        }
        self.film.resolve(view.dark)
    }
}
