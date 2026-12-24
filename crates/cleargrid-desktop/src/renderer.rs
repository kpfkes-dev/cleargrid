#![forbid(unsafe_code)]

//! Lightweight native CPU framebuffer renderer (`softbuffer` + `fontdue`).
//! Zero GPU driver runtime overhead — keeps idle RAM far under 40 MB while
//! sustaining well over 120 FPS for 2D spreadsheet grids.

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;

use fontdue::{Font, FontSettings};
use softbuffer::{Context, Surface};
use winit::window::Window;

const FONT_PX: f32 = 14.0;

struct GlyphBitmap {
    width: usize,
    height: usize,
    xmin: i32,
    ymin: i32,
    advance: f32,
    alpha: Vec<u8>,
}

pub struct FrameRenderer {
    _context: Context<Arc<Window>>,
    surface: Surface<Arc<Window>, Arc<Window>>,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f32,
    font: Option<Font>,
    glyphs: HashMap<char, GlyphBitmap>,
}

impl FrameRenderer {
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let scale_factor = window.scale_factor() as f32;
        let context = Context::new(window.clone()).map_err(|e| format!("softbuffer ctx: {e}"))?;
        let mut surface =
            Surface::new(&context, window).map_err(|e| format!("softbuffer surface: {e}"))?;
        let width = size.width.max(1);
        let height = size.height.max(1);
        surface
            .resize(
                NonZeroU32::new(width).unwrap(),
                NonZeroU32::new(height).unwrap(),
            )
            .map_err(|e| format!("softbuffer resize: {e}"))?;

        Ok(Self {
            _context: context,
            surface,
            width,
            height,
            scale_factor,
            font: load_system_font(),
            glyphs: HashMap::new(),
        })
    }

    pub fn resize(&mut self, width: u32, height: u32, scale_factor: f32) {
        if width > 0 && height > 0 {
            self.width = width;
            self.height = height;
            self.scale_factor = scale_factor;
            if let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) {
                let _ = self.surface.resize(w, h);
            }
        }
    }

    pub fn logical_size(&self) -> (f32, f32) {
        (
            self.width as f32 / self.scale_factor,
            self.height as f32 / self.scale_factor,
        )
    }

    pub fn draw<F>(&mut self, mut draw_fn: F) -> Result<(), String>
    where
        F: FnMut(&mut Canvas<'_>),
    {
        let mut buffer = self
            .surface
            .buffer_mut()
            .map_err(|e| format!("buffer_mut: {e}"))?;
        buffer.fill(0x00FF_FFFF); // white background

        let mut canvas = Canvas {
            buf: &mut buffer,
            bw: self.width as i32,
            bh: self.height as i32,
            sf: self.scale_factor.clamp(1.0, 2.5),
            font: self.font.as_ref(),
            glyphs: &mut self.glyphs,
        };
        draw_fn(&mut canvas);

        buffer.present().map_err(|e| format!("present: {e}"))
    }
}

pub struct Canvas<'a> {
    buf: &'a mut [u32],
    bw: i32,
    bh: i32,
    sf: f32,
    font: Option<&'a Font>,
    glyphs: &'a mut HashMap<char, GlyphBitmap>,
}

impl<'a> Canvas<'a> {
    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, rgb: u32, alpha: u8) {
        let x0 = (x * self.sf).round() as i32;
        let y0 = (y * self.sf).round() as i32;
        let x1 = ((x + w) * self.sf).round() as i32;
        let y1 = ((y + h) * self.sf).round() as i32;

        let cx0 = x0.max(0);
        let cy0 = y0.max(0);
        let cx1 = x1.min(self.bw);
        let cy1 = y1.min(self.bh);
        if cx0 >= cx1 || cy0 >= cy1 {
            return;
        }

        if alpha == 255 {
            for py in cy0..cy1 {
                let row = (py * self.bw) as usize;
                self.buf[row + cx0 as usize..row + cx1 as usize].fill(rgb);
            }
        } else {
            let sr = ((rgb >> 16) & 0xFF) as u32;
            let sg = ((rgb >> 8) & 0xFF) as u32;
            let sb = (rgb & 0xFF) as u32;
            let a = u32::from(alpha);
            let inv = 255 - a;
            for py in cy0..cy1 {
                let row = (py * self.bw) as usize;
                for px in cx0..cx1 {
                    let idx = row + px as usize;
                    let dst = self.buf[idx];
                    let dr = (dst >> 16) & 0xFF;
                    let dg = (dst >> 8) & 0xFF;
                    let db = dst & 0xFF;
                    let r = (sr * a + dr * inv) / 255;
                    let g = (sg * a + dg * inv) / 255;
                    let b = (sb * a + db * inv) / 255;
                    self.buf[idx] = (r << 16) | (g << 8) | b;
                }
            }
        }
    }

    pub fn draw_text(&mut self, text: &str, x: f32, baseline_y: f32, max_x: f32, rgb: u32) {
        let Some(font) = self.font else {
            return;
        };
        let px_size = FONT_PX * self.sf;
        let max_px = (max_x * self.sf) as i32;
        let mut pen_x = x * self.sf;
        let base_y = baseline_y * self.sf;

        let sr = ((rgb >> 16) & 0xFF) as u32;
        let sg = ((rgb >> 8) & 0xFF) as u32;
        let sb = (rgb & 0xFF) as u32;

        for ch in text.chars() {
            if pen_x as i32 >= max_px {
                break;
            }
            let glyph = self.glyphs.entry(ch).or_insert_with(|| {
                let (m, bitmap) = font.rasterize(ch, px_size);
                GlyphBitmap {
                    width: m.width,
                    height: m.height,
                    xmin: m.xmin,
                    ymin: m.ymin,
                    advance: m.advance_width,
                    alpha: bitmap,
                }
            });

            if glyph.width > 0 && glyph.height > 0 {
                let gx0 = pen_x.round() as i32 + glyph.xmin;
                let gy0 = base_y.round() as i32 - glyph.ymin - glyph.height as i32;

                for row in 0..glyph.height {
                    let py = gy0 + row as i32;
                    if py < 0 || py >= self.bh {
                        continue;
                    }
                    let buf_row = (py * self.bw) as usize;
                    let g_row = row * glyph.width;
                    for col in 0..glyph.width {
                        let px = gx0 + col as i32;
                        if px < 0 || px >= self.bw || px >= max_px {
                            continue;
                        }
                        let a = u32::from(glyph.alpha[g_row + col]);
                        if a == 0 {
                            continue;
                        }
                        let idx = buf_row + px as usize;
                        if a == 255 {
                            self.buf[idx] = rgb;
                        } else {
                            let inv = 255 - a;
                            let dst = self.buf[idx];
                            let dr = (dst >> 16) & 0xFF;
                            let dg = (dst >> 8) & 0xFF;
                            let db = dst & 0xFF;
                            let r = (sr * a + dr * inv) / 255;
                            let g = (sg * a + dg * inv) / 255;
                            let b = (sb * a + db * inv) / 255;
                            self.buf[idx] = (r << 16) | (g << 8) | b;
                        }
                    }
                }
            }
            pen_x += glyph.advance;
        }
    }
}

fn load_system_font() -> Option<Font> {
    let candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\calibri.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/System/Library/Fonts/SFNS.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(font) = Font::from_bytes(bytes, FontSettings::default()) {
                return Some(font);
            }
        }
    }
    None
}
