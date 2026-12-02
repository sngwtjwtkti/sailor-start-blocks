//! Real text: an embedded DejaVu Sans (Latin, Cyrillic, Greek, Hebrew...) rasterised with ab_glyph into run-length quads,
//! so it draws through the existing HUD pipeline with no new GPU state. Word wrapping, alignment and right-to-left
//! paragraphs (Hebrew) are handled here. Arabic joining/shaping and complex scripts are NOT supported.
use ab_glyph::{Font as _, FontRef, PxScale, ScaleFont};
use std::{collections::HashMap, sync::{Mutex, OnceLock}};

static FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/DejaVuSans.ttf");

/// A filled rectangle in text space (pixels, origin at the top-left of the text box) with a coverage alpha 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub a: f32 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align { Start, Center, End }

pub struct Font { font: FontRef<'static>, cache: Mutex<HashMap<(char, u32), Vec<Run>>>, /// Used for any character this font has no glyph for (Hebrew, Cyrillic, accents in display fonts).
    fallback: Option<&'static Font> }

pub fn font() -> &'static Font {
    static F: OnceLock<Font> = OnceLock::new();
    F.get_or_init(|| Font { font: FontRef::try_from_slice(FONT_BYTES).expect("embedded font parses"), cache: Mutex::new(HashMap::new()), fallback: None })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Dir { L, R, N }
fn class(c: char) -> Dir {
    match c { '\u{0590}'..='\u{05FF}' | '\u{FB1D}'..='\u{FB4F}' | '\u{0600}'..='\u{06FF}' => Dir::R, c if c.is_alphanumeric() => Dir::L, _ => Dir::N }
}
pub fn is_rtl(s: &str) -> bool { s.chars().find(|c| class(*c) != Dir::N && !c.is_ascii_digit()).is_some_and(|c| class(c) == Dir::R) }
fn mirror(c: char) -> char { match c { '(' => ')', ')' => '(', '[' => ']', ']' => '[', '<' => '>', '>' => '<', '{' => '}', '}' => '{', c => c } }

/// Visual (left-to-right on screen) order of a line using a simplified bidi: runs of one direction, neutrals take the
/// surrounding direction (or the paragraph's), runs are reversed in RTL paragraphs and RTL runs are reversed inside.
pub fn visual_order(line: &str) -> Vec<char> {
    let chars: Vec<char> = line.chars().collect();
    let para = if is_rtl(line) { Dir::R } else { Dir::L };
    if para == Dir::L && !chars.iter().any(|c| class(*c) == Dir::R) { return chars; }
    let mut dirs: Vec<Dir> = chars.iter().map(|c| class(*c)).collect();
    let n = dirs.len();
    let mut i = 0;
    while i < n { if dirs[i] == Dir::N {
        let j = (i..n).find(|&j| dirs[j] != Dir::N).unwrap_or(n);
        let before = if i > 0 { dirs[i - 1] } else { para }; let after = if j < n { dirs[j] } else { para };
        let d = if before == after { before } else { para };
        for k in i..j { dirs[k] = d; } i = j;
    } else { i += 1; } }
    let mut runs: Vec<(Dir, Vec<char>)> = vec![];
    for (c, d) in chars.iter().zip(&dirs) { match runs.last_mut() { Some((rd, v)) if rd == d => v.push(*c), _ => runs.push((*d, vec![*c])) } }
    for (d, v) in &mut runs { if *d == Dir::R { v.reverse(); for c in v.iter_mut() { *c = mirror(*c); } } }
    if para == Dir::R { runs.reverse(); }
    runs.into_iter().flat_map(|(_, v)| v).collect()
}

impl Font {
    pub fn line_height(&self, px: f32) -> f32 { let s = self.font.as_scaled(PxScale::from(px)); s.ascent() - s.descent() + s.line_gap() }
    /// A font from raw TTF bytes (leaked: fonts live for the whole run). Missing glyphs fall back to the default font.
    pub fn from_bytes(bytes: &'static [u8], fallback: bool, weight: Option<f32>) -> Option<&'static Font> {
        use ab_glyph::VariableFont; let mut font = FontRef::try_from_slice(bytes).ok()?;
        if let Some(w) = weight { font.set_variation(b"wght", w); }
        Some(Box::leak(Box::new(Font { font, cache: Mutex::new(HashMap::new()), fallback: if fallback { Some(self::font()) } else { None } })))
    }
    fn lacks(&self, c: char) -> bool { self.fallback.is_some() && !c.is_whitespace() && self.font.glyph_id(c).0 == 0 }
    fn advance(&self, c: char, px: f32) -> f32 { if self.lacks(c) { return self.fallback.unwrap().advance(c, px); } let s = self.font.as_scaled(PxScale::from(px)); s.h_advance(s.glyph_id(c)) }
    pub fn width(&self, text: &str, px: f32) -> f32 { visual_order(text).iter().map(|c| self.advance(*c, px)).sum() }

    /// Greedy word wrap to `max_w` pixels; explicit '\n' always breaks. Always returns at least one line.
    pub fn wrap(&self, text: &str, px: f32, max_w: f32) -> Vec<String> {
        let mut out = vec![];
        for para in text.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let cand = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if !line.is_empty() && self.width(&cand, px) > max_w { out.push(std::mem::take(&mut line)); line = word.to_string(); } else { line = cand; }
            }
            out.push(line);
        }
        out
    }

    fn glyph_runs(&self, c: char, px: f32) -> Vec<Run> {
        if self.lacks(c) { return self.fallback.unwrap().glyph_runs(c, px); }
        let key = (c, (px * 4.0) as u32);
        if let Some(r) = self.cache.lock().unwrap().get(&key) { return r.clone(); }
        let s = self.font.as_scaled(PxScale::from(px));
        let g = s.scaled_glyph(c);
        let mut runs: Vec<Run> = vec![];
        let asc = s.ascent();
        if let Some(o) = self.font.outline_glyph(ab_glyph::Glyph { position: ab_glyph::point(0.0, asc), ..g }) {
            let b = o.px_bounds();
            let (w, h) = (b.width().ceil() as usize + 1, b.height().ceil() as usize + 1);
            let mut cov = vec![0.0f32; w * h];
            o.draw(|x, y, v| { let i = y as usize * w + x as usize; if i < cov.len() { cov[i] = v; } });
            for y in 0..h {
                let mut x = 0;
                while x < w {
                    let q = (cov[y * w + x] * 4.0).round() / 4.0; // quantise coverage to merge runs
                    if q <= 0.0 { x += 1; continue; }
                    let mut e = x + 1; while e < w && ((cov[y * w + e] * 4.0).round() / 4.0 - q).abs() < 1e-3 { e += 1; }
                    runs.push(Run { x: b.min.x + x as f32, y: b.min.y + y as f32, w: (e - x) as f32, h: 1.0, a: q }); x = e;
                }
            }
        }
        self.cache.lock().unwrap().insert(key, runs.clone());
        runs
    }

    /// Lay out `text` into runs inside a box `max_w` wide (None = single line). Returns (runs, width, height).
    pub fn layout(&self, text: &str, px: f32, max_w: Option<f32>, align: Align) -> (Vec<Run>, f32, f32) {
        let lines = match max_w { Some(w) => self.wrap(text, px, w), None => text.split('\n').map(String::from).collect() };
        let lh = self.line_height(px);
        let box_w = max_w.unwrap_or_else(|| lines.iter().map(|l| self.width(l, px)).fold(0.0, f32::max));
        let mut runs = vec![];
        for (li, line) in lines.iter().enumerate() {
            let w = self.width(line, px);
            let rtl = is_rtl(line);
            let eff = match (align, rtl) { (Align::Start, true) => Align::End, (Align::End, true) => Align::Start, (a, _) => a };
            let mut x = match eff { Align::Start => 0.0, Align::Center => (box_w - w) / 2.0, Align::End => box_w - w };
            for c in visual_order(line) {
                for r in self.glyph_runs(c, px) { runs.push(Run { x: r.x + x, y: r.y + li as f32 * lh, ..r }); }
                x += self.advance(c, px);
            }
        }
        (runs, box_w, lh * lines.len() as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn latin_text_has_ink_and_sensible_metrics() {
        let f = font(); let (runs, w, h) = f.layout("Coins 10", 24.0, None, Align::Start);
        assert!(runs.len() > 40 && w > 80.0 && w < 200.0 && h >= 20.0 && h < 40.0, "{} {w} {h}", runs.len());
        assert!(runs.iter().all(|r| r.w >= 1.0 && r.a > 0.0 && r.a <= 1.0 && r.x >= -2.0 && r.x < w + 4.0 && r.y >= -6.0 && r.y < h + 6.0));
        assert!(f.width("iiii", 24.0) < f.width("MMMM", 24.0), "proportional font");
    }
    #[test] fn hebrew_renders_and_runs_right_to_left_with_numbers_kept_in_order() {
        let f = font(); let (runs, _, _) = f.layout("שלום", 28.0, None, Align::Start); assert!(runs.len() > 30, "Hebrew glyphs exist in the font");
        assert!(is_rtl("שלום 10") && !is_rtl("Hello") && !is_rtl("10 apples"));
        let v: String = visual_order("שלום 10").into_iter().collect();
        assert!(v.starts_with("10"), "number appears left of the Hebrew word on screen: {v}");
        assert_eq!(visual_order("שלום").into_iter().collect::<String>(), "םולש", "RTL word reversed for left-to-right drawing");
        assert_eq!(visual_order("abc def").into_iter().collect::<String>(), "abc def");
    }
    #[test] fn rtl_lines_align_to_the_right_by_default() {
        let f = font(); let (r, w, _) = f.layout("שלום", 24.0, Some(300.0), Align::Start);
        let right = r.iter().map(|r| r.x + r.w).fold(0.0, f32::max); assert!(right > 250.0 && w == 300.0, "right edge {right}");
        let (r, _, _) = f.layout("Hello", 24.0, Some(300.0), Align::Start); assert!(r.iter().map(|r| r.x + r.w).fold(0.0, f32::max) < 120.0);
    }
    #[test] fn wrapping_respects_width_and_explicit_newlines() {
        let f = font(); let lines = f.wrap("the quick brown fox jumps over the lazy dog", 20.0, 180.0);
        assert!(lines.len() >= 3 && lines.iter().all(|l| f.width(l, 20.0) <= 180.0 || !l.contains(' ')), "{lines:?}");
        assert_eq!(f.wrap("a\nb", 20.0, 500.0), vec!["a", "b"]); assert_eq!(f.wrap("", 20.0, 100.0).len(), 1);
    }
    #[test] fn glyph_runs_are_cached() { let f = font(); let a = f.glyph_runs('Q', 30.0); let b = f.glyph_runs('Q', 30.0); assert_eq!(a, b); assert!(f.cache.lock().unwrap().len() >= 1); }
}
