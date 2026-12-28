//! Crisp 5x7 ASCII pixel font, switchable editorial hardware themes, and 320x240 RGBA framebuffer.

pub const FB_W: usize = 320;
pub const FB_H: usize = 240;
pub const CELL_W: usize = 6;
pub const CELL_H: usize = 10;
pub const COLS: usize = FB_W / CELL_W; // 53
pub const ROWS: usize = FB_H / CELL_H; // 24

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeId {
    #[default]
    Wave,
    Linen,
    Cream,
    Dawn,
    Reef,
    Braun,
}

impl ThemeId {
    pub const ALL: [ThemeId; 6] = [
        ThemeId::Wave,
        ThemeId::Linen,
        ThemeId::Cream,
        ThemeId::Dawn,
        ThemeId::Reef,
        ThemeId::Braun,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ThemeId::Wave => "WAVE",
            ThemeId::Linen => "LINEN",
            ThemeId::Cream => "CREAM",
            ThemeId::Dawn => "DAWN",
            ThemeId::Reef => "REEF",
            ThemeId::Braun => "BRAUN",
        }
    }

    pub fn step(self, delta: i32) -> Self {
        let len = Self::ALL.len() as i32;
        let idx = Self::ALL.iter().position(|&t| t == self).unwrap_or(0) as i32;
        Self::ALL[(idx + delta).rem_euclid(len) as usize]
    }

    pub fn palette(self) -> Theme {
        match self {
            // Roller Wave (Kanagawa-inspired warm sumi-ink + sand gold)
            ThemeId::Wave => Theme {
                bg: Color(22, 22, 29),
                panel: Color(31, 31, 40),
                row_alt: Color(28, 28, 37),
                border: Color(56, 56, 70),
                border_hi: Color(86, 86, 106),
                fg: Color(220, 215, 186),
                dim: Color(122, 120, 110),
                faint: Color(68, 66, 78),
                accent: Color(230, 195, 132),
                on_accent: Color(22, 22, 29),
                cyan: Color(127, 180, 202),
                green: Color(152, 187, 108),
                pink: Color(165, 138, 202),
                orange: Color(230, 152, 102),
                red: Color(232, 92, 92),
                wave_trace: Color(127, 180, 202),
                wave_fill: Color(64, 104, 124),
                disq_bg: Color(82, 38, 44),
                disq_fg: Color(200, 135, 142),
            },
            // Roller Linen (Daylight-readable warm paper + deep petrol teal)
            ThemeId::Linen => Theme {
                bg: Color(230, 223, 208),
                panel: Color(244, 240, 230),
                row_alt: Color(237, 232, 220),
                border: Color(184, 177, 164),
                border_hi: Color(142, 136, 124),
                fg: Color(28, 24, 20),
                dim: Color(108, 102, 93),
                faint: Color(178, 171, 158),
                accent: Color(24, 120, 108),
                on_accent: Color(255, 255, 255),
                cyan: Color(24, 120, 108),
                green: Color(46, 128, 80),
                pink: Color(112, 72, 144),
                orange: Color(160, 108, 20),
                red: Color(184, 56, 48),
                wave_trace: Color(24, 120, 108),
                wave_fill: Color(140, 194, 184),
                disq_bg: Color(214, 184, 180),
                disq_fg: Color(130, 62, 58),
            },
            // Roller Cream (Gruvbox warm parchment + burnt sienna)
            ThemeId::Cream => Theme {
                bg: Color(235, 219, 178),
                panel: Color(251, 241, 199),
                row_alt: Color(242, 229, 188),
                border: Color(190, 177, 146),
                border_hi: Color(152, 139, 114),
                fg: Color(60, 56, 54),
                dim: Color(116, 108, 94),
                faint: Color(186, 173, 142),
                accent: Color(175, 58, 3),
                on_accent: Color(251, 241, 199),
                cyan: Color(7, 102, 120),
                green: Color(121, 116, 14),
                pink: Color(143, 63, 113),
                orange: Color(181, 118, 20),
                red: Color(157, 0, 6),
                wave_trace: Color(175, 58, 3),
                wave_fill: Color(214, 168, 128),
                disq_bg: Color(218, 182, 166),
                disq_fg: Color(138, 54, 42),
            },
            // Roller Dawn (Rosé Pine Dawn soft paper + dusty rose)
            ThemeId::Dawn => Theme {
                bg: Color(242, 233, 225),
                panel: Color(255, 250, 243),
                row_alt: Color(250, 244, 237),
                border: Color(202, 194, 198),
                border_hi: Color(164, 155, 168),
                fg: Color(87, 82, 121),
                dim: Color(137, 130, 154),
                faint: Color(194, 186, 194),
                accent: Color(180, 99, 122),
                on_accent: Color(255, 250, 243),
                cyan: Color(40, 105, 131),
                green: Color(86, 148, 159),
                pink: Color(144, 122, 169),
                orange: Color(215, 130, 126),
                red: Color(180, 99, 122),
                wave_trace: Color(86, 148, 159),
                wave_fill: Color(186, 212, 216),
                disq_bg: Color(224, 196, 202),
                disq_fg: Color(148, 84, 102),
            },
            // Roller Reef (Deep ocean teal + coral & seafoam)
            ThemeId::Reef => Theme {
                bg: Color(3, 22, 29),
                panel: Color(6, 31, 41),
                row_alt: Color(7, 37, 48),
                border: Color(15, 70, 89),
                border_hi: Color(30, 104, 128),
                fg: Color(232, 246, 243),
                dim: Color(102, 152, 168),
                faint: Color(26, 74, 88),
                accent: Color(239, 71, 111),
                on_accent: Color(26, 3, 9),
                cyan: Color(31, 160, 204),
                green: Color(6, 214, 160),
                pink: Color(255, 209, 102),
                orange: Color(255, 178, 92),
                red: Color(239, 71, 111),
                wave_trace: Color(6, 214, 160),
                wave_fill: Color(10, 98, 86),
                disq_bg: Color(72, 24, 38),
                disq_fg: Color(192, 118, 136),
            },
            // Braun / Industrial Minimal (Matte graphite + safety orange)
            ThemeId::Braun => Theme {
                bg: Color(20, 20, 20),
                panel: Color(29, 29, 29),
                row_alt: Color(25, 25, 25),
                border: Color(52, 52, 52),
                border_hi: Color(88, 88, 88),
                fg: Color(235, 235, 235),
                dim: Color(122, 122, 122),
                faint: Color(64, 64, 64),
                accent: Color(240, 90, 40),
                on_accent: Color(20, 20, 20),
                cyan: Color(204, 212, 220),
                green: Color(100, 200, 130),
                pink: Color(232, 168, 74),
                orange: Color(240, 120, 62),
                red: Color(240, 90, 40),
                wave_trace: Color(240, 90, 40),
                wave_fill: Color(110, 48, 28),
                disq_bg: Color(72, 34, 28),
                disq_fg: Color(190, 120, 108),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub bg: Color,
    pub panel: Color,
    pub row_alt: Color,
    pub border: Color,
    pub border_hi: Color,
    pub fg: Color,
    pub dim: Color,
    pub faint: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub cyan: Color,
    pub green: Color,
    pub pink: Color,
    pub orange: Color,
    pub red: Color,
    pub wave_trace: Color,
    pub wave_fill: Color,
    pub disq_bg: Color,
    pub disq_fg: Color,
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

    pub fn blend_rect(&mut self, x: usize, y: usize, w: usize, h: usize, c: Color, alpha: u8) {
        for py in y..y + h {
            for px in x..x + w {
                self.blend_pixel(px, py, c, alpha);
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

    /// Bresenham line for crisp envelope curves inside the Split Lookahead pane.
    pub fn draw_line(&mut self, mut x0: i32, mut y0: i32, x1: i32, y1: i32, c: Color) {
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            if x0 >= 0 && y0 >= 0 {
                self.set_pixel(x0 as usize, y0 as usize, c);
            }
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    /// Roller-style segmented block meter (`■■■■□□□□`).
    pub fn draw_blocks(
        &mut self,
        x: usize,
        y: usize,
        cells: usize,
        frac: f32,
        cell_w: usize,
        h: usize,
        on: Color,
        off: Color,
    ) {
        let lit = ((frac.clamp(0.0, 1.0) * cells as f32).round() as usize).min(cells);
        for i in 0..cells {
            let cx = x + i * (cell_w + 1);
            self.fill_rect(cx, y, cell_w, h, if i < lit { on } else { off });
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
        if let Some(b) = bg {
            let w = s.chars().count() * CELL_W + 2;
            self.fill_rect(px.saturating_sub(1), py.saturating_sub(1), w, 9, b);
        }
        for (i, ch) in s.chars().enumerate() {
            let x = px + i * CELL_W;
            if x + 5 > FB_W {
                break;
            }
            self.draw_char_px(x, py, ch, fg, None);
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
        if let Some(b) = bg {
            let px = col * CELL_W;
            let py = row * CELL_H;
            let w = s.chars().count() * CELL_W;
            self.fill_rect(px.saturating_sub(1), py, w + 1, CELL_H - 1, b);
        }
        for (i, ch) in s.chars().enumerate() {
            let c = col + i;
            if c >= COLS {
                break;
            }
            self.draw_char(c, row, ch, fg, None);
        }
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
        '&' => [0x0C, 0x12, 0x14, 0x08, 0x15, 0x12, 0x0D],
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
        '←' => [0x00, 0x04, 0x08, 0x1F, 0x08, 0x04, 0x00],
        '→' => [0x00, 0x04, 0x02, 0x1F, 0x02, 0x04, 0x00],
        '↑' => [0x04, 0x0E, 0x15, 0x04, 0x04, 0x04, 0x00],
        '↓' => [0x00, 0x04, 0x04, 0x04, 0x15, 0x0E, 0x04],
        '>' => [0x10, 0x08, 0x04, 0x02, 0x04, 0x08, 0x10],
        '<' => [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        '|' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        _ => [0x00; 7],
    }
}
