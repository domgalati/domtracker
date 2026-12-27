//! Crisp 5x7 ASCII + 3x5 micro pixel fonts and software RGBA8888 framebuffer (320x240).

pub const FB_W: usize = 320;
pub const FB_H: usize = 240;
pub const CELL_W: usize = 6;
pub const CELL_H: usize = 10;
pub const COLS: usize = FB_W / CELL_W; // 53
pub const ROWS: usize = FB_H / CELL_H; // 24

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);

pub mod theme {
    use super::Color;
    // Refined matte hardware OLED/IPS palette (high legibility, low visual noise)
    pub const BG: Color = Color(10, 11, 15);
    pub const BG_BAR: Color = Color(14, 16, 22);
    pub const BG_CARD: Color = Color(13, 15, 21);
    pub const BG_ROW_ALT: Color = Color(14, 16, 22);
    pub const FG: Color = Color(224, 229, 238);
    pub const FG_DIM: Color = Color(80, 89, 108);
    pub const FG_MUTED: Color = Color(52, 59, 74);
    pub const FG_HEADER: Color = Color(116, 212, 238);
    pub const ACCENT: Color = Color(240, 188, 92);
    pub const ACCENT_2: Color = Color(118, 220, 164);
    pub const FX_COLOR: Color = Color(236, 128, 170);
    pub const CURSOR_BG: Color = Color(46, 112, 212);
    pub const CURSOR_FG: Color = Color(255, 255, 255);
    pub const PLAYHEAD: Color = Color(108, 232, 160);
    pub const MUTED: Color = Color(224, 92, 108);
    pub const SCOPE_TRACE: Color = Color(48, 168, 162);
    pub const SCOPE_FILL: Color = Color(24, 72, 76);
    pub const BORDER: Color = Color(30, 36, 48);
    pub const BORDER_HI: Color = Color(54, 66, 88);
}

pub struct Framebuffer {
    pub pixels: Vec<u8>, // RGBA8888, length FB_W * FB_H * 4
}

impl Default for Framebuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl Framebuffer {
    pub fn new() -> Self {
        Self {
            pixels: vec![0; FB_W * FB_H * 4],
        }
    }

    pub fn clear(&mut self, c: Color) {
        for px in self.pixels.chunks_exact_mut(4) {
            px[0] = c.0;
            px[1] = c.1;
            px[2] = c.2;
            px[3] = 255;
        }
    }

    #[inline]
    pub fn set_pixel(&mut self, x: usize, y: usize, c: Color) {
        if x < FB_W && y < FB_H {
            let idx = (y * FB_W + x) * 4;
            self.pixels[idx] = c.0;
            self.pixels[idx + 1] = c.1;
            self.pixels[idx + 2] = c.2;
            self.pixels[idx + 3] = 255;
        }
    }

    /// Alpha-blends `c` onto the existing pixel (`alpha` in `0..=255`).
    #[inline]
    pub fn blend_pixel(&mut self, x: usize, y: usize, c: Color, alpha: u8) {
        if x < FB_W && y < FB_H {
            let idx = (y * FB_W + x) * 4;
            let a = alpha as u16;
            let inv = 255 - a;
            self.pixels[idx] = ((self.pixels[idx] as u16 * inv + c.0 as u16 * a) / 255) as u8;
            self.pixels[idx + 1] =
                ((self.pixels[idx + 1] as u16 * inv + c.1 as u16 * a) / 255) as u8;
            self.pixels[idx + 2] =
                ((self.pixels[idx + 2] as u16 * inv + c.2 as u16 * a) / 255) as u8;
            self.pixels[idx + 3] = 255;
        }
    }

    pub fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, c: Color) {
        let x_end = (x + w).min(FB_W);
        let y_end = (y + h).min(FB_H);
        for py in y..y_end {
            let row = py * FB_W * 4;
            for px in x..x_end {
                let idx = row + px * 4;
                self.pixels[idx] = c.0;
                self.pixels[idx + 1] = c.1;
                self.pixels[idx + 2] = c.2;
                self.pixels[idx + 3] = 255;
            }
        }
    }

    pub fn draw_rect_outline(&mut self, x: usize, y: usize, w: usize, h: usize, c: Color) {
        if w == 0 || h == 0 {
            return;
        }
        self.fill_rect(x, y, w, 1, c);
        self.fill_rect(x, y + h - 1, w, 1, c);
        self.fill_rect(x, y, 1, h, c);
        self.fill_rect(x + w - 1, y, 1, h, c);
    }

    pub fn draw_line_v(&mut self, x: usize, y0: usize, y1: usize, c: Color) {
        let lo = y0.min(y1).min(FB_H - 1);
        let hi = y0.max(y1).min(FB_H - 1);
        for y in lo..=hi {
            self.set_pixel(x, y, c);
        }
    }

    pub fn blend_line_v(&mut self, x: usize, y0: usize, y1: usize, c: Color, alpha: u8) {
        let lo = y0.min(y1).min(FB_H - 1);
        let hi = y0.max(y1).min(FB_H - 1);
        for y in lo..=hi {
            self.blend_pixel(x, y, c, alpha);
        }
    }

    pub fn draw_char_px(&mut self, px: usize, py: usize, ch: char, fg: Color, bg: Option<Color>) {
        if let Some(b) = bg {
            self.fill_rect(px, py.saturating_sub(1), CELL_W, 9, b);
        }
        let glyph = glyph_5x7(ch);
        for (gy, &bits) in glyph.iter().enumerate() {
            for gx in 0..5 {
                if (bits & (1 << (4 - gx))) != 0 {
                    self.set_pixel(px + gx, py + gy, fg);
                }
            }
        }
    }

    pub fn draw_str_px(&mut self, px: usize, py: usize, s: &str, fg: Color, bg: Option<Color>) {
        for (i, ch) in s.chars().enumerate() {
            let x = px + i * CELL_W;
            if x + 5 > FB_W {
                break;
            }
            self.draw_char_px(x, py, ch, fg, bg);
        }
    }

    pub fn draw_char(&mut self, col: usize, row: usize, ch: char, fg: Color, bg: Option<Color>) {
        let px = col * CELL_W;
        let py = row * CELL_H;
        if let Some(b) = bg {
            self.fill_rect(px, py, CELL_W, CELL_H, b);
        }
        let glyph = glyph_5x7(ch);
        for (gy, &bits) in glyph.iter().enumerate() {
            for gx in 0..5 {
                if (bits & (1 << (4 - gx))) != 0 {
                    self.set_pixel(px + gx, py + gy + 1, fg);
                }
            }
        }
    }

    pub fn draw_str(&mut self, col: usize, row: usize, s: &str, fg: Color, bg: Option<Color>) {
        for (i, ch) in s.chars().enumerate() {
            let c = col + i;
            if c >= COLS {
                break;
            }
            self.draw_char(c, row, ch, fg, bg);
        }
    }

    /// Ultra-crisp 3x5 micro glyph renderer for compact hardware badges & screen map nodes.
    pub fn draw_micro_char(&mut self, px: usize, py: usize, ch: char, fg: Color) {
        let g = glyph_3x5(ch);
        for (gy, &bits) in g.iter().enumerate() {
            for gx in 0..3 {
                if (bits & (1 << (2 - gx))) != 0 {
                    self.set_pixel(px + gx, py + gy, fg);
                }
            }
        }
    }
}

fn glyph_3x5(ch: char) -> [u8; 5] {
    match ch.to_ascii_uppercase() {
        'S' => [0b011, 0b100, 0b010, 0b001, 0b110],
        'C' => [0b011, 0b100, 0b100, 0b100, 0b011],
        'P' => [0b110, 0b101, 0b110, 0b100, 0b100],
        'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
        'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
        'G' => [0b011, 0b100, 0b101, 0b101, 0b011],
        'M' => [0b101, 0b111, 0b111, 0b101, 0b101],
        'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
        'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
        _ => [0; 5],
    }
}

/// Compact 5x7 uppercase/ASCII pixel font (each row uses the low 5 bits, MSB on left).
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '#' => [0x0A, 0x0A, 0x1F, 0x0A, 0x1F, 0x0A, 0x0A],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '?' => [0x0E, 0x11, 0x01, 0x06, 0x04, 0x00, 0x04],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '[' => [0x0E, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0E],
        ']' => [0x0E, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0E],
        '%' => [0x19, 0x19, 0x02, 0x04, 0x08, 0x13, 0x13],
        '*' => [0x00, 0x0A, 0x04, 0x1F, 0x04, 0x0A, 0x00],
        '>' => [0x10, 0x08, 0x04, 0x02, 0x04, 0x08, 0x10],
        '<' => [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        '|' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        _ => [0x00; 7],
    }
}
