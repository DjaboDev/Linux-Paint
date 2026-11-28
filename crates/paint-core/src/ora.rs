//! OpenRaster (`.ora`) multi-layer project format reader & writer.
//!
//! Follows the OpenRaster specification so `.ora` files saved by Linux Paint open seamlessly
//! in GIMP, Krita, MyPaint, Pinta, and vice versa.

use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use image::{DynamicImage, ImageFormat, RgbaImage};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::color::Rgba;
use crate::image_buf::{validate_dimensions, ImageBuffer, ImageError};
use crate::layers::{BlendMode, Layer};

const ORA_MIMETYPE: &[u8] = b"image/openraster";

/// Saves a multi-layer document in standard OpenRaster (`.ora`) format.
pub fn save_ora(
    path: &Path,
    width: u32,
    height: u32,
    layers: &[Layer],
    merged: &ImageBuffer,
) -> Result<(), ImageError> {
    validate_dimensions(width, height)?;
    let file = File::create(path)?;
    let mut zip = ZipWriter::new(file);

    // 1. `mimetype` MUST be the first entry and MUST be stored uncompressed (OpenRaster spec)
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("mimetype", stored)
        .map_err(|e| ImageError::Io(std::io::Error::other(e.to_string())))?;
    zip.write_all(ORA_MIMETYPE)?;

    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    // 2. Write `stack.xml` (OpenRaster lists layers top-to-bottom; our Vec is bottom-to-top)
    let mut xml = String::new();
    xml.push_str("<?xml version='1.0' encoding='UTF-8'?>\n");
    xml.push_str(&format!(
        "<image version=\"0.0.3\" w=\"{width}\" h=\"{height}\" xres=\"96\" yres=\"96\">\n"
    ));
    xml.push_str("  <stack>\n");
    for (rev_i, layer) in layers.iter().rev().enumerate() {
        let src = format!("data/layer-{rev_i}.png");
        let name = xml_escape(&layer.name);
        let opacity = format!("{:.4}", layer.opacity.min(100) as f32 / 100.0);
        let visibility = if layer.visible { "visible" } else { "hidden" };
        let comp_op = layer.blend_mode.ora_composite_op();
        xml.push_str(&format!(
            "    <layer name=\"{name}\" src=\"{src}\" x=\"0\" y=\"0\" opacity=\"{opacity}\" visibility=\"{visibility}\" composite-op=\"{comp_op}\" />\n"
        ));
    }
    xml.push_str("  </stack>\n");
    xml.push_str("</image>\n");

    zip.start_file("stack.xml", deflated)
        .map_err(|e| ImageError::Io(std::io::Error::other(e.to_string())))?;
    zip.write_all(xml.as_bytes())?;

    // 3. Write individual layer PNGs
    for (rev_i, layer) in layers.iter().rev().enumerate() {
        let png_bytes = encode_png(&layer.image)?;
        let entry = format!("data/layer-{rev_i}.png");
        zip.start_file(&entry, deflated)
            .map_err(|e| ImageError::Io(std::io::Error::other(e.to_string())))?;
        zip.write_all(&png_bytes)?;
    }

    // 4. Write `mergedimage.png`
    let merged_png = encode_png(merged)?;
    zip.start_file("mergedimage.png", deflated)
        .map_err(|e| ImageError::Io(std::io::Error::other(e.to_string())))?;
    zip.write_all(&merged_png)?;

    // 5. Write `Thumbnails/thumbnail.png` (max 256×256 preserving aspect ratio)
    let thumb = make_thumbnail(merged, 256)?;
    let thumb_png = encode_png(&thumb)?;
    zip.start_file("Thumbnails/thumbnail.png", deflated)
        .map_err(|e| ImageError::Io(std::io::Error::other(e.to_string())))?;
    zip.write_all(&thumb_png)?;

    zip.finish()
        .map_err(|e| ImageError::Io(std::io::Error::other(e.to_string())))?;
    Ok(())
}

/// Loads an OpenRaster (`.ora`) project and returns `(width, height, bottom_to_top_layers)`.
pub fn load_ora(path: &Path) -> Result<(u32, u32, Vec<Layer>), ImageError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| ImageError::Io(std::io::Error::other(format!("Invalid .ora archive: {e}"))))?;

    let mut stack_xml = String::new();
    {
        let mut stack_file = archive
            .by_name("stack.xml")
            .map_err(|e| ImageError::Io(std::io::Error::other(format!("Missing stack.xml: {e}"))))?;
        stack_file.read_to_string(&mut stack_xml)?;
    }

    let parsed = parse_stack_xml(&stack_xml)?;
    validate_dimensions(parsed.width, parsed.height)?;

    let mut top_to_bottom: Vec<Layer> = Vec::with_capacity(parsed.layers.len());
    let mut next_id = 1u64;

    for spec in parsed.layers {
        let mut bytes = Vec::new();
        let entry = archive.by_name(&spec.src).map_err(|e| {
            ImageError::Io(std::io::Error::other(format!(
                "Missing layer image '{}': {e}",
                spec.src
            )))
        });
        let Ok(mut f) = entry else {
            continue;
        };
        f.read_to_end(&mut bytes)?;
        let decoded = decode_png(&bytes)?;

        // Place decoded layer onto a canvas-sized buffer respecting OpenRaster (x, y) offsets
        let img = if decoded.width() == parsed.width
            && decoded.height() == parsed.height
            && spec.x == 0
            && spec.y == 0
        {
            decoded
        } else {
            let mut canvas = ImageBuffer::blank(parsed.width, parsed.height, Rgba::TRANSPARENT);
            canvas.copy_from(&decoded, spec.x, spec.y);
            canvas
        };

        let mut layer = Layer::new(next_id, spec.name, img);
        next_id += 1;
        layer.visible = spec.visible;
        layer.opacity = spec.opacity;
        layer.blend_mode = spec.blend_mode;
        top_to_bottom.push(layer);
    }

    // Fallback to `mergedimage.png` if stack had no readable layers
    if top_to_bottom.is_empty()
        && let Ok(mut f) = archive.by_name("mergedimage.png")
    {
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes)?;
        let img = decode_png(&bytes)?;
        let w = img.width();
        let h = img.height();
        return Ok((w, h, vec![Layer::new(1, "Background", img)]));
    }

    if top_to_bottom.is_empty() {
        return Err(ImageError::Io(std::io::Error::other(
            "OpenRaster file contains no layers",
        )));
    }

    // Convert from OpenRaster top-to-bottom order to Document bottom-to-top order
    top_to_bottom.reverse();
    Ok((parsed.width, parsed.height, top_to_bottom))
}

fn encode_png(buf: &ImageBuffer) -> Result<Vec<u8>, ImageError> {
    let rgba = RgbaImage::from_raw(buf.width(), buf.height(), buf.data().to_vec())
        .ok_or_else(|| ImageError::InvalidDimensions(buf.width(), buf.height()))?;
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(rgba).write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

fn decode_png(bytes: &[u8]) -> Result<ImageBuffer, ImageError> {
    let dyn_img = image::load_from_memory(bytes)?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    ImageBuffer::from_rgba(w, h, rgba.into_raw())
}

fn make_thumbnail(img: &ImageBuffer, max_side: u32) -> Result<ImageBuffer, ImageError> {
    let (w, h) = (img.width(), img.height());
    if w <= max_side && h <= max_side {
        return Ok(img.clone());
    }
    let scale = (max_side as f32 / w as f32).min(max_side as f32 / h as f32);
    let tw = (w as f32 * scale).round().max(1.0) as u32;
    let th = (h as f32 * scale).round().max(1.0) as u32;
    img.resize_scaled(tw, th)
}

struct ParsedOraLayer {
    name: String,
    src: String,
    x: i32,
    y: i32,
    opacity: u8,
    visible: bool,
    blend_mode: BlendMode,
}

struct ParsedOraStack {
    width: u32,
    height: u32,
    layers: Vec<ParsedOraLayer>,
}

fn parse_stack_xml(xml: &str) -> Result<ParsedOraStack, ImageError> {
    let mut width = 0u32;
    let mut height = 0u32;
    let mut layers = Vec::new();
    let mut idx = 0usize;
    let bytes = xml.as_bytes();

    while idx < bytes.len() {
        let Some(lt) = xml[idx..].find('<') else {
            break;
        };
        let start = idx + lt + 1;
        let Some(gt_rel) = xml[start..].find('>') else {
            break;
        };
        let tag_body = xml[start..start + gt_rel].trim();
        idx = start + gt_rel + 1;

        if tag_body.starts_with('?') || tag_body.starts_with('!') || tag_body.starts_with('/') {
            continue;
        }
        let body = tag_body.trim_end_matches('/').trim();
        let tag_name = body
            .split(|c: char| c.is_ascii_whitespace())
            .next()
            .unwrap_or("");
        let attrs_str = body[tag_name.len()..].trim();

        if tag_name == "image" {
            let attrs = parse_xml_attrs(attrs_str);
            for (k, v) in attrs {
                if k == "w" {
                    width = v.parse().unwrap_or(0);
                } else if k == "h" {
                    height = v.parse().unwrap_or(0);
                }
            }
        } else if tag_name == "layer" {
            let attrs = parse_xml_attrs(attrs_str);
            let mut name = format!("Layer {}", layers.len() + 1);
            let mut src = String::new();
            let mut x = 0i32;
            let mut y = 0i32;
            let mut opacity = 100u8;
            let mut visible = true;
            let mut blend_mode = BlendMode::Normal;

            for (k, v) in attrs {
                match k.as_str() {
                    "name" => name = xml_unescape(&v),
                    "src" => src = xml_unescape(&v),
                    "x" => x = v.parse().unwrap_or(0),
                    "y" => y = v.parse().unwrap_or(0),
                    "opacity" => {
                        if let Ok(f) = v.parse::<f32>() {
                            opacity = (f * 100.0).round().clamp(0.0, 100.0) as u8;
                        }
                    }
                    "visibility" => visible = v.trim() != "hidden",
                    "composite-op" => blend_mode = BlendMode::from_ora_composite_op(&v),
                    _ => {}
                }
            }
            if !src.is_empty() {
                layers.push(ParsedOraLayer {
                    name,
                    src,
                    x,
                    y,
                    opacity,
                    visible,
                    blend_mode,
                });
            }
        }
    }

    if width == 0 || height == 0 {
        return Err(ImageError::InvalidDimensions(width, height));
    }

    Ok(ParsedOraStack {
        width,
        height,
        layers,
    })
}

fn parse_xml_attrs(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_ascii_whitespace() {
            i += 1;
        }
        let key_start = i;
        while i < chars.len() && chars[i] != '=' && !chars[i].is_ascii_whitespace() {
            i += 1;
        }
        if key_start == i {
            break;
        }
        let key: String = chars[key_start..i].iter().collect();
        while i < chars.len() && (chars[i].is_ascii_whitespace() || chars[i] == '=') {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let quote = chars[i];
        if quote != '"' && quote != '\'' {
            break;
        }
        i += 1;
        let val_start = i;
        while i < chars.len() && chars[i] != quote {
            i += 1;
        }
        let val: String = chars[val_start..i].iter().collect();
        if i < chars.len() && chars[i] == quote {
            i += 1;
        }
        out.push((key, val));
    }
    out
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn xml_unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}
