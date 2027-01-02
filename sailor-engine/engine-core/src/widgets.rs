//! Game UI built from the retained layout in ui_kit.rs: labels, buttons, bars, dialogue with typewriter and choices,
//! shop and scoreboard screens, a focus-driven `Menu` (keyboard / d-pad / touch), all drawn as HUD quads with real text.
//! Everything works in a 1280×720 design space; `Canvas` scales to the actual target.
use crate::{hud::HudVertex, text::{font, Align}, ui_kit::{hit, layout, navigate, Rect, Size, Ui}};
use glam::Vec2;
use std::collections::BTreeMap;

pub type Color = [f32; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct Theme { /// Font pack id (see uipack::FONT_PACKS); "dejavu" is the default.
    pub font: &'static str, pub panel: Color, pub text: Color, pub dim: Color, pub accent: Color, pub focus: Color, pub danger: Color, pub button: Color, pub scale: f32 }
impl Default for Theme {
    fn default() -> Self { Self { font: "dejavu", panel: [0.03, 0.05, 0.1, 0.85], text: [1.0, 1.0, 1.0, 1.0], dim: [0.6, 0.65, 0.75, 1.0], accent: [1.0, 0.82, 0.2, 1.0],
        focus: [0.35, 0.75, 1.0, 1.0], danger: [0.95, 0.3, 0.25, 1.0], button: [0.12, 0.18, 0.3, 0.95], scale: 1.0 } }
}

/// Draws coloured quads in NDC for a `w`×`h` target from 1280×720 design coordinates.
pub struct Canvas { pub v: Vec<HudVertex>, w: f32, h: f32, k: f32, /// Font pack used by `text` (uipack::FONT_PACKS id).
    pub font_id: &'static str }
impl Canvas {
    pub fn new(w: u32, h: u32) -> Self { let (w, h) = (w.max(1) as f32, h.max(1) as f32); Self { v: vec![], w, h, k: h / 720.0, font_id: "dejavu" } }
    /// Width of the screen in design units (wider than 1280 on wide displays).
    pub fn width(&self) -> f32 { self.w / self.k }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        if w <= 0.0 || h <= 0.0 || c[3] <= 0.0 { return; }
        let n = |px: f32, py: f32| [px * self.k / self.w * 2.0 - 1.0, 1.0 - py * self.k / self.h * 2.0];
        let (a, b, cc, d) = (n(x, y), n(x + w, y), n(x + w, y + h), n(x, y + h));
        for pos in [a, b, cc, a, cc, d] { self.v.push(HudVertex { pos, color: c }); }
    }
    pub fn frame(&mut self, r: Rect, t: f32, c: Color) { self.rect(r.x, r.y, r.w, t, c); self.rect(r.x, r.y + r.h - t, r.w, t, c); self.rect(r.x, r.y, t, r.h, c); self.rect(r.x + r.w - t, r.y, t, r.h, c); }
    /// One triangle, any orientation (design-space points).
    pub fn tri(&mut self, a: Vec2, b: Vec2, c: Vec2, col: Color) {
        if col[3] <= 0.0 { return; }
        for p in [a, b, c] { self.v.push(HudVertex { pos: [p.x * self.k / self.w * 2.0 - 1.0, 1.0 - p.y * self.k / self.h * 2.0], color: col }); }
    }
    /// A convex polygon as a triangle fan.
    pub fn poly(&mut self, pts: &[Vec2], col: Color) { for i in 1..pts.len().saturating_sub(1) { self.tri(pts[0], pts[i], pts[i + 1], col); } }
    /// A straight line with thickness `t`.
    pub fn line(&mut self, a: Vec2, b: Vec2, t: f32, col: Color) {
        let d = (b - a).normalize_or_zero(); let n = Vec2::new(-d.y, d.x) * t * 0.5;
        self.poly(&[a + n, b + n, b - n, a - n], col);
    }
    /// A ring segment from angle `a0` to `a1` (radians, 0 = right, clockwise on screen), outer radius `r`, thickness `t`.
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, t: f32, a0: f32, a1: f32, col: Color) {
        let n = (((a1 - a0).abs() * r) / 3.0).ceil().max(2.0) as i32;
        let pt = |a: f32, rr: f32| Vec2::new(cx + a.cos() * rr, cy + a.sin() * rr);
        for i in 0..n { let (s, e) = (a0 + (a1 - a0) * i as f32 / n as f32, a0 + (a1 - a0) * (i + 1) as f32 / n as f32);
            self.poly(&[pt(s, r), pt(e, r), pt(e, r - t), pt(s, r - t)], col); }
    }
    /// Rounded rectangle without overlapping quads (safe for translucent colours).
    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, rad: f32, col: Color) {
        let r = rad.min(w / 2.0).min(h / 2.0).max(0.0);
        if r < 1.0 { self.rect(x, y, w, h, col); return; }
        let rows = r.ceil() as i32;
        for i in 0..rows { let dy = r - (i as f32 + 0.5); let inset = r - (r * r - dy * dy).max(0.0).sqrt();
            self.rect(x + inset, y + i as f32, w - 2.0 * inset, 1.0, col); self.rect(x + inset, y + h - i as f32 - 1.0, w - 2.0 * inset, 1.0, col); }
        self.rect(x, y + rows as f32, w, h - 2.0 * rows as f32, col);
    }
    /// Draw an icon glyph (see uipack::icon_char) with its top-left at (x, y), `px` tall. Returns false for an unknown name.
    pub fn icon(&mut self, x: f32, y: f32, px: f32, name: &str, c: Color) -> bool {
        let Some(ch) = crate::uipack::icon_char(name) else { return false };
        let (runs, _, _) = crate::uipack::icon_font().layout(&ch.to_string(), px, None, Align::Start);
        for r in runs { self.rect(x + r.x, y + r.y, r.w, r.h, [c[0], c[1], c[2], c[3] * r.a]); } true
    }
    pub fn disc(&mut self, cx: f32, cy: f32, r: f32, c: Color) { let n = (r * 2.0).ceil() as i32; for i in 0..n { let y = -r + i as f32 + 0.5; let hw = (r * r - y * y).max(0.0).sqrt(); self.rect(cx - hw, cy + y - 0.5, hw * 2.0, 1.0, c); } }
    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, t: f32, c: Color) { let n = (r * 2.0).ceil() as i32; for i in 0..n { let y = -r + i as f32 + 0.5; let ho = (r * r - y * y).max(0.0).sqrt(); let hi = ((r - t).powi(2) - y * y).max(0.0).sqrt();
        if hi <= 0.0 { self.rect(cx - ho, cy + y - 0.5, ho * 2.0, 1.0, c); } else { self.rect(cx - ho, cy + y - 0.5, ho - hi, 1.0, c); self.rect(cx + hi, cy + y - 0.5, ho - hi, 1.0, c); } } }
    /// Draw text with its top-left at (x, y). `max_w` wraps. Returns the size used.
    pub fn text(&mut self, x: f32, y: f32, px: f32, s: &str, c: Color, max_w: Option<f32>, align: Align) -> Vec2 {
        let f = crate::uipack::font_pack(self.font_id);
        let (runs, w, h) = f.layout(s, px, max_w, align);
        for r in runs { self.rect(x + r.x, y + r.y, r.w, r.h, [c[0], c[1], c[2], c[3] * r.a]); }
        Vec2::new(w, h)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Label { text: String, px: f32, align: Align, color: Option<Color> },
    Button { text: String, enabled: bool },
    Bar { frac: f32, color: Color },
    Panel,
    Dialogue { speaker: String, text: String },
}

#[derive(Clone, Debug)]
pub struct Screen { pub root: Ui, pub content: BTreeMap<String, Content>, pub theme: Theme }
impl Screen {
    pub fn new(root: Ui, theme: Theme) -> Self { Self { root, content: BTreeMap::new(), theme } }
    pub fn with(mut self, id: &str, c: Content) -> Self { self.content.insert(id.into(), c); self }
}

pub fn label(text: &str, px: f32) -> Content { Content::Label { text: text.into(), px, align: Align::Start, color: None } }
pub fn button(text: &str, enabled: bool) -> Content { Content::Button { text: text.into(), enabled } }

/// A vertical list of buttons under a title: main menu, pause menu, options.
pub fn menu_screen(title: &str, items: &[(&str, &str)], theme: Theme) -> Screen {
    let mut root = Ui::col("root").pad(80.0).gap(18.0).child(Ui::leaf("title").size(Size::Fixed(90.0)));
    let mut s_content = vec![("title".to_string(), Content::Label { text: title.into(), px: 54.0 * theme.scale, align: Align::Start, color: Some(theme.accent) })];
    for (id, text) in items { root = root.child(Ui::leaf(id).focus().size(Size::Fixed(64.0 * theme.scale))); s_content.push((id.to_string(), button(text, true))); }
    let mut s = Screen::new(root, theme); for (id, c) in s_content { s.content.insert(id, c); } s
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShopItem { pub id: String, pub name: String, pub price: u32, pub owned: bool }
/// Shop: one row per item with a Buy button that is disabled when owned or unaffordable. Activation ids are "buy:<item>".
pub fn shop_screen(items: &[ShopItem], coins: u32, theme: Theme) -> Screen {
    let mut root = Ui::col("root").pad(60.0).gap(12.0).child(Ui::leaf("title").size(Size::Fixed(70.0)));
    let mut s = Screen::new(Ui::col("x"), theme.clone());
    s.content.insert("title".into(), Content::Label { text: "Shop".into(), px: 44.0 * theme.scale, align: Align::Start, color: Some(theme.accent) });
    root = root.child(Ui::leaf("coins").size(Size::Fixed(40.0))); s.content.insert("coins".into(), Content::Label { text: format!("Coins: {coins}"), px: 26.0 * theme.scale, align: Align::Start, color: Some(theme.dim) });
    for it in items {
        let row = format!("row:{}", it.id);
        root = root.child(Ui::row(&row).gap(14.0).size(Size::Fixed(58.0 * theme.scale)).child(Ui::leaf(&format!("name:{}", it.id))).child(Ui::leaf(&format!("price:{}", it.id)).size(Size::Fixed(120.0))).child(Ui::leaf(&format!("buy:{}", it.id)).focus().size(Size::Fixed(170.0))));
        s.content.insert(format!("name:{}", it.id), Content::Label { text: it.name.clone(), px: 26.0 * theme.scale, align: Align::Start, color: None });
        s.content.insert(format!("price:{}", it.id), Content::Label { text: it.price.to_string(), px: 26.0 * theme.scale, align: Align::End, color: Some(theme.accent) });
        let label = if it.owned { "Owned" } else if coins >= it.price { "Buy" } else { "Need more" };
        s.content.insert(format!("buy:{}", it.id), button(label, !it.owned && coins >= it.price));
    }
    root = root.child(Ui::leaf("back").focus().size(Size::Fixed(60.0 * theme.scale))); s.content.insert("back".into(), button("Back", true));
    s.root = root; s
}

/// Scoreboard: rank, name, score; `you` highlights one row.
pub fn scoreboard_screen(rows: &[(String, u64)], you: Option<usize>, theme: Theme) -> Screen {
    let mut root = Ui::col("root").pad(60.0).gap(8.0).child(Ui::leaf("title").size(Size::Fixed(70.0)));
    let mut s = Screen::new(Ui::col("x"), theme.clone());
    s.content.insert("title".into(), Content::Label { text: "Leaderboard".into(), px: 44.0 * theme.scale, align: Align::Start, color: Some(theme.accent) });
    for (i, (name, score)) in rows.iter().enumerate() {
        let col = if you == Some(i) { Some(theme.focus) } else { None };
        root = root.child(Ui::row(&format!("r{i}")).gap(10.0).size(Size::Fixed(40.0 * theme.scale)).child(Ui::leaf(&format!("rank{i}")).size(Size::Fixed(60.0))).child(Ui::leaf(&format!("nm{i}"))).child(Ui::leaf(&format!("sc{i}")).size(Size::Fixed(180.0))));
        s.content.insert(format!("rank{i}"), Content::Label { text: format!("{}.", i + 1), px: 24.0 * theme.scale, align: Align::Start, color: col });
        s.content.insert(format!("nm{i}"), Content::Label { text: name.clone(), px: 24.0 * theme.scale, align: Align::Start, color: col });
        s.content.insert(format!("sc{i}"), Content::Label { text: score.to_string(), px: 24.0 * theme.scale, align: Align::End, color: col });
    }
    root = root.child(Ui::leaf("back").focus().size(Size::Fixed(60.0 * theme.scale))); s.content.insert("back".into(), button("Back", true));
    s.root = root; s
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Nav { Dir(Vec2), Confirm, Back }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer { Down, Up }

/// A screen plus focus. Feed it d-pad/keys (`nav`) or touch/mouse (`pointer`); it returns the id of an activated button.
#[derive(Clone, Debug)]
pub struct Menu { pub screen: Screen, pub focus: Option<String>, area: Rect, pressed: Option<String> }
impl Menu {
    pub fn new(screen: Screen, width: f32) -> Self {
        let area = Rect { x: 0.0, y: 0.0, w: width, h: 720.0 };
        let focus = screen.root.focusables().into_iter().find(|id| Self::enabled(&screen, id));
        Self { screen, focus, area, pressed: None }
    }
    fn enabled(s: &Screen, id: &str) -> bool { !matches!(s.content.get(id), Some(Content::Button { enabled: false, .. })) }
    pub fn rects(&self) -> BTreeMap<String, Rect> { layout(&self.screen.root, self.area) }
    pub fn nav(&mut self, n: Nav) -> Option<String> {
        match n {
            Nav::Confirm => self.focus.clone().filter(|f| Self::enabled(&self.screen, f)),
            Nav::Back => self.screen.content.contains_key("back").then(|| "back".to_string()),
            Nav::Dir(d) => {
                let rects = self.rects(); let all = self.screen.root.focusables();
                let Some(cur) = self.focus.clone() else { self.focus = all.first().cloned(); return None };
                let mut at = cur; // skip disabled buttons in that direction
                for _ in 0..all.len() { match navigate(&rects, &all, &at, d) { Some(nx) => { at = nx; if Self::enabled(&self.screen, &at) { self.focus = Some(at); break; } } None => break } }
                None
            }
        }
    }
    /// Touch/mouse in design coordinates. A button activates when the finger lifts on the button it went down on.
    pub fn pointer(&mut self, p: Vec2, phase: Pointer) -> Option<String> {
        let all = self.screen.root.focusables(); let h = hit(&self.rects(), &all, p);
        match phase {
            Pointer::Down => { self.pressed = h.clone().filter(|id| Self::enabled(&self.screen, id)); if self.pressed.is_some() { self.focus = self.pressed.clone(); } None }
            Pointer::Up => { let down = self.pressed.take(); if down.is_some() && down == h { down } else { None } }
        }
    }
    pub fn draw(&self, c: &mut Canvas) {
        let t = &self.screen.theme; let rects = self.rects(); c.font_id = t.font; let fnt = crate::uipack::font_pack(t.font);
        c.rect(0.0, 0.0, c.width(), 720.0, [0.01, 0.02, 0.05, 0.92]);
        for (id, r) in &rects { let Some(content) = self.screen.content.get(id) else { continue };
            match content {
                Content::Label { text, px, align, color } => { c.text(r.x, r.y + 2.0, *px, text, color.unwrap_or(t.text), Some(r.w), *align); }
                Content::Button { text, enabled } => {
                    let focused = self.focus.as_deref() == Some(id.as_str()); let down = self.pressed.as_deref() == Some(id.as_str());
                    let bg = if !*enabled { [0.08, 0.09, 0.12, 0.8] } else if down { t.focus } else { t.button };
                    c.rect(r.x, r.y, r.w, r.h, bg); if focused && *enabled { c.frame(*r, 4.0, t.focus); }
                    let col = if *enabled { if down { [0.0, 0.0, 0.0, 1.0] } else { t.text } } else { t.dim };
                    let mut px = 28.0 * t.scale; while px > 12.0 && fnt.width(text, px) > r.w - 24.0 { px -= 2.0; }
                    let lh = fnt.line_height(px); c.text(r.x, r.y + (r.h - lh) / 2.0, px, text, col, Some(r.w), Align::Center);
                }
                Content::Bar { frac, color } => { c.rect(r.x, r.y, r.w, r.h, [0.0, 0.0, 0.0, 0.7]); c.rect(r.x + 2.0, r.y + 2.0, (r.w - 4.0) * frac.clamp(0.0, 1.0), r.h - 4.0, *color); }
                Content::Panel => c.rect(r.x, r.y, r.w, r.h, t.panel),
                Content::Dialogue { .. } => {}
            }
        }
    }
}

/// Dialogue box: speaker, typewriter text and optional choices.
#[derive(Clone, Debug)]
pub struct Dialogue { pub speaker: String, pub text: String, pub choices: Vec<String>, pub selected: usize, shown: f32, pub chars_per_sec: f32 }
impl Dialogue {
    pub fn new(speaker: &str, text: &str, choices: &[&str]) -> Self { Self { speaker: speaker.into(), text: text.into(), choices: choices.iter().map(|s| s.to_string()).collect(), selected: 0, shown: 0.0, chars_per_sec: 40.0 } }
    pub fn tick(&mut self, dt: f32) { self.shown = (self.shown + dt * self.chars_per_sec).min(self.text.chars().count() as f32); }
    pub fn finished(&self) -> bool { self.shown as usize >= self.text.chars().count() }
    /// First press reveals everything; once revealed it returns the chosen option (0 with no choices) to continue.
    pub fn confirm(&mut self) -> Option<usize> { if !self.finished() { self.shown = self.text.chars().count() as f32; None } else { Some(self.selected) } }
    pub fn move_choice(&mut self, d: i32) { if !self.choices.is_empty() { self.selected = (self.selected as i32 + d).rem_euclid(self.choices.len() as i32) as usize; } }
    pub fn visible(&self) -> String { self.text.chars().take(self.shown as usize).collect() }
    pub fn draw(&self, c: &mut Canvas, theme: &Theme) {
        let w = (c.width() - 120.0).min(1100.0); let x = (c.width() - w) / 2.0; let rows = self.choices.len() as f32;
        let h = 170.0 + rows * 40.0; let y = 720.0 - h - 30.0;
        c.rect(x, y, w, h, theme.panel); c.frame(Rect { x, y, w, h }, 3.0, theme.focus);
        c.text(x + 24.0, y + 14.0, 26.0 * theme.scale, &self.speaker, theme.accent, Some(w - 48.0), Align::Start);
        c.text(x + 24.0, y + 54.0, 26.0 * theme.scale, &self.visible(), theme.text, Some(w - 48.0), Align::Start);
        if self.finished() { for (i, ch) in self.choices.iter().enumerate() { let on = i == self.selected;
            c.text(x + 40.0, y + 120.0 + i as f32 * 40.0, 24.0 * theme.scale, &format!("{} {ch}", if on { ">" } else { " " }), if on { theme.focus } else { theme.dim }, Some(w - 80.0), Align::Start); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn main_menu() -> Menu { Menu::new(menu_screen("Sailor", &[("play", "Play"), ("options", "Options"), ("quit", "Quit")], Theme::default()), 1280.0) }
    #[test] fn dpad_moves_focus_down_the_list_and_confirm_activates() {
        let mut m = main_menu(); assert_eq!(m.focus.as_deref(), Some("play"));
        m.nav(Nav::Dir(Vec2::Y)); assert_eq!(m.focus.as_deref(), Some("options")); m.nav(Nav::Dir(Vec2::Y)); assert_eq!(m.focus.as_deref(), Some("quit"));
        m.nav(Nav::Dir(Vec2::Y)); assert_eq!(m.focus.as_deref(), Some("quit"), "no wrap past the end");
        assert_eq!(m.nav(Nav::Confirm).as_deref(), Some("quit"));
    }
    #[test] fn touch_activates_only_when_released_on_the_same_button() {
        let mut m = main_menu(); let r = m.rects()["options"].center();
        assert_eq!(m.pointer(r, Pointer::Down), None); assert_eq!(m.pointer(r, Pointer::Up).as_deref(), Some("options"));
        m.pointer(r, Pointer::Down); assert_eq!(m.pointer(m.rects()["play"].center(), Pointer::Up), None, "dragged off: cancelled");
        assert_eq!(m.pointer(Vec2::new(5.0, 700.0), Pointer::Down), None);
    }
    #[test] fn shop_disables_what_you_cannot_buy_and_focus_skips_it() {
        let items = vec![ShopItem { id: "hat".into(), name: "Hat".into(), price: 50, owned: false }, ShopItem { id: "cape".into(), name: "Cape".into(), price: 500, owned: false }, ShopItem { id: "boots".into(), name: "Boots".into(), price: 10, owned: true }];
        let mut m = Menu::new(shop_screen(&items, 120, Theme::default()), 1280.0);
        assert_eq!(m.focus.as_deref(), Some("buy:hat")); assert_eq!(m.nav(Nav::Confirm).as_deref(), Some("buy:hat"));
        m.nav(Nav::Dir(Vec2::Y)); assert_eq!(m.focus.as_deref(), Some("back"), "cape (too dear) and boots (owned) are skipped");
        assert_eq!(m.nav(Nav::Back).as_deref(), Some("back"));
        let cape = m.rects()["buy:cape"].center(); m.pointer(cape, Pointer::Down); assert_eq!(m.pointer(cape, Pointer::Up), None, "a disabled button cannot be tapped");
    }
    #[test] fn scoreboard_lists_rows_in_order_and_highlights_you() {
        let s = scoreboard_screen(&[("Dana".into(), 9000), ("Avi".into(), 7000), ("אורי".into(), 100)], Some(1), Theme::default());
        let m = Menu::new(s, 1280.0); let r = m.rects(); assert!(r["r0"].y < r["r1"].y && r["r1"].y < r["r2"].y);
        assert!(matches!(m.screen.content["nm1"], Content::Label { color: Some(_), .. }) && matches!(m.screen.content["nm0"], Content::Label { color: None, .. }));
        let mut c = Canvas::new(1280, 720); m.draw(&mut c); assert!(c.v.len() > 2000, "text and rows draw: {}", c.v.len());
    }
    #[test] fn dialogue_reveals_then_offers_choices() {
        let mut d = Dialogue::new("Captain", "Set sail at dawn.", &["Aye", "Not yet"]);
        d.tick(0.1); assert!(!d.finished() && d.visible().chars().count() == 4); assert_eq!(d.confirm(), None, "first press finishes the line"); assert!(d.finished());
        d.move_choice(1); assert_eq!(d.confirm(), Some(1)); d.move_choice(1); assert_eq!(d.selected, 0, "wraps");
        let mut c = Canvas::new(1280, 720); d.draw(&mut c, &Theme::default()); assert!(c.v.len() > 1500);
    }
    #[test] fn canvas_scales_to_any_target_and_ignores_invisible_quads() {
        let mut c = Canvas::new(1920, 1080); c.rect(0.0, 0.0, 1280.0, 720.0, [1.0; 4]); assert_eq!(c.v.len(), 6);
        assert!(c.v.iter().all(|v| v.pos[0] >= -1.0 && v.pos[0] <= 1.01 * 1.0 + 0.0 && v.pos[1] >= -1.01 && v.pos[1] <= 1.0));
        c.rect(0.0, 0.0, 0.0, 10.0, [1.0; 4]); c.rect(0.0, 0.0, 10.0, 10.0, [1.0, 1.0, 1.0, 0.0]); assert_eq!(c.v.len(), 6);
    }
}
