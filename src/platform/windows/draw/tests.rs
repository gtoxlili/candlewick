use super::*;
use crate::{
    market::ProviderId,
    model::{Quote, Settings, Shared, Status, WatchScale},
    platform::windows::portable::color::Tone,
};
use resvg::tiny_skia::Pixmap;

/// Read the DIB selected by the real taskbar painter after EndDraw.
/// No Explorer window or live status item is required.
fn read(surface: &Surface) -> Pixmap {
    let mut frame = Pixmap::new(surface.width as u32, surface.height as u32).unwrap();
    let out = frame.data_mut();
    // SAFETY: EndDraw has completed. Flush any batched writes on this
    // thread, then copy exactly width*height*4 from the top-down DIB.
    // Surface owns the bitmap for the duration of this copy.
    unsafe {
        assert!(windows::Win32::Graphics::Gdi::GdiFlush().as_bool());
        std::ptr::copy_nonoverlapping(surface.pixels, out.as_mut_ptr(), out.len());
    }
    for pixel in out.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    frame
}

fn sample() -> Shared {
    let settings = Settings { watch_scale: Some(WatchScale::One), ..Default::default() };
    let (shared, _) =
        Shared::new(settings, Default::default(), Default::default(), Default::default());
    {
        let mut m = shared.model();
        m.feeds.entry(ProviderId::Binance).or_default().status = Status::Live;
        let ids: Vec<_> = m.settings.watchlist.iter().map(|i| i.id()).collect();
        for id in &ids {
            m.quotes
                .insert(id.clone(), Quote { last: 80_000., open: 79_500., ..Default::default() });
        }
        m.mark_look(1000);
        for (id, low, close) in
            [(&ids[0], 79_900., 80_451.), (&ids[1], 79_301., 79_703.), (&ids[2], 78_103., 80_000.)]
        {
            for (at, price) in [(1200., low), (1300., close)] {
                let mut q = m.quotes[id];
                q.last = price;
                q.time.received = at;
                m.tape.record(id, q);
                m.quotes.insert(id.clone(), q);
            }
        }
    }
    shared
}

#[test]
fn taskbar_frames() {
    let shared = sample();
    let painter = Painter::new().expect("DirectWrite and Direct2D software target");
    eprintln!("DirectWrite family: {}", painter.family.to_string_lossy());
    let mut surface = None;
    let root = std::env::var_os("CANDLEWICK_RENDER_DIR").map(std::path::PathBuf::from);
    if let Some(dir) = &root {
        std::fs::create_dir_all(dir).unwrap();
    }
    let palettes = [
        ("light", Palette::taskbar(Tone::Light)),
        ("dark", Palette::taskbar(Tone::Dark)),
        ("contrast", Palette::high_contrast(Rgba::rgb(255, 255, 0), Rgba::rgb(0, 128, 255))),
    ];
    for dpi in [96, 120, 144, 168, 192] {
        let scale = dpi as f32 / 96.;
        for (theme, palette) in palettes {
            for (name, pin, two, dip, plate) in [
                ("one", true, false, 48., Plate::None),
                ("stack", true, true, 48., Plate::Hover),
                ("small", true, true, 32., Plate::Pressed),
                ("solo", false, false, 32., Plate::None),
            ] {
                let ticker = {
                    let mut m = shared.model();
                    m.settings.watchlist[0].pinned = pin;
                    m.settings.show_change = two;
                    bar::preview(&m).unwrap()
                };
                let strip_width = ticker.wicks.as_ref().unwrap().width();
                let frame = Frame {
                    ticker,
                    scheme: ColorScheme::GreenUp,
                    palette,
                    dpi,
                    plate,
                    height: (dip * scale).round() as i32,
                };
                painter
                    .ticker(&frame, &mut surface)
                    .unwrap_or_else(|error| panic!("{dpi} {theme} {name}: {error:?}"));
                let pixels = read(surface.as_ref().unwrap());
                let (width, height) = (pixels.width(), pixels.height());
                assert_eq!(height, frame.height as u32);
                let any_ink = |a: f32, b: f32| {
                    let start = (a * scale).round() as u32;
                    let end = (b * scale).round() as u32;
                    assert!(end <= width && start < end);
                    (start..end)
                        .any(|x| (0..height).any(|y| pixels.pixel(x, y).unwrap().alpha() > 176))
                };
                let step = strip_width / 3.;
                for i in 0..3 {
                    assert!(any_ink(PADDING + i as f32 * step, PADDING + (i + 1) as f32 * step));
                }
                if pin {
                    assert!(any_ink(
                        PADDING + strip_width + ICON_SIZE + ICON_GAP * 2.,
                        width as f32 / scale - PADDING
                    ));
                } else {
                    assert_eq!(width, ((PADDING * 2. + strip_width) * scale).ceil() as u32);
                }
                if let Some(dir) = &root {
                    let filename = format!("windows-{theme}-{dpi}-{name}.png");
                    std::fs::write(dir.join(filename), pixels.encode_png().unwrap()).unwrap();
                }
            }
        }
    }
}
