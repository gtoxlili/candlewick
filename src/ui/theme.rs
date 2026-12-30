//! Candlewick colors and the GPUI Kit theme.

use gpui_kit::{App as GpuiApp, Global, Hsla, Rgba, component::Theme, px, rgb};

use crate::{app::App, model::ColorScheme};

/// The shell and GPUI ask for the same family, in order of preference.
/// Some minimal Windows installations do not include either Segoe face.
#[cfg(windows)]
pub(crate) const WINDOWS_FONTS: [&str; 4] =
    ["Segoe UI Variable Text", "Segoe UI", "Arial", "Liberation Sans"];

pub const GREEN: ((u8, u8, u8), (u8, u8, u8)) = ((0x00, 0x52, 0x3b), (0x5a, 0xec, 0xb8));
pub const RED: ((u8, u8, u8), (u8, u8, u8)) = ((0x91, 0x13, 0x31), (0xff, 0xb2, 0xae));

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    /// Fine engraving and interaction marks. Never indicates a return.
    pub brass: Hsla,
    /// Inset plotting surface and the bright edge of glass.
    pub plot: Hsla,
    pub rim: Hsla,
    pub background: Hsla,
    pub foreground: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub border: Hsla,
    pub input: Hsla,
    pub panel: Hsla,
    /// The workspace's sidebar column, under its rows.
    pub sidebar: Hsla,
    pub fill: Hsla,
    pub fill_strong: Hsla,
    pub popover: Hsla,
    pub glow: Hsla,
    pub mint: Hsla,
    pub violet: Hsla,
    pub amber: Hsla,
    pub green: Hsla,
    pub red: Hsla,
    pub up: Hsla,
    pub down: Hsla,
    pub series: [Hsla; 7],
    pub primary_foreground: Hsla,
}

impl Global for Palette {}

#[derive(Clone, Copy, PartialEq, Eq)]
struct AppliedTheme {
    display: DisplayOptions,
    dark: bool,
    scheme: ColorScheme,
}

impl Global for AppliedTheme {}

fn color(value: u32, alpha: f32) -> Hsla {
    let mut color: Rgba = rgb(value);
    color.a = alpha;
    color.into()
}

/// System preferences are observed once per process, never polled on
/// redraw. The headless renderer can set them without changing the desktop.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct DisplayOptions {
    pub reduce_motion: bool,
    pub solid: bool,
    pub contrast: bool,
}
impl Global for DisplayOptions {}

impl DisplayOptions {
    pub fn install(self, app: &App, cx: &mut GpuiApp) {
        if cx.try_global::<Self>() == Some(&self) {
            return;
        }
        cx.set_global(self);
        cx.set_reduce_motion(self.reduce_motion);
        if let Some(theme) = cx.try_global::<AppliedTheme>().copied() {
            apply(app, theme.dark, cx);
            cx.refresh_windows();
        }
    }

    pub(super) fn current(cx: &GpuiApp) -> Self {
        cx.try_global::<Self>()
            .copied()
            .unwrap_or_else(|| Self { solid: !material(), ..Default::default() })
    }

    fn translucent(self) -> bool {
        !self.solid && !self.contrast
    }
}

/// Whether the window sits on a material it can show: the blur on macOS
/// or Acrylic on Windows 11 22H2 and later (the builds GPUI sets it on).
/// Anywhere else the window is its own fill alone, so the fill stays solid.
pub(crate) fn material() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_version::OsVersion::current().build >= 22621
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

/// GPUI Kit paints the root before the surface or quick view coating.
const ROOT_ALPHA: f32 = 0.16;

fn window_fill(dark: bool, display: DisplayOptions) -> Hsla {
    if display.translucent() {
        color(if dark { 0x040b1d } else { 0xeff6ff }, ROOT_ALPHA)
    } else {
        color(if dark { 0x091725 } else { 0xf3f8fa }, 1.)
    }
}

/// Specify the light left through both layers. An opaque root still blocks
/// the desktop when the user turns off transparency.
pub fn glass(cx: &GpuiApp) -> Hsla {
    let (tint, transmission) =
        if Theme::global(cx).is_dark() { (0x030b1e, 0.26) } else { (0xfcfdff, 0.24) };
    color(tint, 1. - transmission / (1. - ROOT_ALPHA))
}

fn tuple(value: (u8, u8, u8)) -> Hsla {
    color((u32::from(value.0) << 16) | (u32::from(value.1) << 8) | u32::from(value.2), 1.)
}

impl Palette {
    pub fn new(dark: bool, scheme: ColorScheme) -> Self {
        let (ink, line, surface, glow, mint, violet, amber, fifth, popover, primary_foreground) =
            if dark {
                (
                    0xf1f8ff, 0xb1d6ec, 0xb6dcf8, 0x84e5ff, 0x6ee1cc, 0xb4a5ff, 0xffcd7c, 0xf3a6cd,
                    0x112836, 0x061521,
                )
            } else {
                (
                    0x102e40, 0x163f59, 0xffffff, 0x004666, 0x006b60, 0x5946b3, 0x683508, 0x97396a,
                    0xf6fbfd, 0xffffff,
                )
            };
        let green = tuple(if dark { GREEN.1 } else { GREEN.0 });
        let red = tuple(if dark { RED.1 } else { RED.0 });
        let (up, down) = match scheme {
            ColorScheme::GreenUp => (green, red),
            ColorScheme::RedUp => (red, green),
        };
        let glow = color(glow, 1.);
        let mint = color(mint, 1.);
        let violet = color(violet, 1.);
        let amber = color(amber, 1.);
        Self {
            dark,
            background: color(if dark { 0x071120 } else { 0xf4f8ff }, 1.),
            brass: color(if dark { 0xfbd29a } else { 0x713904 }, 1.),
            plot: color(if dark { 0x071623 } else { 0xfbfdfe }, if dark { 0.74 } else { 0.8 }),
            rim: color(0xffffff, if dark { 0.16 } else { 0.86 }),
            foreground: color(ink, 0.97),
            muted: color(ink, if dark { 0.81 } else { 0.85 }),
            faint: color(ink, if dark { 0.75 } else { 0.79 }),
            border: color(line, if dark { 0.135 } else { 0.12 }),
            input: color(line, if dark { 0.20 } else { 0.18 }),
            panel: color(surface, if dark { 0.042 } else { 0.60 }),
            sidebar: if dark { color(0x04111e, 0.18) } else { color(0xcbe2ea, 0.16) },
            fill: color(line, if dark { 0.072 } else { 0.055 }),
            fill_strong: color(line, if dark { 0.125 } else { 0.098 }),
            popover: color(popover, 0.99),
            glow,
            mint,
            violet,
            amber,
            green,
            red,
            up,
            down,
            series: [
                glow,
                violet,
                mint,
                amber,
                color(fifth, 1.),
                color(ink, 0.38),
                color(if dark { 0xb9d4e7 } else { 0x365267 }, 1.),
            ],
            primary_foreground: color(primary_foreground, 1.),
        }
    }

    fn accessible(mut self, display: DisplayOptions) -> Self {
        if display.contrast {
            self.muted = self.foreground.alpha(0.91);
            self.faint = self.foreground.alpha(0.80);
            self.border = self.foreground.alpha(0.33);
            self.input = self.foreground.alpha(0.54);
            self.rim = self.foreground.alpha(0.44);
        }
        self
    }

    /// Exact direction on a measured span, paired with
    /// `format::measured_pct`. Headline quotes use rounded directions.
    pub fn measured(self, v: f64) -> Hsla {
        if v > 0. {
            self.up
        } else if v < 0. {
            self.down
        } else {
            self.muted
        }
    }

    /// For measured portfolio amounts (including sub-cent movements).
    pub fn amount(self, value: Option<f64>) -> Hsla {
        value.filter(|v| v.is_finite()).map_or(self.faint, |v| self.measured(v))
    }

    pub fn movement(self, pct: Option<f64>) -> Hsla {
        use crate::format::{Direction, direction};
        match pct.map(direction) {
            Some(Direction::Up) => self.up,
            Some(Direction::Down) => self.down,
            Some(Direction::Flat) => self.muted,
            None => self.faint,
        }
    }

    pub fn current(app: &App, cx: &GpuiApp) -> Self {
        let dark = Theme::global(cx).is_dark();
        if let Some(applied) = cx.try_global::<AppliedTheme>()
            && applied.dark == dark
            && let Some(palette) = cx.try_global::<Self>()
        {
            return *palette;
        }
        Self::new(dark, app.shared().model().settings.color_scheme)
            .accessible(DisplayOptions::current(cx))
    }
}

pub fn apply(app: &App, dark: bool, cx: &mut GpuiApp) {
    let (scheme, dark) = {
        let m = app.shared().model();
        (m.settings.color_scheme, m.settings.appearance.dark(dark))
    };
    let display = DisplayOptions::current(cx);
    let target = AppliedTheme { dark, scheme, display };
    let background = window_fill(dark, display);
    if cx.try_global::<AppliedTheme>().copied() == Some(target)
        && Theme::global(cx).is_dark() == dark
        && Theme::global(cx).tokens.background.color == background
    {
        return;
    }
    let p = Palette::new(dark, scheme).accessible(display);
    cx.set_global(p);
    cx.set_global(target);
    Theme::change(
        if dark {
            gpui_kit::component::ThemeMode::Dark
        } else {
            gpui_kit::component::ThemeMode::Light
        },
        None,
        cx,
    );
    #[cfg(target_os = "windows")]
    let windows_font = {
        static FONT: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
        *FONT.get_or_init(|| {
            let installed = cx.text_system().all_font_names();
            WINDOWS_FONTS
                .into_iter()
                .find(|family| installed.iter().any(|name| name == *family))
                .unwrap_or("Segoe UI")
        })
    };
    Theme::update(cx, |theme| {
        theme.font_size = px(if cfg!(target_os = "windows") { 14. } else { 13. });
        #[cfg(target_os = "windows")]
        {
            theme.font_family = windows_font.into();
        }
        theme.radius = px(7.);
        theme.radius_lg = px(12.);
        let c = &mut theme.colors;
        c.background = background;
        c.foreground = p.foreground;
        c.border = p.border;
        c.input = p.input;
        c.primary = p.glow;
        c.primary_hover = super::mix_color(p.glow, p.foreground, 0.12);
        c.primary_active = super::mix_color(p.glow, p.primary_foreground, 0.14);
        c.primary_foreground = p.primary_foreground;
        c.button_primary = p.glow;
        c.button_primary_hover = c.primary_hover;
        c.button_primary_active = c.primary_active;
        c.button_primary_foreground = p.primary_foreground;
        c.button = p.fill_strong;
        c.button_hover = p.glow.alpha(0.14);
        c.button_active = p.fill_strong;
        c.button_foreground = p.foreground;
        c.button_secondary = p.fill_strong;
        c.button_secondary_hover = p.fill;
        c.button_secondary_active = p.fill_strong;
        c.button_secondary_foreground = p.foreground;
        c.danger = p.red;
        c.danger_hover = p.red;
        c.danger_active = p.red;
        c.danger_foreground = p.primary_foreground;
        c.button_danger = p.red;
        c.button_danger_hover = p.red;
        c.button_danger_active = p.red;
        c.button_danger_foreground = p.primary_foreground;
        c.info = p.glow;
        c.info_hover = p.glow;
        c.info_active = p.glow;
        c.info_foreground = p.primary_foreground;
        c.success = p.green;
        c.success_hover = p.green;
        c.success_active = p.green;
        c.success_foreground = p.primary_foreground;
        c.warning = p.amber;
        c.warning_hover = p.amber;
        c.warning_active = p.amber;
        c.secondary = p.fill_strong;
        c.secondary_hover = p.fill;
        c.secondary_active = p.fill_strong;
        c.secondary_foreground = p.foreground;
        c.accent = p.fill_strong;
        c.accent_foreground = p.foreground;
        c.muted = p.fill_strong;
        c.muted_foreground = p.muted;
        c.popover = p.popover;
        c.popover_foreground = p.foreground;
        c.ring = p.glow.alpha(0.38);
        c.caret = p.glow;
        c.selection = p.glow.alpha(0.2);
        c.link = p.glow;
        c.link_hover = p.glow;
        c.link_active = p.glow;
        c.list = p.panel;
        c.list_hover = p.fill;
        c.list_active = p.fill_strong;
        c.list_active_border = p.glow;
        c.list_head = p.fill;
        c.list_even = p.fill;
        c.table = p.panel;
        c.table_hover = p.fill;
        c.table_active = p.fill_strong;
        c.table_active_border = p.glow;
        c.table_even = p.glow.alpha(if dark { 0.035 } else { 0.03 });
        c.table_head = p.fill;
        c.table_head_foreground = p.foreground;
        c.table_row_border = p.border;
        c.switch = p.foreground.alpha(if display.contrast {
            0.66
        } else if dark {
            0.43
        } else {
            0.5
        });
        c.switch_thumb = p.primary_foreground;
        c.tab_bar_segmented = p.fill_strong;
        c.tab_foreground = p.muted;
        c.tab_active_foreground = p.foreground;
        c.chart_1 = p.series[0];
        c.chart_2 = p.series[1];
        c.chart_3 = p.series[2];
        c.chart_4 = p.series[3];
        c.chart_5 = p.series[4];
        c.chart_bullish = p.up;
        c.chart_bearish = p.down;
        c.chart_grid = p.border;
        c.title_bar = color(0, 0.);
        c.title_bar_border = color(0, 0.);
    });
}
