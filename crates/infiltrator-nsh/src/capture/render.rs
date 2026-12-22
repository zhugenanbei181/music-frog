//! The offscreen renderer readback a capture frame compares against.
//!
//! The compositor screenshot is what a user sees; this is what the product
//! itself painted, rendered through the same GSK renderer the compositor
//! frame comes from. Keeping the two apart is what lets a receipt describe
//! the geometry that drew the pixels, instead of describing a window's
//! compositor decoration.

use nsh_platform_linux::gtk4::{self, gdk, graphene, prelude::*};

/// The pixels one settled frame really painted.
#[derive(Clone)]
pub(super) struct RenderedFrame {
    pub(super) png: Vec<u8>,
    pub(super) pixels: Vec<u8>,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) stride: usize,
}

impl RenderedFrame {
    /// Whether two readbacks painted the same pixels.
    pub(super) fn same_pixels(&self, other: &Self) -> bool {
        self.width == other.width
            && self.height == other.height
            && self.stride == other.stride
            && self.pixels == other.pixels
    }
}

const BYTES_PER_PIXEL: usize = 4;

/// Render the window's child widget tree through the same GSK renderer the
/// compositor frame comes from. This is the native renderer readback that
/// `rendered_frame.py` compares with the compositor screenshot.
pub(super) fn render_frame(window: &gtk4::Window) -> Result<RenderedFrame, String> {
    let child = window.child().ok_or("the capture window shows nothing")?;
    let scale_factor = window.scale_factor();
    if scale_factor != 1 {
        return Err(format!(
            "capture window scale factor {scale_factor} is unsupported; expected 1"
        ));
    }
    window.allocate(window.width(), window.height(), -1, None);
    let (w, h) = (child.width(), child.height());
    if w <= 0 || h <= 0 {
        return Err(format!("capture content has invalid size {w}x{h}"));
    }
    let snapshot = gtk4::Snapshot::new();
    let origin = child
        .compute_point(window, &graphene::Point::zero())
        .unwrap_or_else(graphene::Point::zero);
    snapshot.translate(&graphene::Point::new(-origin.x(), -origin.y()));
    window.snapshot_child(&child, &snapshot);
    let node = snapshot
        .to_node()
        .ok_or("the capture window rendered an empty scene")?;
    let renderer = window.renderer().ok_or("the window has no renderer")?;
    let (pw, ph) = (w as f32, h as f32);
    let viewport = graphene::Rect::new(0.0, 0.0, pw, ph);
    let texture = renderer.render_texture(&node, Some(&viewport));
    let texture_width = u32::try_from(texture.width())
        .ok()
        .filter(|width| *width > 0)
        .ok_or_else(|| format!("rendered texture has invalid width {}", texture.width()))?;
    let texture_height = u32::try_from(texture.height())
        .ok()
        .filter(|height| *height > 0)
        .ok_or_else(|| format!("rendered texture has invalid height {}", texture.height()))?;
    if (texture_width, texture_height) != (w as u32, h as u32) {
        return Err(format!(
            "rendered texture is {texture_width}x{texture_height}, expected {}x{}",
            w as u32, h as u32
        ));
    }
    let mut downloader = gdk::TextureDownloader::new(&texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    if downloader.format() != gdk::MemoryFormat::R8g8b8a8 {
        return Err(format!(
            "rendered texture format {:?} is not R8g8b8a8",
            downloader.format()
        ));
    }
    let (pixel_bytes, stride) = downloader.download_bytes();
    let pixel_slice: &[u8] = pixel_bytes.as_ref();
    let row_bytes = (texture_width as usize)
        .checked_mul(BYTES_PER_PIXEL)
        .ok_or("rendered texture row size overflow")?;
    if stride < row_bytes {
        return Err(format!(
            "rendered texture stride {stride} is smaller than row size {row_bytes}"
        ));
    }
    let required = stride
        .checked_mul(texture_height as usize)
        .ok_or("rendered texture pixel size overflow")?;
    if pixel_slice.len() < required {
        return Err(format!(
            "rendered texture pixels {} are shorter than stride*height {required}",
            pixel_slice.len()
        ));
    }
    let png = texture.save_to_png_bytes().to_vec();
    if png_size(&png) != Some((texture_width, texture_height)) {
        return Err(format!(
            "rendered PNG dimensions {:?} do not match {texture_width}x{texture_height}",
            png_size(&png)
        ));
    }
    Ok(RenderedFrame {
        png,
        pixels: pixel_slice.to_vec(),
        width: texture_width,
        height: texture_height,
        stride,
    })
}

fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((width, height))
}
