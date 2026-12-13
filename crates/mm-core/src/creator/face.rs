//! Generated playing-card faces and the 18×18 suit icon.
//!
//! Emoji and other non-ASCII glyphs are not rasterised (no font engine, and
//! Balatro's own art is never copied). Those glyphs fall back to a diamond
//! plus the first letter of the suit name. ASCII letters and digits are drawn
//! with a built-in 5×7 bitmap.

use super::{Result, encode_rgb_png};

const CARD_W: u32 = 71;
const CARD_H: u32 = 95;

#[derive(Clone, Debug)]
pub(super) enum Mark {
    /// One or two ASCII characters.
    Text(String),
    /// Diamond pip with a letter, used when the glyph cannot be drawn.
    Fallback {
        letter: char,
    },
    Heart,
    Diamond,
    Spade,
    Club,
}

pub(super) fn mark_for_glyph(glyph: &str, suit_name: &str) -> Mark {
    let chars: Vec<char> = glyph.chars().filter(|c| !c.is_whitespace()).collect();
    if !chars.is_empty() && chars.len() <= 2 && chars.iter().all(|c| c.is_ascii_alphanumeric()) {
        return Mark::Text(chars.into_iter().collect());
    }
    let letter = suit_name
        .chars()
        .find(|c| c.is_ascii_alphabetic())
        .unwrap_or('?');
    Mark::Fallback { letter }
}

pub(super) fn vanilla_mark(suit: &str) -> Mark {
    match suit {
        "Hearts" => Mark::Heart,
        "Diamonds" => Mark::Diamond,
        "Spades" => Mark::Spade,
        "Clubs" => Mark::Club,
        _ => Mark::Fallback { letter: '?' },
    }
}

pub(super) struct CardPaint<'a> {
    pub shorthand: &'a str,
    pub mark: Mark,
    pub ink: [u8; 3],
    pub paper: [u8; 3],
    /// `1` draws one large mark. Higher counts draw that many small pips.
    pub pips: u8,
}

pub(super) fn card_png(card: &CardPaint<'_>) -> Result<Vec<u8>> {
    let img = paint_card(card, CARD_W, CARD_H);
    encode_rgb_png(img.w, img.h, &img.rgb)
}

pub(super) fn icon_png(mark: &Mark, ink: [u8; 3], w: u32, h: u32) -> Result<Vec<u8>> {
    let mut img = Image::new(w, h, ink);
    let sum = u16::from(ink[0]) + u16::from(ink[1]) + u16::from(ink[2]);
    let fg = if sum < 380 {
        [255, 255, 255]
    } else {
        [20, 20, 20]
    };
    let cx = (w / 2) as i32;
    let cy = (h / 2) as i32;
    draw_mark(&mut img, mark, cx, cy, 5, fg);
    encode_rgb_png(w, h, &img.rgb)
}

pub(super) fn hstack_pngs(pngs: &[Vec<u8>]) -> Result<Vec<u8>> {
    let mut imgs = Vec::with_capacity(pngs.len());
    for p in pngs {
        imgs.push(Image::from_png(p)?);
    }
    hstack(&imgs).to_png()
}

pub(super) fn vstack_pngs(pngs: &[Vec<u8>]) -> Result<Vec<u8>> {
    let mut imgs = Vec::with_capacity(pngs.len());
    for p in pngs {
        imgs.push(Image::from_png(p)?);
    }
    vstack(&imgs).to_png()
}

pub(super) fn scale_png(png: &[u8], factor: u32) -> Result<Vec<u8>> {
    let img = Image::from_png(png)?;
    img.scale(factor).to_png()
}

struct Image {
    w: u32,
    h: u32,
    rgb: Vec<u8>,
}

impl Image {
    fn new(w: u32, h: u32, colour: [u8; 3]) -> Self {
        let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
        for _ in 0..w * h {
            rgb.extend_from_slice(&colour);
        }
        Self { w, h, rgb }
    }

    fn from_png(png: &[u8]) -> Result<Self> {
        let (w, h, rgb) = super::decode_png_rgb(png)?;
        Ok(Self { w, h, rgb })
    }

    fn to_png(&self) -> Result<Vec<u8>> {
        encode_rgb_png(self.w, self.h, &self.rgb)
    }

    fn set(&mut self, x: i32, y: i32, colour: [u8; 3]) {
        if x < 0 || y < 0 || x as u32 >= self.w || y as u32 >= self.h {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 3) as usize;
        self.rgb[i..i + 3].copy_from_slice(&colour);
    }

    fn scale(&self, factor: u32) -> Self {
        let factor = factor.max(1);
        let w = self.w * factor;
        let h = self.h * factor;
        let mut out = Self::new(w, h, [0, 0, 0]);
        for y in 0..self.h {
            for x in 0..self.w {
                let i = ((y * self.w + x) * 3) as usize;
                let px = [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]];
                for dy in 0..factor {
                    for dx in 0..factor {
                        out.set((x * factor + dx) as i32, (y * factor + dy) as i32, px);
                    }
                }
            }
        }
        out
    }
}

fn paint_card(card: &CardPaint<'_>, w: u32, h: u32) -> Image {
    let mut img = Image::new(w, h, card.paper);
    let border = 3i32;
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            if x < border || y < border || x >= w as i32 - border || y >= h as i32 - border {
                img.set(x, y, card.ink);
            }
        }
    }
    let label = corner_label(card.shorthand);
    draw_text(&mut img, 6, 6, &label, 2, card.ink);
    let tw = text_width(&label, 2);
    let th = 7 * 2;
    draw_text(
        &mut img,
        w as i32 - 6 - tw,
        h as i32 - 6 - th,
        &label,
        2,
        card.ink,
    );
    let n = card.pips.clamp(1, 10);
    let cx = w as i32 / 2;
    let cy = h as i32 / 2;
    if n == 1 {
        draw_mark(&mut img, &card.mark, cx, cy, 12, card.ink);
    } else {
        for (dx, dy) in pip_slots(n) {
            draw_mark(&mut img, &card.mark, cx + dx, cy + dy, 5, card.ink);
        }
    }
    img
}

fn corner_label(shorthand: &str) -> String {
    let s: String = shorthand
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(3)
        .collect();
    if s.is_empty() { "?".into() } else { s }
}

fn pip_slots(n: u8) -> Vec<(i32, i32)> {
    let top = -22;
    let mid = 0;
    let bot = 22;
    let left = -14;
    let right = 14;
    match n {
        1 => vec![(0, mid)],
        2 => vec![(0, top), (0, bot)],
        3 => vec![(0, top), (0, mid), (0, bot)],
        4 => vec![(left, top), (right, top), (left, bot), (right, bot)],
        5 => vec![
            (left, top),
            (right, top),
            (0, mid),
            (left, bot),
            (right, bot),
        ],
        6 => vec![
            (left, top),
            (right, top),
            (left, mid),
            (right, mid),
            (left, bot),
            (right, bot),
        ],
        7 => vec![
            (left, top),
            (right, top),
            (0, top / 2),
            (left, bot),
            (right, bot),
            (0, bot / 2),
            (0, mid),
        ],
        8 => vec![
            (left, top),
            (right, top),
            (0, top / 2),
            (left, mid),
            (right, mid),
            (left, bot),
            (right, bot),
            (0, bot / 2),
        ],
        9 => vec![
            (left, top),
            (0, top),
            (right, top),
            (left, mid),
            (0, mid),
            (right, mid),
            (left, bot),
            (0, bot),
            (right, bot),
        ],
        _ => vec![
            (left, top),
            (right, top),
            (left, mid),
            (right, mid),
            (left, bot),
            (right, bot),
            (0, top / 2),
            (0, bot / 2),
            (-8, mid),
            (8, mid),
        ],
    }
}

fn draw_mark(img: &mut Image, mark: &Mark, cx: i32, cy: i32, r: i32, ink: [u8; 3]) {
    match mark {
        Mark::Heart => heart(img, cx, cy, r, ink),
        Mark::Diamond => diamond(img, cx, cy, r, ink),
        Mark::Spade => spade(img, cx, cy, r, ink),
        Mark::Club => club(img, cx, cy, r, ink),
        Mark::Text(s) => {
            let scale = if r >= 10 { 3 } else { 2 };
            let w = text_width(s, scale);
            let h = 7 * scale;
            draw_text(img, cx - w / 2, cy - h / 2, s, scale, ink);
        }
        Mark::Fallback { letter } => {
            diamond(img, cx, cy, r, ink);
            let paper = [255, 255, 255];
            let scale = if r >= 10 { 2 } else { 1 };
            let s = letter.to_string();
            let w = text_width(&s, scale);
            let h = 7 * scale;
            draw_text(img, cx - w / 2, cy - h / 2, &s, scale, paper);
        }
    }
}

fn diamond(img: &mut Image, cx: i32, cy: i32, r: i32, colour: [u8; 3]) {
    let r = r.max(1);
    for y in -r..=r {
        let w = r - y.abs();
        for x in -w..=w {
            img.set(cx + x, cy + y, colour);
        }
    }
}

fn fill_circle(img: &mut Image, cx: i32, cy: i32, r: i32, colour: [u8; 3]) {
    let r2 = r * r;
    for y in -r..=r {
        for x in -r..=r {
            if x * x + y * y <= r2 {
                img.set(cx + x, cy + y, colour);
            }
        }
    }
}

fn heart(img: &mut Image, cx: i32, cy: i32, r: i32, colour: [u8; 3]) {
    let r = r.max(2);
    fill_circle(img, cx - r / 2, cy - r / 5, r / 2, colour);
    fill_circle(img, cx + r / 2, cy - r / 5, r / 2, colour);
    for y in 0..=r {
        let w = r - y;
        for x in -w..=w {
            img.set(cx + x, cy + y, colour);
        }
    }
}

fn spade(img: &mut Image, cx: i32, cy: i32, r: i32, colour: [u8; 3]) {
    let r = r.max(2);
    for y in 0..=r {
        let w = r - y;
        for x in -w..=w {
            img.set(cx + x, cy - y, colour);
        }
    }
    fill_circle(img, cx - r / 2, cy + r / 6, r / 2, colour);
    fill_circle(img, cx + r / 2, cy + r / 6, r / 2, colour);
    for y in 0..=r / 2 {
        for x in -r / 6..=r / 6 {
            img.set(cx + x, cy + r / 3 + y, colour);
        }
    }
}

fn club(img: &mut Image, cx: i32, cy: i32, r: i32, colour: [u8; 3]) {
    let r = r.max(2);
    let c = (r * 2) / 5;
    fill_circle(img, cx, cy - c, c, colour);
    fill_circle(img, cx - c, cy + c / 2, c, colour);
    fill_circle(img, cx + c, cy + c / 2, c, colour);
    for y in 0..=r / 2 {
        for x in -r / 6..=r / 6 {
            img.set(cx + x, cy + c / 2 + y, colour);
        }
    }
}

fn text_width(s: &str, scale: i32) -> i32 {
    let n = s.chars().count() as i32;
    if n == 0 {
        0
    } else {
        n * 5 * scale + (n - 1) * scale
    }
}

fn draw_text(img: &mut Image, x: i32, y: i32, s: &str, scale: i32, colour: [u8; 3]) {
    let mut pen = x;
    for ch in s.chars() {
        draw_char(img, pen, y, ch, scale, colour);
        pen += 6 * scale;
    }
}

fn draw_char(img: &mut Image, x: i32, y: i32, ch: char, scale: i32, colour: [u8; 3]) {
    let rows = glyph_rows(ch).unwrap_or([
        0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111,
    ]);
    for (row, bits) in rows.iter().enumerate() {
        for col in 0..5 {
            if bits & (1 << (4 - col)) != 0 {
                for dy in 0..scale {
                    for dx in 0..scale {
                        img.set(x + col * scale + dx, y + row as i32 * scale + dy, colour);
                    }
                }
            }
        }
    }
}

fn glyph_rows(ch: char) -> Option<[u8; 7]> {
    Some(match ch.to_ascii_uppercase() {
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
        ],
        '3' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b10101, 0b01010,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '?' => [
            0b01110, 0b10001, 0b00010, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        _ => return None,
    })
}

fn hstack(imgs: &[Image]) -> Image {
    if imgs.is_empty() {
        return Image::new(1, 1, [0, 0, 0]);
    }
    let h = imgs.iter().map(|i| i.h).max().unwrap_or(1);
    let w = imgs.iter().map(|i| i.w).sum();
    let mut out = Image::new(w, h, [0, 0, 0]);
    let mut x0 = 0u32;
    for img in imgs {
        blit(&mut out, img, x0, 0);
        x0 += img.w;
    }
    out
}

fn vstack(imgs: &[Image]) -> Image {
    if imgs.is_empty() {
        return Image::new(1, 1, [0, 0, 0]);
    }
    let w = imgs.iter().map(|i| i.w).max().unwrap_or(1);
    let h = imgs.iter().map(|i| i.h).sum();
    let mut out = Image::new(w, h, [0, 0, 0]);
    let mut y0 = 0u32;
    for img in imgs {
        blit(&mut out, img, 0, y0);
        y0 += img.h;
    }
    out
}

fn blit(dst: &mut Image, src: &Image, x0: u32, y0: u32) {
    for y in 0..src.h {
        for x in 0..src.w {
            let i = ((y * src.w + x) * 3) as usize;
            dst.set(
                (x0 + x) as i32,
                (y0 + y) as i32,
                [src.rgb[i], src.rgb[i + 1], src.rgb[i + 2]],
            );
        }
    }
}
