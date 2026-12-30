//! Positions are in GPUI logical pixels, on the selected display. AppKit
//! and Windows use different origins. Always use the visible rectangle
//! the backend supplied for that display, including a left or top dock.
use super::*;
use gpui_kit::{DisplayId, Pixels, Size, point};

/// A transient panel often closes before its queued command runs.
/// Carry the display id across that handoff and look it up again then.
#[derive(Clone, Copy, Default)]
pub(crate) struct Screen(pub(super) Option<DisplayId>);

impl Screen {
    pub fn at(w: &Window, cx: &gpui_kit::App) -> Self {
        Self(w.display(cx).map(|v| v.id()))
    }

    pub(super) fn options(self, cx: &gpui_kit::App, kind: Kind, title: String) -> WindowOptions {
        let display = self
            .0
            .and_then(|id| cx.find_display(id))
            .or_else(|| cx.active_display())
            .or_else(|| cx.primary_display());
        let display_id = display.as_ref().map(|d| d.id());
        let work = display.map(|d| d.visible_bounds());
        // Sample the windows behind every surface. On Windows GPUI maps
        // Blurred to Acrylic, while Mica only picks up the wallpaper.
        let window_background = if ui::theme::material() {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        };
        if matches!(kind, Kind::Search | Kind::Glance | Kind::Desktop) {
            let passive = kind == Kind::Desktop;
            let requested = if passive {
                size(px(ui::desktop::WIDTH), px(ui::desktop::HEIGHT))
            } else {
                size(px(ui::workspace::palette::WIDTH), px(ui::workspace::palette::HEIGHT))
            };
            let mut bounds = Bounds::centered(display_id, requested, cx);
            if let Some(work) = work {
                bounds = panel(work, requested);
            }
            return WindowOptions {
                display_id,
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                kind: gpui_kit::WindowKind::PopUp,
                focus: !passive,
                is_movable: passive,
                is_resizable: false,
                is_minimizable: false,
                window_background,
                ..Default::default()
            };
        }
        let (width, height, min_width, min_height) = match kind {
            Kind::Workspace => (1200., 760., 880., 560.),
            Kind::Settings => (760., 600., 680., 480.),
            _ => unreachable!("panels are placed above"),
        };
        let mut minimum = size(px(min_width), px(min_height));
        let mut preferred = size(px(width), px(height));
        if let Some(work) = work {
            minimum = minimum.min(&work.size);
            // Leave room to grab an edge, unless that would shrink the
            // window below its smallest supported layout.
            preferred = preferred.min(&size(
                (work.size.width - px(32.)).max(minimum.width),
                (work.size.height - px(32.)).max(minimum.height),
            ));
        }
        WindowOptions {
            display_id,
            window_bounds: Some(WindowBounds::centered(display_id, preferred, cx)),
            titlebar: Some(gpui_kit::TitlebarOptions {
                title: Some(title.into()),
                ..gpui_kit::component::TitleBar::title_bar_options()
            }),
            window_background,
            window_min_size: Some(minimum),
            is_resizable: true,
            ..gpui_kit::component::TitleBar::window_options()
        }
    }
}

/// Popups cannot be resized by the user. Keep their whole frame in
/// the work area of the invoking display, even in portrait orientation.
fn panel(work: Bounds<Pixels>, preferred: Size<Pixels>) -> Bounds<Pixels> {
    let fit = |available: Pixels, target: Pixels| target.min((available - px(12.)).max(px(1.)));
    let size = size(fit(work.size.width, preferred.width), fit(work.size.height, preferred.height));
    let x = work.left() + (work.size.width - size.width) * 0.5;
    let y = work.top() + (work.size.height * 0.18).min((work.size.height - size.height) * 0.5);
    Bounds::new(point(x, y), size)
}

pub(super) fn next_window(
    work: Bounds<Pixels>,
    previous: Bounds<Pixels>,
    minimum: Size<Pixels>,
) -> Bounds<Pixels> {
    let next = previous.size.max(&minimum).min(&work.size);
    let advance = |origin: Pixels, first: Pixels, extent: Pixels| {
        let margin = px(12.).min(extent * 0.25);
        let low = first + margin;
        let high = first + extent - margin;
        if origin + px(28.) > high { low } else { (origin + px(28.)).max(low) }
    };
    Bounds::new(
        point(
            advance(previous.left(), work.left(), work.size.width - next.width),
            advance(previous.top(), work.top(), work.size.height - next.height),
        ),
        next,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_window_requests_the_system_blur_where_supported() {
        gpui_kit::TestAppContext::single().update(|cx| {
            let expected = if ui::theme::material() {
                WindowBackgroundAppearance::Blurred
            } else {
                WindowBackgroundAppearance::Opaque
            };
            for kind in [Kind::Glance, Kind::Desktop, Kind::Search, Kind::Workspace, Kind::Settings]
            {
                let options = Screen::default().options(cx, kind, String::new());
                assert_eq!(options.window_background, expected);
            }
        });
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }
    #[test]
    fn fixed_panels_stay_inside_the_display_that_requested_them() {
        let preferred = size(px(730.), px(492.));
        let small = rect(-480., -700., 472., 344.);
        let bounds = panel(small, preferred);
        assert_eq!(bounds, rect(-474., -694., 460., 332.));
        let work = rect(75., 43., 1280., 1000.);
        assert_eq!(panel(work, preferred), rect(350., 223., 730., 492.));
    }

    #[test]
    fn title_bar_and_resize_edges_survive_repeated_cascades_and_small_displays() {
        let min = size(px(880.), px(560.));
        let work = rect(-1680., 24., 1680., 993.);
        let first = rect(-1440., 72., 1200., 760.);
        assert_eq!(next_window(work, first, min), rect(-1412., 100., 1200., 760.));
        for work in [work, rect(1935.25, -916.5, 1228.75, 718.75), rect(51., 45., 709., 539.)] {
            for mut prev in [first, rect(0., 0., 3200., 1800.), rect(-812., 480., 730., 440.)] {
                for _ in 0..60 {
                    let next = next_window(work, prev, min);
                    assert!(next.left() >= work.left() && next.right() <= work.right());
                    assert!(next.top() >= work.top() && next.bottom() <= work.bottom());
                    assert!(next.size.width >= min.width.min(work.size.width));
                    assert!(next.size.height >= min.height.min(work.size.height));
                    prev = next;
                }
            }
        }
    }
}
