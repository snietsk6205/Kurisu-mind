//! The picture: static, her voice as a wave, and the world line number. An original,
//! abstract design. There's no drawing of her, only the signal she arrives on.

use crate::mood::Mood;
use ratatui::prelude::*;

pub const HER: Color = Color::Rgb(238, 150, 110);
pub const YOU: Color = Color::Rgb(130, 175, 215);
pub const INK: Color = Color::Rgb(226, 222, 214);
pub const DIM: Color = Color::Rgb(128, 124, 134);
pub const LINE: Color = Color::Rgb(72, 70, 82);
pub const GOOD: Color = Color::Rgb(140, 195, 150);
pub const BAD: Color = Color::Rgb(220, 105, 110);

/// The same number for the same inputs, so every frame can be drawn from the clock alone.
pub fn grain(a: u64, b: u64, c: u64) -> f64 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ c.wrapping_mul(0x1656_67B1_9E37_79F9);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    (x >> 11) as f64 / (1_u64 << 53) as f64
}

pub fn mix(a: Color, b: Color, t: f64) -> Color {
    match (a, b) {
        (Color::Rgb(r, g, b1), Color::Rgb(x, y, z)) => {
            let f = |p: u8, q: u8| (f64::from(p) + (f64::from(q) - f64::from(p)) * t.clamp(0.0, 1.0)) as u8;
            Color::Rgb(f(r, x), f(g, y), f(b1, z))
        }
        _ => a,
    }
}

pub fn tone(m: &Mood) -> Color {
    if m.hurt.max(m.irritation) > 0.35 {
        mix(HER, BAD, m.hurt.max(m.irritation) * 1.4)
    } else if m.concern > 0.4 {
        mix(HER, YOU, m.concern)
    } else {
        HER
    }
}

/// Static. `amount` is the share of cells that show something.
pub fn noise(buf: &mut Buffer, a: Rect, frame: u64, amount: f64, colour: Color) {
    for y in a.top()..a.bottom() {
        for x in a.left()..a.right() {
            let g = grain(u64::from(x), u64::from(y), frame);
            if g < amount {
                let c = ["·", "∙", "░", "▒"][(g / amount * 3.99) as usize];
                buf[(x, y)].set_symbol(c).set_fg(mix(LINE, colour, g / amount * 0.5));
            }
        }
    }
}

/// Her voice, newest in the middle and running outwards. When she's silent it breathes.
pub fn wave(buf: &mut Buffer, a: Rect, t: f64, voice: &[f32], m: &Mood) {
    let (w, h) = (a.width as usize, a.height as usize);
    if w < 4 || h == 0 {
        return;
    }
    let colour = tone(m);
    let rate = 0.7 + 2.2 * m.arousal;
    let mid = h as f64; // in half cells
    for x in 0..w {
        let off = (x as f64 - w as f64 / 2.0).abs();
        let fall = 1.0 - (off / (w as f64 / 2.0)).powi(2);
        let loud = voice.len().checked_sub(1 + (off / 1.6) as usize).map_or(0.0, |i| f64::from(voice[i]) * 5.5);
        let breath = 0.05 + 0.05 * ((t * rate - off * 0.13).sin() * 0.5 + 0.5) + 0.04 * m.arousal * grain(x as u64, (t * 14.0) as u64, 7);
        let tall = (loud.min(1.0).max(breath) * fall * mid).max(0.5);
        for y in 0..h {
            let (up, down) = ((mid - (2 * y) as f64 - 0.5).abs() < tall, (mid - (2 * y + 1) as f64 - 0.5).abs() < tall);
            let s = match (up, down) {
                (true, true) => "█",
                (true, false) => "▀",
                (false, true) => "▄",
                _ => continue,
            };
            let edge = (mid - (2 * y) as f64 - 0.5).abs() / mid;
            buf[(a.x + x as u16, a.y + y as u16)].set_symbol(s).set_fg(mix(colour, LINE, edge * 0.8 + (1.0 - fall) * 0.6));
        }
    }
}

/// Three rows per digit, drawn for this app.
const DIGITS: [[&str; 3]; 11] = [
    ["┏━┓", "┃ ┃", "┗━┛"],
    [" ╻ ", " ┃ ", " ╹ "],
    ["╺━┓", "┏━┛", "┗━╸"],
    ["╺━┓", " ━┫", "╺━┛"],
    ["╻ ╻", "┗━┫", "  ╹"],
    ["┏━╸", "┗━┓", "╺━┛"],
    ["┏━╸", "┣━┓", "┗━┛"],
    ["╺━┓", "  ┃", "  ╹"],
    ["┏━┓", "┣━┫", "┗━┛"],
    ["┏━┓", "┗━┫", "╺━┛"],
    ["   ", "   ", " · "],
];

/// The number on the current world line. While it's shifting, the digits scramble.
pub fn number(x: f64, frame: u64, shift: f64) -> [String; 3] {
    let text = format!("{x:.6}");
    let mut out = [String::new(), String::new(), String::new()];
    for (i, c) in text.chars().enumerate() {
        let mut d = c.to_digit(10).map_or(10, |d| d as usize);
        if d < 10 && grain(i as u64, frame / 2, 3) < shift {
            d = (grain(i as u64, frame, 5) * 9.99) as usize;
        }
        for (row, part) in out.iter_mut().zip(DIGITS[d]) {
            row.push_str(part);
        }
    }
    out
}

/// Text coming out of static: each letter settles at its own moment. `t` runs 0 to 1.
pub fn emerge(text: &str, t: f64, frame: u64) -> String {
    text.chars()
        .enumerate()
        .map(|(i, c)| {
            let own = grain(i as u64, 11, 17) * 0.7;
            match c {
                ' ' => ' ',
                _ if t > own + 0.3 => c,
                _ if t > own => ['░', '▒', '╱', '╳', '┼', '╌', '▚'][(grain(i as u64, frame, 23) * 6.99) as usize],
                _ => ' ',
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_settles_and_numbers_hold_still() {
        assert_eq!(emerge("AMADEUS", 1.0, 5), "AMADEUS");
        assert_eq!(emerge("AMADEUS", 0.0, 5).trim(), "");
        assert_eq!(number(1.048596, 3, 0.0), number(1.048596, 99, 0.0));
        assert_eq!(number(0.5, 0, 0.0)[0].chars().count(), 8 * 3);
    }

    #[test]
    fn a_voice_moves_the_wave() {
        let a = Rect::new(0, 0, 40, 8);
        let count = |v: &[f32]| {
            let mut b = Buffer::empty(a);
            wave(&mut b, a, 1.0, v, &Mood::default());
            b.content().iter().filter(|c| c.symbol() != " ").count()
        };
        assert!(count(&[0.2; 60]) > count(&[]) * 3);
        assert!(count(&[]) > 0, "silence still breathes");
    }
}
