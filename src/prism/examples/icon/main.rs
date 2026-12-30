//! Cut the macOS and Windows application icons from one optical model.
//! Run from the workspace root with
//! cargo run --locked -p candlewick-prism --example icon -- icons
//! Supply an extra size for a single optical proof instead of a production set.

mod glass;

use image::{
    ExtendedColorType::Rgba8,
    ImageEncoder as _,
    codecs::{
        ico::{IcoEncoder, IcoFrame},
        png::{CompressionType, FilterType, PngEncoder},
    },
};
use std::{env, fs, path::PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn proof(n: u32, desktop: glass::Desktop) -> Result<Vec<u8>> {
    let pixels = glass::render(n, desktop);
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, CompressionType::Best, FilterType::Adaptive)
        .write_image(&pixels, n, n, Rgba8)?;
    Ok(png)
}

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("provide an output directory")?);
    fs::create_dir_all(&out)?;
    if let Some(arg) = args.next() {
        for dim in arg.split(',') {
            let n = dim.parse::<u32>()?;
            if !(16..=2048).contains(&n) {
                return Err("proof size outside 16–2048".into());
            }
            for (platform, desktop) in
                [("mac", glass::Desktop::Mac), ("win", glass::Desktop::Windows)]
            {
                fs::write(out.join(format!("{platform}-{n}.png")), proof(n, desktop)?)?;
            }
        }
        return Ok(());
    }
    // Classic .icns remains the fallback on macOS 15. All modern
    // representations are independent PNGs in a big-endian container.
    let mut icns = b"icns\0\0\0\0".to_vec();
    for (n, codes) in [
        (16, "icp4"),
        (32, "icp5ic11"),
        (64, "ic12"),
        (128, "ic07"),
        (256, "ic08ic13"),
        (512, "ic09ic14"),
        (1024, "ic10"),
    ] {
        let image = proof(n, glass::Desktop::Mac)?;
        match n {
            32 => fs::write(out.join("32x32.png"), &image)?,
            128 => fs::write(out.join("128x128.png"), &image)?,
            256 => fs::write(out.join("128x128@2x.png"), &image)?,
            1024 => fs::write(out.join("icon.png"), &image)?,
            _ => {}
        }
        for tag in codes.as_bytes().as_chunks::<4>().0 {
            icns.extend_from_slice(tag);
            icns.extend_from_slice(&(image.len() as u32 + 8).to_be_bytes());
            icns.extend_from_slice(&image);
        }
    }
    let bytes = icns.len() as u32;
    icns[4..8].copy_from_slice(&bytes.to_be_bytes());
    fs::write(out.join("icon.icns"), icns)?;
    let mut frames = Vec::new();
    for n in [16, 20, 24, 32, 40, 48, 64, 80, 96, 128, 256] {
        frames.push(IcoFrame::with_encoded(proof(n, glass::Desktop::Windows)?, n, n, Rgba8)?);
    }
    let mut bytes = Vec::new();
    IcoEncoder::new(&mut bytes).encode_images(&frames)?;
    fs::write(out.join("icon.ico"), bytes)?;
    Ok(())
}
