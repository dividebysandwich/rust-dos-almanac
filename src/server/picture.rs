//! Uploaded pictures, decoded and written anew: what is stored and served
//! is never the uploader's file, so no metadata (a photo's place, say) and
//! nothing hidden in it gets through.

use super::error::{Error, Result};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgba};
use std::io::Cursor;

/// Wider or higher ones are refused before they are decoded.
pub const MAX_SIDE: u32 = 6000;
/// What decoding one may take in memory.
const MAX_ALLOC: u64 = 192 * 1024 * 1024;
/// Stored pictures and thumbnails fit in these.
const FULL: u32 = 1600;
const THUMB: u32 = 320;
/// Beyond these sizes a lossless picture is written as a JPEG.
const MAX_PNG: usize = 1024 * 1024;
const MAX_PNG_THUMB: usize = 48 * 1024;

pub struct Encoded {
    pub mime: &'static str,
    pub data: Vec<u8>,
}

pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub full: Encoded,
    pub thumb: Encoded,
}

fn reader(bytes: &[u8]) -> Result<(ImageReader<Cursor<&[u8]>>, ImageFormat)> {
    let bad = || Error::invalid("the picture must be a PNG, JPEG, WebP or GIF file");
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| bad())?;
    let format = reader.format().ok_or_else(bad)?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif) {
        return Err(bad());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    Ok((reader, format))
}

/// Refuse what isn't a picture or is too large, from its header alone.
pub fn check(bytes: &[u8]) -> Result<()> {
    let (width, height) = reader(bytes)?.0.into_dimensions().map_err(|_| Error::invalid("the picture can't be read"))?;
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(Error::invalid(format!("the picture is larger than {MAX_SIDE}x{MAX_SIDE} pixels")));
    }
    Ok(())
}

/// Over black, as JPEG has no transparency.
fn opaque(img: DynamicImage) -> DynamicImage {
    if !img.color().has_alpha() {
        return DynamicImage::ImageRgb8(img.into_rgb8());
    }
    let mut img = img.into_rgba8();
    for Rgba([r, g, b, a]) in img.pixels_mut() {
        for c in [r, g, b] {
            *c = (u16::from(*c) * u16::from(*a) / 255) as u8;
        }
        *a = 255;
    }
    DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(img).into_rgb8())
}

fn fit(img: &DynamicImage, side: u32) -> DynamicImage {
    if img.width() <= side && img.height() <= side { img.clone() } else { img.resize(side, side, FilterType::Lanczos3) }
}

/// As a PNG when it came without loss and that stays under `max_png`: a
/// game's screen has few colours and sharp edges. Else as a JPEG.
fn encode(img: &DynamicImage, lossless: bool, max_png: usize) -> Result<Encoded> {
    let failed = |e: image::ImageError| Error::Internal(format!("writing a picture: {e}"));
    if lossless {
        let mut data = Vec::new();
        img.write_to(&mut Cursor::new(&mut data), ImageFormat::Png).map_err(failed)?;
        if data.len() <= max_png {
            return Ok(Encoded { mime: "image/png", data });
        }
    }
    let mut data = Vec::new();
    img.write_with_encoder(JpegEncoder::new_with_quality(&mut data, 85)).map_err(failed)?;
    Ok(Encoded { mime: "image/jpeg", data })
}

/// Whether a JPEG goes on to its end marker: the decoder fills in with gray
/// what is missing from one that was cut short. Goes from segment to
/// segment, as the photo's own thumbnail in one has an end marker too.
fn jpeg_is_whole(bytes: &[u8]) -> bool {
    let mut at = 2; // after the start marker
    let mut scan = false;
    while let Some(&[ff, marker]) = bytes.get(at..at + 2) {
        match (ff, marker) {
            // A scan's data, up to the next marker.
            (0xFF, 0x00 | 0xD0..=0xD7) if scan => at += 2,
            (0xFF, 0xFF) => at += 1,
            (0xFF, 0xD9) => return scan,
            (0xFF, _) => {
                let Some(&[high, low]) = bytes.get(at + 2..at + 4) else { return false };
                scan |= marker == 0xDA;
                at += 2 + usize::from(u16::from_be_bytes([high, low]));
            }
            _ if scan => at += 1,
            _ => return false,
        }
    }
    false
}

/// The picture in `bytes` as it is stored, with its thumbnail.
pub fn process(bytes: &[u8]) -> Result<Picture> {
    let unreadable = |_| Error::invalid("the picture can't be read");
    let (reader, format) = reader(bytes)?;
    if format == ImageFormat::Jpeg && !jpeg_is_whole(bytes) {
        return Err(Error::invalid("the picture isn't complete"));
    }
    let mut decoder = reader.into_decoder().map_err(unreadable)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    img.apply_orientation(orientation);
    let full = fit(&opaque(img), FULL);
    let lossless = format != ImageFormat::Jpeg;
    Ok(Picture {
        width: full.width(),
        height: full.height(),
        thumb: encode(&fit(&full, THUMB), lossless, MAX_PNG_THUMB)?,
        full: encode(&full, lossless, MAX_PNG)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(width, height, |x, y| image::Rgb([x as u8, y as u8, 7])));
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), format).unwrap();
        out
    }

    #[test]
    fn a_picture_is_written_anew_and_fits() {
        let p = process(&file(320, 200, ImageFormat::Png)).unwrap();
        assert_eq!((p.width, p.height, p.full.mime), (320, 200, "image/png"));
        assert_eq!(image::load_from_memory(&p.thumb.data).unwrap().width(), 320, "never made larger");
        let p = process(&file(3200, 1600, ImageFormat::Jpeg)).unwrap();
        assert_eq!((p.width, p.height, p.full.mime, p.thumb.mime), (1600, 800, "image/jpeg", "image/jpeg"));
        let thumb = image::load_from_memory(&p.thumb.data).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (320, 160));
        // What follows the picture in the file is gone.
        let mut with_more = file(20, 20, ImageFormat::Png);
        with_more.extend_from_slice(b"<script>alert(1)</script>");
        let p = process(&with_more).unwrap();
        assert!(!p.full.data.windows(8).any(|w| w == b"<script>"));
    }

    #[test]
    fn a_jpeg_s_end_is_not_its_thumbnail_s() {
        let plain = file(200, 200, ImageFormat::Jpeg);
        let mut photo = plain[..2].to_vec();
        photo.extend_from_slice(&[0xFF, 0xE1, 0, 8, 0xFF, 0xD8, 0xFF, 0xDA, 0xFF, 0xD9]);
        photo.extend_from_slice(&plain[2..]);
        assert!(!jpeg_is_whole(&photo[..photo.len() / 2]));
        photo.extend_from_slice(b"what cameras add");
        assert!(process(&photo).is_ok());
    }

    #[test]
    fn what_is_no_picture_or_too_large_is_refused() {
        for bad in [&b""[..], b"MZ not a picture", b"<svg xmlns='http://www.w3.org/2000/svg'/>", b"\x89PNG\r\n\x1a\n"] {
            assert!(check(bad).is_err() && process(bad).is_err());
        }
        let wide = file(MAX_SIDE + 1, 1, ImageFormat::Png);
        assert!(check(&wide).is_err() && process(&wide).is_err());
        for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP, ImageFormat::Gif] {
            let whole = file(200, 200, format);
            assert!(process(&whole).is_ok());
            assert!(process(&whole[..whole.len() / 2]).is_err(), "{format:?} cut short");
            // The start of one, and then something else.
            let mut fake = whole[..32].to_vec();
            fake.extend_from_slice(&b"<?php not a picture ?>".repeat(50));
            assert!(process(&fake).is_err(), "{format:?} in name only");
        }
    }
}
