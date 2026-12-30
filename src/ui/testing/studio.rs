//! Render and operate a desk without opening native windows. The same
//! scenes can serve a fast iteration, the regression suite, or a filmstrip.

mod access;
mod aim;
mod alerts;
mod axis;
mod board;
mod bookmark;
mod breadth;
pub(in crate::ui) mod capture;
mod changes;
mod chart;
mod debut;
mod desktop;
mod dial;
mod exposure;
mod fixtures;
mod glance;
mod holdings;
mod horizon;
mod hours;
mod index;
mod ink;
mod journey;
mod keys;
mod level;
mod material;
mod micro;
mod minute;
mod play;
mod preferences;
mod public;
mod pulse;
mod rack;
mod recap;
mod register;
mod render;
mod resident;
mod rewind;
mod ruler;
mod search;
mod sheet;
mod stream;
mod study;
mod sweep;
mod trial;
mod venues;
mod voice;
mod volume;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyWindowHandle, AppContext as _, Bounds, Entity, HeadlessAppContext, IntoElement, MouseButton,
    Render, Styled, Window, WindowBounds, point, px, size,
    test::{TestEventExt as _, TestWindowExt as _},
};

use crate::{
    app::{App, Topic},
    i18n::{self, Locale},
    market::ProviderId,
    model::{Quote, Settings, Status},
    portfolio, ui,
    window::{self, Kind},
};

/// Blurred light fields behind the exact root surface tint. This exercises
/// contrast. It does not purport to reproduce AppKit or DWM composition.
#[derive(Clone, Copy)]
pub(super) enum Desktop {
    White,
    Black,
    Cobalt,
    Apricot,
    Horizon,
}

impl Desktop {
    fn selected() -> Option<Self> {
        match std::env::var("CANDLEWICK_DESKTOP").as_deref() {
            Ok("white") => Some(Self::White),
            Ok("black") => Some(Self::Black),
            Ok("cobalt") => Some(Self::Cobalt),
            Ok("apricot") => Some(Self::Apricot),
            Ok("horizon") => Some(Self::Horizon),
            Ok(name) if !name.is_empty() => panic!("unknown CANDLEWICK_DESKTOP {name}"),
            _ => None,
        }
    }
    pub(super) fn draw(self, cx: &gpui_kit::App) -> impl IntoElement + Styled + use<> {
        use gpui_kit::{component::Theme, rgb};
        let root = Theme::global(cx).tokens.background;
        ui::optics::plate(move |g, _| {
            let (a, b, highlight) = match self {
                Self::White => (0xffffff, 0xffffff, 0xffffff),
                // Both headless renderers clear to black. Leave the actual
                // GPUI Kit root exposed on this pass so an extra fill in
                // the window cannot hide behind the simulated backdrop.
                Self::Black => return,
                Self::Cobalt => (0x789bb5, 0x021a46, 0x0073e5),
                Self::Apricot => (0xffbf91, 0x481762, 0xf73e76),
                Self::Horizon => (0xfdf1dd, 0xa2bde6, 0x1041ae),
            };
            g.fill(0., 0., g.w, g.h, ui::optics::gradient(165., rgb(a).into(), rgb(b).into()));
            g.bloom((g.w * 0.79, g.h * 0.8), g.w * 0.48, rgb(highlight).into());
            g.bloom((g.w * 0.22, g.h * 0.55), g.w * 0.31, rgb(b).into());
            if matches!(self, Self::Horizon) {
                // A light/dark boundary running through both the data and
                // optics, with the approximate falloff of a blurred surface.
                for i in 0..21 {
                    let mut edge = Vec::with_capacity(44);
                    for n in 0..=40 {
                        let u = n as f32 / 40.;
                        let y = g.h * (0.27 + 0.056 * (6. * u - 0.83).sin());
                        edge.push((u * g.w, y + (i - 10) as f32 * 2.));
                    }
                    edge.extend([(g.w, g.h), (0., g.h)]);
                    let ink = |color| gpui_kit::Hsla::from(rgb(color)).alpha(0.16);
                    g.shape(edge, ui::optics::gradient(137., ink(0x143cc9), ink(0x069f99)));
                }
            }
            g.fill(0., 0., g.w, g.h, root);
        })
    }
}

/// Keep offline readings independent of animation time and of the date
/// the test happens to run. Session-specific scenes move this clock.
const EPOCH_MS: u64 = 1_793_947_482_000;

struct Studio {
    capture: capture::Capture,
    cx: HeadlessAppContext,
    app: App,
    motion: bool,
    measure: bool,
    dark: bool,
    scale: f32,
}

impl Studio {
    fn open<V: Render>(
        &mut self,
        kind: Kind,
        width: f32,
        height: f32,
        build: impl FnOnce(App, &mut Window, &mut gpui_kit::App) -> Entity<V> + 'static,
    ) -> (AnyWindowHandle, Entity<V>) {
        let (window, stage) = self.surface(kind, width, height, build);
        let view = self.cx.update(|cx| stage.read(cx).view.clone());
        (window, view)
    }

    fn surface<V: Render>(
        &mut self,
        kind: Kind,
        width: f32,
        height: f32,
        build: impl FnOnce(App, &mut Window, &mut gpui_kit::App) -> Entity<V> + 'static,
    ) -> (AnyWindowHandle, Entity<super::Backdrop<V>>) {
        let options = self.cx.update(|cx| {
            let mut o = window::window_options(cx, kind, String::new());
            o.window_bounds = Some(WindowBounds::Windowed(Bounds::new(
                Default::default(),
                size(px(width), px(height)),
            )));
            o
        });
        let handle = self.app.clone();
        let (window, stage) = super::open_sample(&mut self.cx, options, move |window, cx| {
            let view = build(handle.clone(), window, cx);
            cx.new(|_| super::Backdrop { app: handle, view, desktop: Desktop::selected() })
        });
        // A headless platform always reports a light appearance to setup().
        // Preserve the scene's choice when a second view joins the desk.
        if self.dark {
            self.cx.update(|cx| ui::theme::apply(&self.app, true, cx));
        }
        self.cx.simulate_window_scale_factor_change(window, self.scale);
        self.cx.run_until_parked();
        (window, stage)
    }

    fn frame(&mut self, window: AnyWindowHandle, millis: u64) -> usize {
        self.cx.advance_clock(Duration::from_millis(millis));
        let pending = self
            .cx
            .update_window(window, |_, w, cx| {
                w.draw(cx).clear(cx);
                w.simulate_next_frame(cx)
            })
            .unwrap();
        self.cx.run_until_parked();
        pending
    }

    fn resize(w: &mut Window, cx: &mut gpui_kit::App, [width, height]: [f32; 2]) {
        assert!(width > 0. && height > 0., "expected a positive size");
        let size = size(px(width), px(height));
        // TestWindow::resize only writes the platform bounds. Deliver
        // the event that AppKit or Win32 would normally send.
        w.resize(size);
        w.bounds_changed(cx);
        assert_eq!(w.viewport_size(), size);
    }

    fn shoot(&mut self, window: AnyWindowHandle, name: &str) {
        self.capture.frame(&mut self.cx, window, name);
    }

    fn theme(&mut self, locale: Locale, dark: bool) {
        self.dark = dark;
        i18n::set(locale);
        self.app.notify(Topic::Locale);
        self.cx.update(|cx| ui::theme::apply(&self.app, dark, cx));
        self.cx.run_until_parked();
    }

    fn matrix(&mut self, window: AnyWindowHandle, name: &str) {
        for (tag, locale) in [("zh", Locale::ZhCn), ("ja", Locale::Ja), ("en", Locale::En)] {
            for (mode, dark) in [("dark", true), ("light", false)] {
                self.theme(locale, dark);
                self.frame(window, 16);
                self.shoot(window, &format!("{name}-{tag}-{mode}"));
            }
        }
    }

    fn close(&mut self, window: AnyWindowHandle) {
        self.cx.update_window(window, |_, w, _| w.remove_window()).unwrap();
        self.cx.run_until_parked();
    }

    fn reverse(&mut self, window: AnyWindowHandle) {
        for delay in [38, 103, 128, 73] {
            self.cx.update_window(window, |_, w, cx| w.key_down("space", false, cx)).unwrap();
            self.frame(window, delay);
            self.cx.update_window(window, |_, w, cx| w.key_up("space", cx)).unwrap();
            self.frame(window, 73);
        }
        self.frame(window, 720);
        self.frame(window, 40);
    }

    // Building a GPUI scene does not submit GPU commands in a headless
    // test. Exercise the actual upload budget before the first readback.
}

fn api_create(app: &App, item: crate::model::Instrument, target: f64) {
    crate::api::create_alert(app, item, target, None).unwrap();
}

type Scene = (&'static str, fn(&mut Studio));
const SCENES: &[Scene] = &[
    ("index", Studio::index),
    ("rack", Studio::rack),
    ("exposure", Studio::exposure),
    ("access", Studio::access),
    ("finder", Studio::finder),
    ("venues", Studio::venues),
    ("texture", Studio::texture_burst),
    ("gold", Studio::gold),
    ("faults", Studio::faults),
    ("sheet", Studio::sheet),
    ("horizon", Studio::horizon),
    ("turnover", Studio::turnover),
    ("ruler", Studio::ruler),
    ("bookmark", Studio::bookmarks),
    ("board", Studio::board),
    ("chart", Studio::charts),
    ("axis", Studio::axis),
    ("ink", Studio::ink),
    ("volume", Studio::volume),
    ("prefs", Studio::preferences),
    ("cover", Studio::cover),
    ("receipt", Studio::receipt),
    ("register", Studio::register),
    ("holdings", Studio::holdings),
    ("ledger", Studio::ledger),
    ("precision", Studio::precision),
    ("micro", Studio::micro),
    ("trial", Studio::trial),
    ("hours", Studio::hours),
    ("changes", Studio::changes),
    ("alerts", Studio::monitor),
    ("aim", Studio::aim),
    ("material", Studio::materials),
    ("display", Studio::display_options),
    ("edge", Studio::edges),
    ("arrival", Studio::arrival),
    ("debut", Studio::debut),
    ("stream", Studio::stream),
    ("desktop", Studio::desktop),
    ("deck", Studio::deck),
    ("keys", Studio::keys),
    ("rewind", Studio::rewind),
    ("minute", Studio::minute),
    ("dial", Studio::dial),
    ("pulse", Studio::pulse),
    ("glance", Studio::glance),
    ("recap", Studio::recap),
    ("breadth", Studio::breadth),
    ("sweep", Studio::sweep),
    ("level", Studio::level),
    ("study", Studio::study),
    ("resident", Studio::resident),
    ("journey", Studio::journey),
];

pub fn run() {
    let names = std::env::var("CANDLEWICK_STUDIO").unwrap_or_default();
    if names == "list" {
        println!("Offline scenes  {}", SCENES.iter().map(|s| s.0).collect::<Vec<_>>().join(","));
        println!("Network only    public, public-venues, settlement");
        println!("Local script    play");
        return;
    }
    // A mistyped scene must never look like a successful visual check.
    let requested: Vec<_> = names.split(',').map(str::trim).collect();
    if !matches!(names.as_str(), "" | "public" | "public-venues" | "settlement" | "play") {
        for name in &requested {
            assert!(
                SCENES.iter().any(|s| s.0 == *name),
                "unknown scene '{name}', set CANDLEWICK_STUDIO=list for choices"
            );
        }
    }
    let (_runtime, mut cx, app) = super::fixture();
    if Desktop::selected().is_some() {
        // A test backdrop supplies its own composited base even on
        // systems which do not implement desktop materials.
        cx.update(|cx| ui::theme::DisplayOptions::default().install(&app, cx));
    }
    let scale = std::env::var("CANDLEWICK_SCALE").map_or(2., |n| n.parse::<f32>().unwrap());
    assert!(scale.is_finite() && scale > 0., "CANDLEWICK_SCALE must be finite and positive");
    let mut studio = Studio {
        capture: capture::Capture::new(),
        cx,
        app,
        dark: false,
        scale,
        motion: std::env::var_os("CANDLEWICK_FRAMES").is_some(),
        measure: std::env::var_os("CANDLEWICK_MEASURE").is_some(),
    };
    // Never run network probes as part of the ordinary offline suite.
    if names == "play" {
        studio.play();
        studio.capture.finish();
        return;
    }
    if names == "settlement" {
        studio.settlement();
        studio.capture.finish();
        return;
    }
    if matches!(names.as_str(), "public" | "public-venues") {
        if names == "public-venues" {
            studio.public_venues();
        } else {
            studio.public_markets();
        }
        studio.capture.finish();
        println!("studio: public feeds passed");
        return;
    }
    for &(name, run) in SCENES {
        if names.is_empty() || requested.contains(&name) {
            studio.dark = false;
            crate::test_support::set_clock(EPOCH_MS);
            run(&mut studio);
        }
    }
    studio.capture.finish();
    println!("studio: offline interactions passed");
}
