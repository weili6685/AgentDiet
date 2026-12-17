use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use color_quant::NeuQuant;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType as ResizeFilter;
use image::{DynamicImage, GenericImageView};
use std::collections::HashMap;
use std::io::Cursor;

use crate::guard::sha256_bytes;

/// Valid 1x1 transparent PNG data URI (used when stripping duplicate/agent media safely).
pub const PLACEHOLDER_1X1_PNG_URI: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
pub const PLACEHOLDER_1X1_PNG_RAW: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageTransformAction {
    /// Leave image payload 100% untouched (e.g. user-pasted screenshots).
    KeepOriginal,
    /// Replace with valid 1x1 transparent PNG (preserves JSON/UI schema validity, -99.9% size).
    StripToPlaceholder,
    /// Downscale + transcode into readable thumbnail (JPEG for data:image/*, 8-bit Indexed PNG for raw PNG).
    Thumbnail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawImageFormat {
    Png,
    Jpeg,
}

pub fn is_data_image_uri(s: &str) -> bool {
    if !s.starts_with("data:image/") {
        return false;
    }
    let prefix_end = s.len().min(64);
    s[..prefix_end].contains(";base64,")
}

/// Detect headerless raw base64 PNG/JPEG strings (e.g. Codex `imageGeneration.result`).
pub fn detect_raw_b64_image(s: &str) -> Option<RawImageFormat> {
    if s.len() < 10_000 {
        return None;
    }
    if s.starts_with("iVBORw0KGgo") {
        return Some(RawImageFormat::Png);
    }
    if s.starts_with("/9j/") {
        return Some(RawImageFormat::Jpeg);
    }
    None
}

/// Deduplicating image transcoder shared across lines/files for fast compaction.
pub struct ImageTranscoder {
    pub max_dim: u32,
    pub jpeg_quality: u8,
    cache: HashMap<String, String>,
    pub unique_transcoded: usize,
    pub decode_failures: usize,
}

impl ImageTranscoder {
    pub fn new(max_dim: u32, jpeg_quality: u8) -> Self {
        Self {
            max_dim,
            jpeg_quality,
            cache: HashMap::new(),
            unique_transcoded: 0,
            decode_failures: 0,
        }
    }

    pub fn unique_count(&self) -> usize {
        self.cache.len()
    }

    /// Transform a `data:image/*;base64,...` string according to `action`.
    /// Returns `(new_string, changed)`.
    pub fn transform_data_uri(&mut self, uri: &str, action: ImageTransformAction) -> (String, bool) {
        match action {
            ImageTransformAction::KeepOriginal => (uri.to_string(), false),
            ImageTransformAction::StripToPlaceholder => {
                if uri.len() > PLACEHOLDER_1X1_PNG_URI.len() {
                    (PLACEHOLDER_1X1_PNG_URI.to_string(), true)
                } else {
                    (uri.to_string(), false)
                }
            }
            ImageTransformAction::Thumbnail => {
                let hash = sha256_bytes(uri.as_bytes());
                if let Some(cached) = self.cache.get(&hash) {
                    let changed = cached.len() < uri.len();
                    return (cached.clone(), changed);
                }
                let result = match transcode_data_uri_impl(uri, self.max_dim, self.jpeg_quality) {
                    Ok(out) if out.len() < uri.len() => {
                        self.unique_transcoded += 1;
                        out
                    }
                    Ok(_) => uri.to_string(),
                    Err(_) => {
                        self.decode_failures += 1;
                        uri.to_string()
                    }
                };
                let changed = result.len() < uri.len();
                self.cache.insert(hash, result.clone());
                (result, changed)
            }
        }
    }

    /// Transform an Anthropic Messages API image block (`source.type == "base64"`),
    /// returning `(new_b64_data, new_media_type, changed)` so `media_type` always matches payload bytes.
    pub fn transform_anthropic_image(
        &mut self,
        b64_data: &str,
        media_type: &str,
        action: ImageTransformAction,
    ) -> (String, String, bool) {
        match action {
            ImageTransformAction::KeepOriginal => {
                (b64_data.to_string(), media_type.to_string(), false)
            }
            ImageTransformAction::StripToPlaceholder => {
                if b64_data.len() > PLACEHOLDER_1X1_PNG_RAW.len() {
                    (
                        PLACEHOLDER_1X1_PNG_RAW.to_string(),
                        "image/png".to_string(),
                        true,
                    )
                } else {
                    (b64_data.to_string(), media_type.to_string(), false)
                }
            }
            ImageTransformAction::Thumbnail => {
                let hash = sha256_bytes(b64_data.as_bytes());
                if let Some(cached) = self.cache.get(&hash) {
                    if let Some((mt, data)) = cached.split_once('|') {
                        let changed = data.len() < b64_data.len();
                        return (data.to_string(), mt.to_string(), changed);
                    }
                }
                let (out_data, out_mt) =
                    match transcode_raw_b64_impl(
                        b64_data,
                        RawImageFormat::Jpeg,
                        self.max_dim,
                        self.jpeg_quality,
                    ) {
                        Ok(out) if out.len() < b64_data.len() => {
                            self.unique_transcoded += 1;
                            (out, "image/jpeg".to_string())
                        }
                        Ok(_) => (b64_data.to_string(), media_type.to_string()),
                        Err(_) => {
                            self.decode_failures += 1;
                            (b64_data.to_string(), media_type.to_string())
                        }
                    };
                let changed = out_data.len() < b64_data.len();
                self.cache.insert(hash, format!("{out_mt}|{out_data}"));
                (out_data, out_mt, changed)
            }
        }
    }

    /// Transform a headerless raw base64 PNG/JPEG string while **preserving its original format magic**.
    /// Returns `(new_string, changed)`.
    pub fn transform_raw_b64(
        &mut self,
        b64: &str,
        fmt: RawImageFormat,
        action: ImageTransformAction,
    ) -> (String, bool) {
        match action {
            ImageTransformAction::KeepOriginal => (b64.to_string(), false),
            ImageTransformAction::StripToPlaceholder => {
                if b64.len() > PLACEHOLDER_1X1_PNG_RAW.len() {
                    (PLACEHOLDER_1X1_PNG_RAW.to_string(), true)
                } else {
                    (b64.to_string(), false)
                }
            }
            ImageTransformAction::Thumbnail => {
                let hash = sha256_bytes(b64.as_bytes());
                if let Some(cached) = self.cache.get(&hash) {
                    let changed = cached.len() < b64.len();
                    return (cached.clone(), changed);
                }
                let result =
                    match transcode_raw_b64_impl(b64, fmt, self.max_dim, self.jpeg_quality) {
                        Ok(out) if out.len() < b64.len() => {
                            self.unique_transcoded += 1;
                            out
                        }
                        Ok(_) => b64.to_string(),
                        Err(_) => {
                            self.decode_failures += 1;
                            b64.to_string()
                        }
                    };
                let changed = result.len() < b64.len();
                self.cache.insert(hash, result.clone());
                (result, changed)
            }
        }
    }
}

fn resize_if_needed(img: DynamicImage, max_dim: u32) -> DynamicImage {
    let (w, h) = img.dimensions();
    if w <= max_dim && h <= max_dim {
        img
    } else {
        img.resize(max_dim, max_dim, ResizeFilter::Triangle)
    }
}

fn encode_jpeg(img: &DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let rgb = img.to_rgb8();
    let mut buf = Cursor::new(Vec::new());
    let mut enc = JpegEncoder::new_with_quality(&mut buf, quality);
    enc.encode_image(&rgb).map_err(|e| e.to_string())?;
    Ok(buf.into_inner())
}

/// Quantize RGBA/RGB image into a compact 256-color palette PNG (valid PNG magic bytes `iVBORw0KGgo`).
fn encode_quantized_png(img: &DynamicImage) -> Result<Vec<u8>, String> {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let pixels = rgba.as_raw();
    // Sample factor 10 balances speed and crispness for UI screenshots/generated artwork.
    let nq = NeuQuant::new(10, 256, pixels);
    let mut indices = Vec::with_capacity((w * h) as usize);
    for px in pixels.chunks_exact(4) {
        indices.push(nq.index_of(px) as u8);
    }
    let palette_rgba = nq.color_map_rgba();
    let mut rgb_palette = Vec::with_capacity(256 * 3);
    let mut trns = Vec::with_capacity(256);
    let mut has_alpha = false;
    for chunk in palette_rgba.chunks_exact(4) {
        rgb_palette.push(chunk[0]);
        rgb_palette.push(chunk[1]);
        rgb_palette.push(chunk[2]);
        trns.push(chunk[3]);
        if chunk[3] < 255 {
            has_alpha = true;
        }
    }

    // Write indexed PNG directly using standard PNG chunks for maximum compactness.
    // Fallback to standard RGB PngEncoder if needed, or encode via `png` chunk format via image's RGB8.
    // Wait: image 0.25's PngEncoder takes RGB8/RGBA8 directly; let's build a minimal valid indexed PNG or use quantized RGB8!
    // Actually, encoding the palette-mapped RGB8 with Best compression + Adaptive filter shrinks PNGs dramatically,
    // AND true indexed PNG (color_type=3) is ~3x smaller than RGB8! Let's write standard indexed PNG bytes cleanly!
    let _ = has_alpha;
    write_indexed_png(w, h, &rgb_palette, &trns, has_alpha, &indices)
}

fn write_indexed_png(
    width: u32,
    height: u32,
    rgb_palette: &[u8],
    trns: &[u8],
    has_alpha: bool,
    indices: &[u8],
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::High);
        encoder.set_palette(rgb_palette);
        if has_alpha {
            encoder.set_trns(trns);
        }
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(indices).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

fn transcode_data_uri_impl(uri: &str, max_dim: u32, jpeg_quality: u8) -> Result<String, String> {
    let (_, b64) = uri
        .split_once(";base64,")
        .ok_or_else(|| "missing base64 marker".to_string())?;
    let raw = B64.decode(b64.trim()).map_err(|e| e.to_string())?;
    let img = image::load_from_memory(&raw).map_err(|e| e.to_string())?;
    let resized = resize_if_needed(img, max_dim);
    let jpg_bytes = encode_jpeg(&resized, jpeg_quality)?;
    Ok(format!("data:image/jpeg;base64,{}", B64.encode(&jpg_bytes)))
}

/// Quantize standalone PNG bytes in-place into a compact 8-bit indexed PNG (keeping valid PNG format).
/// Returns `Ok(new_bytes)` only when decoded successfully.
pub fn quantize_png_bytes(raw: &[u8], max_dim: u32) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(raw).map_err(|e| e.to_string())?;
    let resized = resize_if_needed(img, max_dim);
    encode_quantized_png(&resized)
}

/// Recompress standalone JPEG bytes with optional max dimension downscale.
pub fn recompress_jpeg_bytes(raw: &[u8], max_dim: u32, quality: u8) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(raw).map_err(|e| e.to_string())?;
    let resized = resize_if_needed(img, max_dim);
    encode_jpeg(&resized, quality)
}

fn transcode_raw_b64_impl(
    b64: &str,
    fmt: RawImageFormat,
    max_dim: u32,
    jpeg_quality: u8,
) -> Result<String, String> {
    let raw = B64.decode(b64.trim()).map_err(|e| e.to_string())?;
    let img = image::load_from_memory(&raw).map_err(|e| e.to_string())?;
    let resized = resize_if_needed(img, max_dim);
    let out_bytes = match fmt {
        RawImageFormat::Png => encode_quantized_png(&resized)?,
        RawImageFormat::Jpeg => encode_jpeg(&resized, jpeg_quality)?,
    };
    Ok(B64.encode(&out_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn make_noisy_png_bytes(w: u32, h: u32) -> Vec<u8> {
        let mut img = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let r = ((x.wrapping_mul(37) ^ y.wrapping_mul(17)) & 0xff) as u8;
                let g = ((x.wrapping_mul(13) + y.wrapping_mul(29)) & 0xff) as u8;
                let b = ((x ^ y) & 0xff) as u8;
                img.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
        let mut buf = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }

    #[test]
    fn transcodes_data_uri_to_smaller_valid_jpeg() {
        let png = make_noisy_png_bytes(1024, 1024);
        let uri = format!("data:image/png;base64,{}", B64.encode(&png));
        let mut tx = ImageTranscoder::new(512, 65);
        let (out, changed) = tx.transform_data_uri(&uri, ImageTransformAction::Thumbnail);
        assert!(changed);
        assert!(out.starts_with("data:image/jpeg;base64,"));
        assert!(out.len() < uri.len() / 4, "expected >4x shrink");
        // Verify valid decodable image
        let (_, b64) = out.split_once(";base64,").unwrap();
        let decoded = image::load_from_memory(&B64.decode(b64).unwrap()).unwrap();
        assert!(decoded.width() <= 512 && decoded.height() <= 512);

        // KeepOriginal must preserve byte-for-byte
        let (kept, kept_changed) = tx.transform_data_uri(&uri, ImageTransformAction::KeepOriginal);
        assert!(!kept_changed);
        assert_eq!(kept, uri);
    }

    #[test]
    fn transcodes_raw_b64_png_preserving_png_magic_bytes() {
        let png = make_noisy_png_bytes(1024, 1024);
        let raw_b64 = B64.encode(&png);
        assert_eq!(detect_raw_b64_image(&raw_b64), Some(RawImageFormat::Png));
        let mut tx = ImageTranscoder::new(512, 65);
        let (out, changed) =
            tx.transform_raw_b64(&raw_b64, RawImageFormat::Png, ImageTransformAction::Thumbnail);
        assert!(changed);
        assert!(
            out.starts_with("iVBORw0KGgo"),
            "raw PNG must preserve valid PNG magic bytes!"
        );
        assert!(out.len() < raw_b64.len() / 2);
        let decoded = image::load_from_memory(&B64.decode(&out).unwrap()).unwrap();
        assert!(decoded.width() <= 512);
    }
}
