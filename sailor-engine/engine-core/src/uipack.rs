//! Sailor UI packs: font packs, a ~2,200-glyph icon set, ten complete UI looks (colours + font + button, panel and bar styles),
//! a HUD component library (bars, hearts, counters, timers, crosshairs, toasts...), a splash screen and a loading screen.
//! Everything draws through `widgets::Canvas` (quads in a 1280x720 design space), so it works natively and in the web player.
//! A game picks a look by id in its `ui` block; the generation loop can therefore restyle a whole game with one word.
use crate::{text::{Align, Font}, widgets::{Canvas, Color}};
use glam::Vec2;
use std::{collections::HashMap, sync::{Mutex, OnceLock}};

// ---------------------------------------------------------------- fonts
pub struct FontPack { pub id: &'static str, pub name: &'static str, /// pixel, arcade, scifi, playful, horror, fantasy, clean, display
    pub style: &'static str, pub bytes: &'static [u8], /// Weight for variable fonts (None = the file as is).
    pub weight: Option<f32> }
macro_rules! pack { ($id:literal, $name:literal, $style:literal, $file:literal) => { pack!($id, $name, $style, $file, None) }; ($id:literal, $name:literal, $style:literal, $file:literal, $w:expr) => { FontPack { id: $id, name: $name, style: $style, bytes: include_bytes!(concat!("../assets/fonts/packs/", $file)), weight: $w } } }
/// Open-licence (SIL OFL) fonts. The default "dejavu" (Latin, Cyrillic, Greek, Hebrew) is always available and is the fallback for missing glyphs.
pub static FONT_PACKS: &[FontPack] = &[
    pack!("press-start", "Press Start 2P", "pixel", "PressStart2P-Regular.ttf"), pack!("silkscreen", "Silkscreen", "pixel", "Silkscreen-Regular.ttf"),
    pack!("pixelify", "Pixelify Sans", "pixel", "PixelifySans[wght].ttf", Some(600.0)), pack!("bangers", "Bangers", "arcade", "Bangers-Regular.ttf"),
    pack!("bungee", "Bungee", "arcade", "Bungee-Regular.ttf"), pack!("lilita", "Lilita One", "arcade", "LilitaOne-Regular.ttf"),
    pack!("black-ops", "Black Ops One", "arcade", "BlackOpsOne-Regular.ttf"), pack!("russo", "Russo One", "arcade", "RussoOne-Regular.ttf"),
    pack!("orbitron", "Orbitron", "scifi", "Orbitron[wght].ttf", Some(700.0)), pack!("audiowide", "Audiowide", "scifi", "Audiowide-Regular.ttf"),
    pack!("chakra", "Chakra Petch Bold", "scifi", "ChakraPetch-Bold.ttf"), pack!("fredoka", "Fredoka", "playful", "Fredoka[wdth,wght].ttf", Some(600.0)),
    pack!("righteous", "Righteous", "playful", "Righteous-Regular.ttf"), pack!("nunito", "Nunito", "clean", "Nunito[wght].ttf", Some(700.0)),
    pack!("rubik", "Rubik", "clean", "Rubik[wght].ttf", Some(600.0)), pack!("creepster", "Creepster", "horror", "Creepster-Regular.ttf"),
    pack!("pirata", "Pirata One", "fantasy", "PirataOne-Regular.ttf"), pack!("cinzel", "Cinzel", "fantasy", "Cinzel[wght].ttf", Some(700.0)),
];
static FONT_CACHE: OnceLock<Mutex<HashMap<&'static str, &'static Font>>> = OnceLock::new();
/// The font for a pack id; unknown ids give the default font. Characters a pack lacks (Hebrew, Cyrillic...) fall back to the default.
pub fn font_pack(id: &str) -> &'static Font {
    let Some(p) = FONT_PACKS.iter().find(|p| p.id == id) else { return crate::text::font() };
    let mut m = FONT_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap();
    if let Some(f) = m.get(p.id) { return f; }
    match Font::from_bytes(p.bytes, true, p.weight) { Some(f) => { m.insert(p.id, f); f } None => crate::text::font() }
}
pub fn font_ids() -> Vec<&'static str> { let mut v = vec!["dejavu"]; v.extend(FONT_PACKS.iter().map(|p| p.id)); v }

// ---------------------------------------------------------------- icons
static ICON_TTF: &[u8] = include_bytes!("../assets/icons/MaterialIcons-Regular.ttf");
static ICON_CODES: &str = include_str!("../assets/icons/MaterialIcons-Regular.codepoints");
pub fn icon_font() -> &'static Font { static F: OnceLock<&'static Font> = OnceLock::new(); F.get_or_init(|| Font::from_bytes(ICON_TTF, false, None).expect("icon font parses")) }
fn icon_table() -> &'static HashMap<&'static str, char> {
    static T: OnceLock<HashMap<&'static str, char>> = OnceLock::new();
    T.get_or_init(|| ICON_CODES.lines().filter_map(|l| { let (n, h) = l.split_once(' ')?; Some((n, char::from_u32(u32::from_str_radix(h.trim(), 16).ok()?)?)) }).collect())
}
/// The glyph for an icon name such as "favorite" or "sports_esports".
pub fn icon_char(name: &str) -> Option<char> { icon_table().get(name).copied() }
pub fn icon_count() -> usize { icon_table().len() }
/// Hand-picked game icon sets so a generator never has to guess a name: (set, names).
pub static ICON_SETS: &[(&str, &[&str])] = &[
    ("hud", &["favorite", "heart_broken", "shield", "bolt", "local_fire_department", "star", "stars", "grade", "timer", "hourglass_bottom", "speed", "my_location", "flag", "emoji_events", "military_tech", "paid", "savings", "diamond", "key", "lock", "lock_open", "inventory_2", "backpack", "bubble_chart", "casino"]),
    ("controls", &["play_arrow", "pause", "stop", "replay", "skip_next", "skip_previous", "fast_forward", "fast_rewind", "settings", "tune", "home", "menu", "close", "check", "done_all", "arrow_back", "arrow_forward", "arrow_upward", "arrow_downward", "refresh", "fullscreen", "fullscreen_exit", "help", "info", "more_horiz"]),
    ("arrows", &["keyboard_arrow_up", "keyboard_arrow_down", "keyboard_arrow_left", "keyboard_arrow_right", "north", "south", "east", "west", "turn_left", "turn_right", "u_turn_left", "rotate_left", "rotate_right", "swap_horiz", "swap_vert", "open_with", "zoom_in", "zoom_out", "touch_app", "pan_tool", "ads_click", "gamepad", "sports_esports", "videogame_asset"]),
    ("shop", &["shopping_cart", "storefront", "shopping_bag", "sell", "local_offer", "redeem", "card_giftcard", "payments", "credit_card", "account_balance_wallet", "add_shopping_cart", "price_check", "workspace_premium", "verified", "new_releases", "loyalty", "percent", "trending_up", "whatshot", "bookmark"]),
    ("social", &["person", "group", "groups", "person_add", "share", "chat", "forum", "thumb_up", "thumb_down", "sentiment_very_satisfied", "sentiment_dissatisfied", "mood", "notifications", "mail", "link", "public", "leaderboard", "visibility", "report", "flag_circle"]),
    ("audio", &["volume_up", "volume_down", "volume_off", "music_note", "music_off", "mic", "mic_off", "headphones", "graphic_eq", "vibration", "equalizer", "surround_sound", "campaign", "notifications_active", "record_voice_over", "hearing"]),
    ("vehicles", &["directions_car", "local_taxi", "two_wheeler", "directions_bike", "flight", "rocket_launch", "sailing", "train", "directions_boat", "airport_shuttle", "local_shipping", "pedal_bike", "electric_car", "commute", "moped", "agriculture"]),
    ("world", &["wb_sunny", "nights_stay", "cloud", "thunderstorm", "ac_unit", "water_drop", "forest", "park", "terrain", "landscape", "pets", "cruelty_free", "bug_report", "pest_control", "castle", "cottage", "map", "explore", "place", "navigation"]),
    ("sports", &["sports_soccer", "sports_basketball", "sports_football", "sports_baseball", "sports_tennis", "sports_golf", "sports_hockey", "sports_martial_arts", "sports_kabaddi", "sports_motorsports", "sports_score", "fitness_center", "directions_run", "downhill_skiing", "surfing", "scuba_diving"]),
];
pub fn icon_set(name: &str) -> &'static [&'static str] { ICON_SETS.iter().find(|(n, _)| *n == name).map(|(_, v)| *v).unwrap_or(&[]) }

// ---------------------------------------------------------------- looks (UI libraries)
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum ButtonStyle { Flat, Pill, Chamfer, Outline, Glow, Pixel, Bevel }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum PanelStyle { Solid, Glass, Frame, Notch }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum BarStyle { Flat, Capsule, Segmented, Chunky, Neon }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum ButtonState { Normal, Focus, Pressed, Disabled }

#[derive(Clone, Debug)]
pub struct Look {
    pub id: &'static str, pub name: &'static str, pub font: &'static str,
    pub sky_top: Color, pub sky_bottom: Color, pub panel: Color, pub panel_edge: Color, pub button: Color, pub button_text: Color,
    pub text: Color, pub dim: Color, pub accent: Color, pub good: Color, pub bad: Color, pub focus: Color,
    pub button_style: ButtonStyle, pub panel_style: PanelStyle, pub bar_style: BarStyle, pub radius: f32,
}
macro_rules! c { ($r:literal, $g:literal, $b:literal) => { [$r as f32 / 255.0, $g as f32 / 255.0, $b as f32 / 255.0, 1.0] }; ($r:literal, $g:literal, $b:literal, $a:literal) => { [$r as f32 / 255.0, $g as f32 / 255.0, $b as f32 / 255.0, $a] } }
/// Ten complete looks. The first five match the engine's world-look presets (toon, soft, neon, pastel, gritty).
pub static LOOKS: &[Look] = &[
    Look { id: "toon", name: "Toon", font: "lilita", sky_top: c!(70, 170, 255), sky_bottom: c!(180, 230, 255), panel: c!(255, 255, 255, 0.92), panel_edge: c!(30, 40, 90), button: c!(255, 190, 40), button_text: c!(40, 30, 10), text: c!(30, 40, 90), dim: c!(90, 100, 150), accent: c!(255, 120, 30), good: c!(60, 200, 90), bad: c!(240, 70, 70), focus: c!(60, 140, 255), button_style: ButtonStyle::Pill, panel_style: PanelStyle::Frame, bar_style: BarStyle::Chunky, radius: 18.0 },
    Look { id: "soft", name: "Soft realistic", font: "nunito", sky_top: c!(60, 80, 110), sky_bottom: c!(170, 185, 200), panel: c!(20, 26, 36, 0.78), panel_edge: c!(255, 255, 255, 0.18), button: c!(70, 90, 122), button_text: c!(245, 248, 255), text: c!(240, 244, 250), dim: c!(160, 170, 185), accent: c!(255, 200, 120), good: c!(120, 210, 150), bad: c!(235, 110, 100), focus: c!(150, 200, 255), button_style: ButtonStyle::Pill, panel_style: PanelStyle::Glass, bar_style: BarStyle::Capsule, radius: 14.0 },
    Look { id: "neon", name: "Neon", font: "orbitron", sky_top: c!(8, 4, 28), sky_bottom: c!(40, 8, 70), panel: c!(10, 6, 30, 0.82), panel_edge: c!(0, 255, 230), button: c!(20, 10, 50), button_text: c!(0, 255, 230), text: c!(235, 250, 255), dim: c!(130, 150, 200), accent: c!(255, 40, 200), good: c!(60, 255, 150), bad: c!(255, 60, 90), focus: c!(255, 40, 200), button_style: ButtonStyle::Glow, panel_style: PanelStyle::Notch, bar_style: BarStyle::Neon, radius: 6.0 },
    Look { id: "pastel", name: "Pastel", font: "fredoka", sky_top: c!(255, 214, 230), sky_bottom: c!(214, 236, 255), panel: c!(255, 255, 255, 0.9), panel_edge: c!(255, 170, 200), button: c!(232, 100, 156), button_text: c!(255, 255, 255), text: c!(110, 80, 120), dim: c!(170, 150, 180), accent: c!(150, 120, 255), good: c!(120, 220, 180), bad: c!(255, 120, 140), focus: c!(150, 120, 255), button_style: ButtonStyle::Pill, panel_style: PanelStyle::Solid, bar_style: BarStyle::Capsule, radius: 22.0 },
    Look { id: "gritty", name: "Gritty", font: "black-ops", sky_top: c!(34, 30, 28), sky_bottom: c!(80, 70, 62), panel: c!(24, 22, 20, 0.9), panel_edge: c!(150, 130, 90), button: c!(60, 54, 46), button_text: c!(230, 215, 180), text: c!(230, 220, 195), dim: c!(150, 140, 120), accent: c!(220, 150, 40), good: c!(130, 170, 80), bad: c!(200, 60, 40), focus: c!(220, 150, 40), button_style: ButtonStyle::Chamfer, panel_style: PanelStyle::Frame, bar_style: BarStyle::Segmented, radius: 4.0 },
    Look { id: "pixel", name: "Pixel", font: "press-start", sky_top: c!(20, 24, 60), sky_bottom: c!(60, 70, 130), panel: c!(16, 18, 40, 0.95), panel_edge: c!(255, 255, 255), button: c!(230, 60, 90), button_text: c!(255, 255, 255), text: c!(255, 255, 255), dim: c!(150, 160, 210), accent: c!(255, 220, 60), good: c!(70, 230, 110), bad: c!(255, 70, 70), focus: c!(255, 220, 60), button_style: ButtonStyle::Pixel, panel_style: PanelStyle::Frame, bar_style: BarStyle::Segmented, radius: 0.0 },
    Look { id: "clean", name: "Clean", font: "rubik", sky_top: c!(236, 240, 247), sky_bottom: c!(255, 255, 255), panel: c!(255, 255, 255, 0.96), panel_edge: c!(215, 222, 235), button: c!(40, 90, 240), button_text: c!(255, 255, 255), text: c!(25, 32, 50), dim: c!(120, 130, 155), accent: c!(40, 90, 240), good: c!(30, 170, 100), bad: c!(225, 60, 60), focus: c!(40, 90, 240), button_style: ButtonStyle::Flat, panel_style: PanelStyle::Solid, bar_style: BarStyle::Flat, radius: 10.0 },
    Look { id: "scifi", name: "Sci-fi", font: "audiowide", sky_top: c!(4, 10, 24), sky_bottom: c!(14, 40, 70), panel: c!(8, 20, 40, 0.8), panel_edge: c!(80, 200, 255), button: c!(12, 40, 70), button_text: c!(150, 230, 255), text: c!(210, 240, 255), dim: c!(110, 150, 185), accent: c!(255, 170, 40), good: c!(80, 240, 170), bad: c!(255, 80, 80), focus: c!(255, 170, 40), button_style: ButtonStyle::Chamfer, panel_style: PanelStyle::Notch, bar_style: BarStyle::Segmented, radius: 8.0 },
    Look { id: "fantasy", name: "Fantasy", font: "cinzel", sky_top: c!(48, 30, 70), sky_bottom: c!(150, 100, 90), panel: c!(34, 24, 19, 0.78), panel_edge: c!(215, 175, 90), button: c!(110, 60, 40), button_text: c!(255, 232, 180), text: c!(255, 238, 200), dim: c!(190, 165, 130), accent: c!(255, 200, 80), good: c!(120, 200, 110), bad: c!(215, 70, 60), focus: c!(255, 200, 80), button_style: ButtonStyle::Bevel, panel_style: PanelStyle::Frame, bar_style: BarStyle::Chunky, radius: 8.0 },
    Look { id: "horror", name: "Horror", font: "creepster", sky_top: c!(6, 6, 10), sky_bottom: c!(30, 10, 14), panel: c!(10, 8, 10, 0.9), panel_edge: c!(150, 20, 30), button: c!(40, 8, 12), button_text: c!(235, 200, 200), text: c!(225, 215, 215), dim: c!(130, 110, 110), accent: c!(200, 25, 35), good: c!(120, 160, 110), bad: c!(230, 40, 50), focus: c!(200, 25, 35), button_style: ButtonStyle::Outline, panel_style: PanelStyle::Glass, bar_style: BarStyle::Flat, radius: 2.0 },
];
pub fn look(id: &str) -> &'static Look { LOOKS.iter().find(|l| l.id == id).unwrap_or(&LOOKS[0]) }
pub fn look_ids() -> Vec<&'static str> { LOOKS.iter().map(|l| l.id).collect() }
fn a(mut c: Color, k: f32) -> Color { c[3] *= k; c }
fn mix(x: Color, y: Color, t: f32) -> Color { [x[0] + (y[0] - x[0]) * t, x[1] + (y[1] - x[1]) * t, x[2] + (y[2] - x[2]) * t, x[3] + (y[3] - x[3]) * t] }
fn lit(c: Color, k: f32) -> Color { [(c[0] * k).min(1.0), (c[1] * k).min(1.0), (c[2] * k).min(1.0), c[3]] }
impl Look {
    /// The widget `Theme` for menus, shops and dialogue in this look.
    pub fn theme(&self) -> crate::widgets::Theme { crate::widgets::Theme { font: self.font, panel: self.panel, text: self.text, dim: self.dim, accent: self.accent, focus: self.focus, danger: self.bad, button: self.button, scale: 1.0 } }
    pub fn background(&self, c: &mut Canvas) { let w = c.width(); let n = 36; for i in 0..n { let t = i as f32 / (n - 1) as f32; c.rect(0.0, 720.0 * i as f32 / n as f32, w, 720.0 / n as f32 + 1.0, mix(self.sky_top, self.sky_bottom, t)); } }
    fn tx(&self, c: &mut Canvas, x: f32, y: f32, px: f32, s: &str, col: Color, w: Option<f32>, al: Align) -> Vec2 { c.font_id = self.font; c.text(x, y, px, s, col, w, al) }
    /// Text centred in a box, vertically centred too.
    pub fn text_center(&self, c: &mut Canvas, r: (f32, f32, f32, f32), px: f32, s: &str, col: Color) {
        let f = font_pack(self.font); let lh = f.line_height(px); self.tx(c, r.0, r.1 + (r.3 - lh) / 2.0, px, s, col, Some(r.2), Align::Center);
    }

    pub fn panel(&self, c: &mut Canvas, x: f32, y: f32, w: f32, h: f32) {
        let r = self.radius; let e = self.panel_edge;
        match self.panel_style {
            PanelStyle::Solid => { c.rrect(x + 3.0, y + 5.0, w, h, r, [0.0, 0.0, 0.0, 0.18]); c.rrect(x, y, w, h, r, self.panel); }
            PanelStyle::Glass => { c.rrect(x, y, w, h, r, self.panel); c.rect(x + r, y + 1.0, w - 2.0 * r, 1.5, a(e, 1.0)); c.rect(x + r, y + h - 2.5, w - 2.0 * r, 1.5, a(e, 0.5)); }
            PanelStyle::Frame => { c.rrect(x, y, w, h, r, e); c.rrect(x + 4.0, y + 4.0, w - 8.0, h - 8.0, (r - 3.0).max(0.0), [self.panel[0], self.panel[1], self.panel[2], 1.0]); c.rect(x + 8.0, y + 8.0, w - 16.0, 2.0, a([1.0; 4], 0.07)); }
            PanelStyle::Notch => { let n = 14.0_f32.min(w / 4.0).min(h / 4.0); let p = |dx: f32, dy: f32| Vec2::new(x + dx, y + dy);
                c.poly(&[p(n, 0.0), p(w, 0.0), p(w, h - n), p(w - n, h), p(0.0, h), p(0.0, n)], self.panel);
                c.line(p(n, 1.0), p(w - 1.0, 1.0), 2.0, e); c.line(p(w - 1.0, 1.0), p(w - 1.0, h - n), 2.0, e); c.line(p(w - n, h - 1.0), p(1.0, h - 1.0), 2.0, e); c.line(p(1.0, h - 1.0), p(1.0, n), 2.0, e); c.line(p(1.0, n), p(n, 1.0), 2.0, e); c.line(p(w - 1.0, h - n), p(w - n, h - 1.0), 2.0, e); }
        }
    }
    pub fn button(&self, c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, label: &str, icon: Option<&str>, st: ButtonState) {
        let (mut bg, mut fg) = (self.button, self.button_text);
        match st { ButtonState::Focus => { bg = lit(bg, 1.15); } ButtonState::Pressed => { bg = lit(bg, 0.8); } ButtonState::Disabled => { bg = [0.2, 0.21, 0.25, 0.92]; fg = [0.62, 0.64, 0.7, 1.0]; } ButtonState::Normal => {} }
        let r = self.radius; let down = if st == ButtonState::Pressed { 3.0 } else { 0.0 }; let y = y + down;
        let ring = if st == ButtonState::Focus { Some(self.focus) } else { None };
        match self.button_style {
            ButtonStyle::Flat => { if let Some(f) = ring { c.rrect(x - 3.0, y - 3.0, w + 6.0, h + 6.0, r + 3.0, f); } c.rrect(x, y, w, h, r, bg); }
            ButtonStyle::Pill => { c.rrect(x, y + 5.0 - down, w, h, h / 2.0, [0.0, 0.0, 0.0, 0.25]); if let Some(f) = ring { c.rrect(x - 3.0, y - 3.0, w + 6.0, h + 6.0, h / 2.0 + 3.0, f); } c.rrect(x, y, w, h, h / 2.0, bg); c.rrect(x + 6.0, y + 3.0, w - 12.0, h * 0.35, h * 0.17, [1.0, 1.0, 1.0, 0.22]); }
            ButtonStyle::Chamfer => { let n = (h * 0.3).min(14.0); let p = |dx: f32, dy: f32| Vec2::new(x + dx, y + dy);
                let shape = [p(n, 0.0), p(w, 0.0), p(w, h - n), p(w - n, h), p(0.0, h), p(0.0, n)];
                if let Some(f) = ring { c.poly(&shape.map(|q| q + (q - Vec2::new(x + w / 2.0, y + h / 2.0)).normalize_or_zero() * 4.0), f); } c.poly(&shape, bg); c.line(p(n, 2.0), p(w - 2.0, 2.0), 2.0, a([1.0; 4], 0.25)); }
            ButtonStyle::Outline => { let t = 3.0; let e = ring.unwrap_or(fg); c.rrect(x, y, w, h, r, e); c.rrect(x + t, y + t, w - 2.0 * t, h - 2.0 * t, (r - t).max(0.0), [0.04, 0.03, 0.05, 1.0]); if st == ButtonState::Focus || st == ButtonState::Pressed { c.rrect(x + t, y + t, w - 2.0 * t, h - 2.0 * t, (r - t).max(0.0), a(e, 0.25)); } }
            ButtonStyle::Glow => { let e = ring.unwrap_or(self.panel_edge); for i in (1..5).rev() { c.rrect(x - i as f32 * 3.0, y - i as f32 * 3.0, w + i as f32 * 6.0, h + i as f32 * 6.0, r + i as f32 * 3.0, a(e, 0.06)); } c.rrect(x, y, w, h, r, e); c.rrect(x + 2.5, y + 2.5, w - 5.0, h - 5.0, (r - 2.0).max(0.0), if st == ButtonState::Focus { mix(bg, e, 0.25) } else { bg }); }
            ButtonStyle::Pixel => { let s = 4.0; c.rect(x + s, y + s * 1.5, w, h, [0.0, 0.0, 0.0, 0.5]); if let Some(f) = ring { c.rect(x - s, y - s, w + 2.0 * s, h + 2.0 * s, f); } c.rect(x, y, w, h, [1.0; 4]); c.rect(x + s, y + s, w - 2.0 * s, h - 2.0 * s, bg); c.rect(x + s, y + s, w - 2.0 * s, s, a([1.0; 4], 0.3)); }
            ButtonStyle::Bevel => { let t = 4.0; if let Some(f) = ring { c.rrect(x - 3.0, y - 3.0, w + 6.0, h + 6.0, r + 3.0, f); } c.rrect(x, y, w, h, r, lit(bg, 0.55)); c.rrect(x + t, y + t, w - 2.0 * t, h - 2.0 * t, (r - 2.0).max(0.0), bg); c.rect(x + t + 2.0, y + t + 1.0, w - 2.0 * t - 4.0, 2.0, a(self.accent, 0.6)); c.rect(x + t + 2.0, y + h - t - 3.0, w - 2.0 * t - 4.0, 2.0, [0.0, 0.0, 0.0, 0.3]); }
        }
        let px = (h * 0.46).clamp(14.0, 34.0); let f = font_pack(self.font);
        let tw = f.width(label, px); let iw = if icon.is_some() { px * 1.15 } else { 0.0 }; let gap = if icon.is_some() && !label.is_empty() { 8.0 } else { 0.0 };
        let start = x + (w - (tw + iw + gap)) / 2.0;
        if let Some(i) = icon { c.icon(start, y + (h - px * 1.15) / 2.0, px * 1.15, i, fg); }
        if !label.is_empty() { let lh = f.line_height(px); self.tx(c, start + iw + gap, y + (h - lh) / 2.0, px, label, fg, None, Align::Start); }
    }
    pub fn bar(&self, c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, frac: f32, col: Color) {
        let f = frac.clamp(0.0, 1.0); let back = [0.0, 0.0, 0.0, 0.55];
        match self.bar_style {
            BarStyle::Flat => { c.rect(x, y, w, h, back); c.rect(x, y, w * f, h, col); }
            BarStyle::Capsule => { c.rrect(x, y, w, h, h / 2.0, back); if f > 0.0 { c.rrect(x, y, (w * f).max(h), h, h / 2.0, col); c.rrect(x + h * 0.3, y + h * 0.15, ((w * f).max(h) - h * 0.6).max(0.0), h * 0.28, h * 0.14, [1.0, 1.0, 1.0, 0.3]); } }
            BarStyle::Segmented => { let n = ((w / (h * 0.9)).floor() as i32).max(4); let sw = (w - (n - 1) as f32 * 2.0) / n as f32; for i in 0..n { let on = (i as f32 + 0.5) / n as f32 <= f; c.rect(x + i as f32 * (sw + 2.0), y, sw, h, if on { col } else { back }); } }
            BarStyle::Chunky => { c.rrect(x - 3.0, y - 3.0, w + 6.0, h + 6.0, h / 2.0 + 3.0, self.panel_edge); c.rrect(x, y, w, h, h / 2.0, [0.1, 0.1, 0.14, 1.0]); if f > 0.0 { c.rrect(x, y, (w * f).max(h * 0.9), h, h / 2.0, col); c.rrect(x + h * 0.25, y + h * 0.12, ((w * f).max(h * 0.9) - h * 0.5).max(0.0), h * 0.3, h * 0.15, [1.0, 1.0, 1.0, 0.35]); } }
            BarStyle::Neon => { c.rect(x, y + h / 2.0 - 1.0, w, 2.0, a(col, 0.25)); for i in (1..4).rev() { c.rect(x - 1.0, y - i as f32 * 2.0, w * f + 2.0, h + i as f32 * 4.0, a(col, 0.07)); } c.rect(x, y, w * f, h, col); c.rect(x, y + h * 0.4, w * f, h * 0.2, [1.0, 1.0, 1.0, 0.7]); }
        }
    }
}

/// The HUD every data-driven game gets: its counters, vitals, objective and banners, in the game's own look.
fn on_screen(c: &Canvas, m: glam::Mat4, p: glam::Vec3) -> Option<(Vec2, f32)> { let q = m * p.extend(1.0); (q.w > 0.3).then(|| (Vec2::new((q.x / q.w * 0.5 + 0.5) * c.width(), (0.5 - q.y / q.w * 0.5) * 720.0), q.w)) }
/// The streak a blade leaves: a smooth ribbon, bright at the newest edge, gone at the oldest.
pub fn streak(c: &mut Canvas, m: glam::Mat4, t: &[(glam::Vec3, glam::Vec3)]) {
    let n = t.len(); if n < 2 { return; } let at = |x: f32| { let i = (x.floor() as usize).min(n - 2); let f = x - i as f32; let (a, b, d, e) = (t[i.saturating_sub(1)], t[i], t[i + 1], t[(i + 2).min(n - 1)]); let g = |p0: glam::Vec3, p1: glam::Vec3, p2: glam::Vec3, p3: glam::Vec3| 0.5 * (2.0 * p1 + (p2 - p0) * f + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * f * f + (3.0 * p1 - p0 - 3.0 * p2 + p3) * f * f * f); (g(a.0, b.0, d.0, e.0), g(a.1, b.1, d.1, e.1)) };
    let steps = (n - 1) * 5; let mut last: Option<[Vec2; 4]> = None;
    for k in 0..=steps { let x = k as f32 / 5.0; let (a, b) = at(x); let Some(p) = (|| Some([on_screen(c, m, a)?.0, on_screen(c, m, a.lerp(b, 0.5))?.0, on_screen(c, m, a.lerp(b, 0.85))?.0, on_screen(c, m, b)?.0]))() else { last = None; continue }; let w = (k as f32 / steps as f32).powf(1.6);
        if let Some(q) = last { for (j, al) in [(0usize, 0.02f32), (1, 0.12), (2, 0.34)] { let col = [1.0, 0.97, 0.90, al * w]; c.tri(q[j], q[j + 1], p[j + 1], col); c.tri(q[j], p[j + 1], p[j], col); } } last = Some(p); }
}
/// An opponent's health, hung over their head while the fight is fresh.
pub fn foe_bar(c: &mut Canvas, m: glam::Mat4, at: glam::Vec3, v: [f32; 3]) {
    let Some((p, w)) = on_screen(c, m, at) else { return }; if w > 22.0 || p.x < -60.0 || p.x > c.width() + 60.0 { return; } let fade = ((6.0 - v[2]) / 0.8).clamp(0.0, 1.0); let k = (6.0 / w).clamp(0.55, 1.25); let (bw, bh) = (92.0 * k, 7.0 * k); let (x, y) = (p.x - bw * 0.5, p.y - bh);
    c.rrect(x - 2.0, y - 2.0, bw + 4.0, bh + 4.0, 3.0, [0.02, 0.02, 0.03, 0.72 * fade]); c.rect(x, y, bw * v[1].clamp(0.0, 1.0), bh, [0.98, 0.86, 0.62, 0.9 * fade]); c.rect(x, y, bw * v[0].clamp(0.0, 1.0), bh, [0.80, 0.13, 0.11, fade]); c.rect(x, y, bw * v[0].clamp(0.0, 1.0), bh * 0.35, [1.0, 0.55, 0.45, 0.35 * fade]);
}
/// A speech bubble over somebody's head: words wrapped to a comfortable width, a tail pointing at the speaker, kept inside the screen.
pub fn speech(c: &mut Canvas, l: &Look, m: glam::Mat4, at: glam::Vec3, text: &str, show: f32) {
    let p = m * at.extend(1.0); if p.w < 0.3 || p.w > 30.0 || show <= 0.0 { return; } let (nx, ny) = (p.x / p.w, p.y / p.w); if nx.abs() > 1.15 || ny < -1.1 || ny > 1.6 { return; }
    let f = font_pack(l.font); let px = (26.0 - p.w * 0.6).clamp(17.0, 24.0); let (lh, pad) = (px * 1.28, px * 0.62); let mut lines: Vec<String> = vec![String::new()];
    for w in text.split_whitespace() { let cur = lines.last_mut().unwrap(); let next = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") }; if !cur.is_empty() && f.width(&next, px) > 330.0 { lines.push(w.to_string()); } else { *cur = next; } } lines.truncate(5);
    let w = lines.iter().map(|s| f.width(s, px)).fold(40.0f32, f32::max) + pad * 2.0; let h = lines.len() as f32 * lh + pad * 1.5; let sx = (nx * 0.5 + 0.5) * c.width(); let sy = (0.5 - ny * 0.5) * 720.0;
    let x = (sx - w * 0.5).clamp(8.0, (c.width() - w - 8.0).max(8.0)); let y = (sy - h - 16.0).clamp(8.0, 636.0 - h); let x = if x < 300.0 && y < 170.0 && c.width() - w > 308.0 { 300.0 } else { x }; let fade = |k: Color| [k[0], k[1], k[2], k[3] * show]; let dark = l.text[0] + l.text[1] + l.text[2] > 1.5; let (paper, ink) = if dark { (fade([l.panel[0], l.panel[1], l.panel[2], 0.86]), fade([l.text[0], l.text[1], l.text[2], 1.0])) } else { (fade([0.98, 0.975, 0.96, 0.96]), fade([0.09, 0.10, 0.13, 1.0])) };
    c.rrect(x + 2.0, y + 4.0, w, h, 14.0, fade([0.0, 0.0, 0.0, 0.22])); c.rrect(x, y, w, h, 14.0, paper); let tx = sx.clamp(x + 24.0, x + w - 24.0); if sy > y + h { c.tri(Vec2::new(tx - 9.0, y + h - 1.0), Vec2::new(tx + 9.0, y + h - 1.0), Vec2::new(sx.clamp(tx - 14.0, tx + 14.0), (sy - 2.0).min(y + h + 15.0)), paper); }
    c.font_id = l.font; for (i, s) in lines.iter().enumerate() { c.text(x + pad, y + pad * 0.7 + i as f32 * lh, px, s, ink, None, Align::Start); }
}
pub fn game_hud(c: &mut Canvas, l: &Look, g: &crate::gamerules::GameHud, health: f32, stamina: f32) {
    let f = font_pack(l.font); let sw = c.width(); let px = 20.0; let row = 30.0;
    if !g.lines.is_empty() || g.show_vitals {
        let wide = g.lines.iter().map(|t| f.width(t, px)).fold(0.0f32, f32::max); let bars = if g.show_vitals { 52.0 } else { 0.0 };
        let (x, y, w) = (20.0, 20.0, (wide + 40.0).clamp(220.0, 520.0)); l.panel(c, x, y, w, 20.0 + bars + g.lines.len() as f32 * row);
        if g.show_vitals {
            c.icon(x + 14.0, y + 9.0, 24.0, "favorite", l.bad); l.bar(c, x + 46.0, y + 15.0, w - 66.0, 12.0, health, if health > 0.35 { l.good } else { l.bad });
            c.icon(x + 14.0, y + 33.0, 24.0, "bolt", l.accent); l.bar(c, x + 46.0, y + 41.0, w - 66.0, 7.0, stamina, l.accent);
        }
        for (i, t) in g.lines.iter().enumerate() { l.tx(c, x + 18.0, y + 10.0 + bars + i as f32 * row, px, t, l.text, None, Align::Start); }
    }
    if !g.objective.is_empty() { Hud { look: l }.objective(c, &g.objective); }
    if g.ended {
        let w = (f.width(&g.banner, 56.0).max(f.width(&g.sub, 24.0)) + 120.0).min(sw - 40.0); let x = (sw - w) / 2.0; l.panel(c, x, 240.0, w, 180.0);
        l.text_center(c, (x, 262.0, w, 80.0), 56.0, &g.banner, l.accent); l.text_center(c, (x, 350.0, w, 40.0), 24.0, &g.sub, l.text);
    } else if !g.banner.is_empty() { let w = (f.width(&g.banner, 32.0) + 72.0).min(sw - 40.0); let x = (sw - w) / 2.0; let wide = g.lines.iter().map(|t| f.width(t, px)).fold(0.0f32, f32::max); let y = if x < 20.0 + (wide + 40.0).clamp(220.0, 520.0) + 10.0 { 92.0f32.max(50.0 + if g.show_vitals { 52.0 } else { 0.0 } + g.lines.len() as f32 * row) } else { 92.0 }; l.panel(c, x, y, w, 60.0); l.text_center(c, (x, y, w, 60.0), 32.0, &g.banner, l.text); }
}

// ---------------------------------------------------------------- HUD library
/// Ready-made HUD parts, each styled by the look. All take design-space coordinates.
pub struct Hud<'a> { pub look: &'a Look }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Crosshair { Dot, Cross, Circle, Brackets, Chevron, Plus }
pub static CROSSHAIRS: &[Crosshair] = &[Crosshair::Dot, Crosshair::Cross, Crosshair::Circle, Crosshair::Brackets, Crosshair::Chevron, Crosshair::Plus];
impl<'a> Hud<'a> {
    pub fn health_bar(&self, c: &mut Canvas, x: f32, y: f32, w: f32, frac: f32) { let l = self.look; l.panel(c, x - 10.0, y - 10.0, w + 56.0, 44.0 + 0.0, ); c.icon(x - 2.0, y - 4.0, 30.0, "favorite", l.bad); l.bar(c, x + 34.0, y + 2.0, w - 24.0, 16.0, frac, if frac > 0.6 { l.good } else if frac > 0.3 { l.accent } else { l.bad }); }
    pub fn hearts(&self, c: &mut Canvas, x: f32, y: f32, hp: f32, max: f32) { for i in 0..max.ceil() as i32 { let full = hp >= (i + 1) as f32; let half = !full && hp > i as f32; c.icon(x + i as f32 * 36.0, y, 34.0, if full { "favorite" } else if half { "heart_broken" } else { "favorite_border" }, if full || half { self.look.bad } else { a(self.look.dim, 0.8) }); } }
    pub fn score(&self, c: &mut Canvas, x: f32, y: f32, value: u64, label: &str) { let l = self.look; l.panel(c, x, y, 220.0, 74.0); c.font_id = l.font; c.text(x + 16.0, y + 8.0, 16.0, label, l.dim, None, Align::Start); c.text(x + 16.0, y + 28.0, 38.0, &value.to_string(), l.accent, None, Align::Start); }
    pub fn timer(&self, c: &mut Canvas, cx: f32, y: f32, secs: f32) { let l = self.look; let s = secs.max(0.0); let t = format!("{}:{:02}", (s / 60.0) as u32, (s % 60.0) as u32); l.panel(c, cx - 80.0, y, 160.0, 52.0); c.icon(cx - 66.0, y + 9.0, 32.0, "timer", if s < 10.0 { l.bad } else { l.dim }); l.text_center(c, (cx - 30.0, y, 100.0, 52.0), 30.0, &t, if s < 10.0 { l.bad } else { l.text }); }
    pub fn coins(&self, c: &mut Canvas, x: f32, y: f32, n: u32) { let l = self.look; l.panel(c, x, y, 150.0, 48.0); c.icon(x + 10.0, y + 7.0, 34.0, "paid", l.accent); c.font_id = l.font; c.text(x + 54.0, y + 8.0, 30.0, &n.to_string(), l.text, None, Align::Start); }
    pub fn ammo(&self, c: &mut Canvas, x: f32, y: f32, loaded: u32, max: u32) { for i in 0..max { let on = i < loaded; c.rrect(x + i as f32 * 14.0, y, 10.0, 28.0, 3.0, if on { self.look.accent } else { a(self.look.dim, 0.4) }); } }
    pub fn combo(&self, c: &mut Canvas, cx: f32, y: f32, n: u32, frac: f32) { let l = self.look; c.font_id = l.font; c.text(cx - 120.0, y, 44.0 + (n.min(20) as f32), &format!("x{n}"), l.accent, Some(240.0), Align::Center); l.bar(c, cx - 100.0, y + 64.0 + n.min(20) as f32, 200.0, 8.0, frac, l.accent); }
    pub fn objective(&self, c: &mut Canvas, text: &str) { let l = self.look; let f = font_pack(l.font); let w = (f.width(text, 24.0) + 80.0).min(1000.0); let x = (c.width() - w) / 2.0; l.panel(c, x, 640.0, w, 52.0); c.icon(x + 14.0, 648.0, 34.0, "flag", l.accent); l.text_center(c, (x + 40.0, 640.0, w - 40.0, 52.0), 24.0, text, l.text); }
    pub fn toast(&self, c: &mut Canvas, icon: &str, title: &str, body: &str, slide: f32) { let l = self.look; let x = c.width() - 360.0 * slide.clamp(0.0, 1.0) - 16.0; l.panel(c, x, 90.0, 344.0, 84.0); c.icon(x + 14.0, 108.0, 48.0, icon, l.accent); c.font_id = l.font; c.text(x + 76.0, 102.0, 24.0, title, l.text, Some(256.0), Align::Start); c.text(x + 76.0, 134.0, 17.0, body, l.dim, Some(256.0), Align::Start); }
    pub fn speedo(&self, c: &mut Canvas, cx: f32, cy: f32, r: f32, frac: f32, kmh: f32) { let l = self.look; c.disc(cx, cy, r, a([0.0, 0.0, 0.0, 1.0], 0.55)); c.arc(cx, cy, r, 10.0, 2.356, 7.069, a(l.dim, 0.5)); c.arc(cx, cy, r, 10.0, 2.356, 2.356 + 4.713 * frac.clamp(0.0, 1.0), if frac > 0.85 { l.bad } else { l.accent }); c.font_id = l.font; c.text(cx - 70.0, cy - 26.0, 44.0, &format!("{}", kmh.round() as i32), l.text, Some(140.0), Align::Center); c.text(cx - 70.0, cy + 22.0, 16.0, "KM/H", l.dim, Some(140.0), Align::Center); }
    pub fn minimap(&self, c: &mut Canvas, x: f32, y: f32, size: f32, dots: &[(f32, f32, Color)]) { let l = self.look; c.rrect(x - 4.0, y - 4.0, size + 8.0, size + 8.0, l.radius + 2.0, l.panel_edge); c.rrect(x, y, size, size, l.radius, [0.05, 0.08, 0.12, 0.9]); for (dx, dy, col) in dots { c.disc(x + size / 2.0 + dx * size / 2.0, y + size / 2.0 + dy * size / 2.0, 4.0, *col); } c.tri(Vec2::new(x + size / 2.0, y + size / 2.0 - 8.0), Vec2::new(x + size / 2.0 + 6.0, y + size / 2.0 + 6.0), Vec2::new(x + size / 2.0 - 6.0, y + size / 2.0 + 6.0), l.text); }
    pub fn crosshair(&self, c: &mut Canvas, cx: f32, cy: f32, kind: Crosshair) { let col = self.look.accent; let p = |dx: f32, dy: f32| Vec2::new(cx + dx, cy + dy);
        match kind { Crosshair::Dot => c.disc(cx, cy, 4.0, col), Crosshair::Cross => { for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] { c.line(p(dx * 6.0, dy * 6.0), p(dx * 18.0, dy * 18.0), 3.0, col); } }
            Crosshair::Circle => { c.ring(cx, cy, 16.0, 3.0, col); c.disc(cx, cy, 2.0, col); }
            Crosshair::Brackets => { for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] { c.line(p(sx * 16.0, sy * 16.0), p(sx * 16.0, sy * 6.0), 3.0, col); c.line(p(sx * 16.0, sy * 16.0), p(sx * 6.0, sy * 16.0), 3.0, col); } }
            Crosshair::Chevron => { c.line(p(-14.0, 6.0), p(0.0, -8.0), 4.0, col); c.line(p(14.0, 6.0), p(0.0, -8.0), 4.0, col); }
            Crosshair::Plus => { c.line(p(-14.0, 0.0), p(14.0, 0.0), 3.0, col); c.line(p(0.0, -14.0), p(0.0, 14.0), 3.0, col); c.disc(cx, cy, 2.5, [1.0, 0.2, 0.2, 1.0]); } } }
    /// On-screen touch controls: a stick base plus round action buttons with icons.
    pub fn touch_controls(&self, c: &mut Canvas, stick: Vec2, buttons: &[(&str, f32, f32)]) { let l = self.look; let (sx, sy) = (170.0, 560.0); c.disc(sx, sy, 80.0, [1.0, 1.0, 1.0, 0.12]); c.ring(sx, sy, 80.0, 3.0, a(l.text, 0.4)); c.disc(sx + stick.x * 40.0, sy + stick.y * 40.0, 36.0, a(l.accent, 0.8));
        for (ic, bx, by) in buttons { c.disc(*bx, *by, 44.0, [1.0, 1.0, 1.0, 0.14]); c.ring(*bx, *by, 44.0, 3.0, a(l.text, 0.45)); c.icon(*bx - 22.0, *by - 22.0, 44.0, ic, a(l.text, 0.9)); } }
    /// A full in-game overlay for a data-driven game: health, score, timer and objective. `hud lines` are drawn as a compact list.
    pub fn standard(&self, c: &mut Canvas, hp_frac: f32, score: u64, secs: f32, lines: &[String], objective: &str) { self.health_bar(c, 28.0, 26.0, 220.0, hp_frac); self.score(c, 16.0, 78.0, score, "SCORE"); self.timer(c, c.width() / 2.0, 16.0, secs);
        let l = self.look; c.font_id = l.font; for (i, s) in lines.iter().take(6).enumerate() { c.text(c.width() - 300.0, 20.0 + i as f32 * 28.0, 22.0, s, l.text, Some(280.0), Align::End); } if !objective.is_empty() { self.objective(c, objective); } }
}

// ---------------------------------------------------------------- splash and loading
/// The Sailor mark: a little boat on two waves. `grow` 0..1 animates it in.
pub fn logo(c: &mut Canvas, cx: f32, cy: f32, size: f32, grow: f32, hull: Color, sail: Color, wave: Color) {
    let g = grow.clamp(0.0, 1.0); let e = 1.0 - (1.0 - g).powi(3); let s = size * (0.4 + 0.6 * e); let p = |dx: f32, dy: f32| Vec2::new(cx + dx * s, cy + dy * s + (1.0 - e) * 20.0);
    let al = |col: Color| a(col, e);
    c.poly(&[p(-0.55, 0.18), p(0.55, 0.18), p(0.38, 0.4), p(-0.38, 0.4)], al(hull));
    c.line(p(0.0, -0.62), p(0.0, 0.2), s * 0.05, al(hull));
    c.tri(p(0.04, -0.6), p(0.04, 0.12), p(0.5, 0.12), al(sail)); c.tri(p(-0.04, -0.4), p(-0.04, 0.12), p(-0.42, 0.12), al(lit(sail, 0.85)));
    c.tri(p(0.0, -0.62), p(0.0, -0.74), p(0.16, -0.68), al(wave));
    for (i, k) in [0.66, 0.8].iter().enumerate() { let y = *k; let off = (i as f32) * 0.18; let n = 6; for j in 0..n { let x0 = -0.7 + off + j as f32 * 0.26; c.arc(cx + (x0 + 0.13) * s, cy + y * s + (1.0 - e) * 20.0, 0.13 * s, s * 0.045, std::f32::consts::PI, std::f32::consts::TAU, al(wave)); } }
}
#[derive(Clone, Debug)]
pub struct Splash { pub title: String, pub subtitle: String, pub seconds: f32 }
impl Default for Splash { fn default() -> Self { Self { title: "SAILOR".into(), subtitle: "Made with Sailor".into(), seconds: 2.8 } } }
/// Draw the splash screen at time `t` (seconds). Returns true when it has finished. The boat grows in, the title types on, then everything fades.
pub fn splash(c: &mut Canvas, look: &Look, sp: &Splash, t: f32) -> bool {
    let w = c.width(); look.background(c);
    let fade = if t > sp.seconds - 0.5 { ((sp.seconds - t) / 0.5).clamp(0.0, 1.0) } else { 1.0 };
    let cx = w / 2.0;
    c.disc(cx, 330.0, 190.0 + 14.0 * (t * 1.5).sin(), a(look.accent, 0.10 * fade)); c.disc(cx, 330.0, 130.0, a(look.accent, 0.10 * fade));
    logo(c, cx, 300.0, 190.0, t / 0.9, a(look.panel_edge, fade), a(look.accent, fade), a(look.text, fade));
    let shown = ((t - 0.7) / 0.9).clamp(0.0, 1.0); let n = (sp.title.chars().count() as f32 * shown).ceil() as usize; let part: String = sp.title.chars().take(n).collect();
    c.font_id = look.font; let px = 76.0; let f = font_pack(look.font); let tw = f.width(&sp.title, px);
    c.text(cx - tw / 2.0, 450.0, px, &part, a(look.text, fade), None, Align::Start);
    let sub = ((t - 1.6) / 0.6).clamp(0.0, 1.0); c.text(0.0, 548.0, 24.0, &sp.subtitle, a(look.dim, sub * fade), Some(w), Align::Center);
    t >= sp.seconds
}
pub static TIPS: &[&str] = &["Tip: hold sprint to drift around corners.", "Tip: pick up coins to unlock new looks.", "Tip: your progress saves automatically.", "Tip: describe a change and Sailor will remix the game.", "Tip: enemies telegraph before they attack. Watch for it."];
/// Draw the loading screen: boat, spinner, progress bar with percentage and a rotating tip. `progress` 0..1, `t` seconds since it appeared.
pub fn loading(c: &mut Canvas, look: &Look, title: &str, progress: f32, t: f32, tips: &[String]) {
    let w = c.width(); let cx = w / 2.0; look.background(c);
    logo(c, cx, 250.0, 120.0 + 4.0 * (t * 2.0).sin(), 1.0, look.panel_edge, look.accent, look.text);
    c.font_id = look.font; c.text(0.0, 345.0, 46.0, title, look.text, Some(w), Align::Center);
    for i in 0..12 { let ang = i as f32 / 12.0 * std::f32::consts::TAU - t * 5.0; let k = (i as f32 / 12.0 + 0.0).fract(); let tail = (1.0 - ((t * 0.8 - k).rem_euclid(1.0))).powi(2); c.disc(cx + ang.cos() * 22.0, 440.0 + ang.sin() * 22.0, 3.5, a(look.accent, 0.25 + 0.75 * tail)); }
    let (bw, bx, by) = (560.0, cx - 280.0, 500.0); look.bar(c, bx, by, bw, 22.0, progress, look.accent);
    // moving shine across the filled part
    let fill = bw * progress.clamp(0.0, 1.0); if fill > 40.0 { let sx = bx + ((t * 0.6).fract()) * fill; c.rect(sx - 10.0, by + 2.0, 20.0_f32.min(bx + fill - sx), 6.0, [1.0, 1.0, 1.0, 0.25]); }
    c.text(0.0, by + 34.0, 22.0, &format!("{}%", (progress.clamp(0.0, 1.0) * 100.0).round() as i32), look.text, Some(w), Align::Center);
    let tip: String = if tips.is_empty() { TIPS[((t / 3.0) as usize) % TIPS.len()].to_string() } else { tips[((t / 3.0) as usize) % tips.len()].clone() };
    let ta = ((t % 3.0).min(3.0 - t % 3.0) / 0.4).clamp(0.0, 1.0); c.text(0.0, 620.0, 22.0, &tip, a(look.dim, ta), Some(w), Align::Center);
}

// ---------------------------------------------------------------- sheets (for review and docs)
/// Render a whole pack to quads: "icons", "fonts", "looks", "buttons", "hud", "splash", "loading", "crosshairs". Used by `--ui-sheet`.
pub fn sheet(name: &str, look_id: &str, w: u32, h: u32, t: f32) -> Option<Vec<crate::hud::HudVertex>> {
    let l = look(look_id); let mut c = Canvas::new(w, h); l.background(&mut c); c.font_id = l.font;
    match name {
        "icons" => { let sets = ["hud", "controls", "shop", "audio", "vehicles", "world", "sports", "social"]; c.font_id = "dejavu";
            for (si, s) in sets.iter().enumerate() { let y = 14.0 + si as f32 * 88.0; c.text(16.0, y, 14.0, s, l.dim, None, Align::Start); for (i, n) in icon_set(s).iter().take(22).enumerate() { c.icon(14.0 + i as f32 * 57.0, y + 22.0, 44.0, n, l.text); } } }
        "fonts" => { let ids = font_ids(); for (i, id) in ids.iter().enumerate() { let (col, row) = (i % 3, i / 3); let (x, y) = (20.0 + col as f32 * 420.0, 10.0 + row as f32 * 100.0); c.font_id = "dejavu"; c.text(x, y, 12.0, id, l.dim, None, Align::Start); c.font_id = Box::leak(id.to_string().into_boxed_str()); c.text(x, y + 16.0, 36.0, "Sailor 0123 Go!", l.text, Some(400.0), Align::Start); } }
        "looks" => { for (i, k) in LOOKS.iter().enumerate() { let (col, row) = (i % 5, i / 5); let (x, y) = (20.0 + col as f32 * 250.0, 20.0 + row as f32 * 340.0);
            k.panel(&mut c, x, y, 232.0, 320.0); c.font_id = k.font; c.text(x + 14.0, y + 14.0, 30.0, k.name, k.text, Some(204.0), Align::Start);
            k.button(&mut c, x + 16.0, y + 70.0, 200.0, 50.0, "PLAY", Some("play_arrow"), ButtonState::Normal); k.button(&mut c, x + 16.0, y + 134.0, 200.0, 50.0, "SHOP", Some("storefront"), ButtonState::Focus); k.button(&mut c, x + 16.0, y + 198.0, 200.0, 50.0, "LOCKED", Some("lock"), ButtonState::Disabled);
            k.bar(&mut c, x + 16.0, y + 270.0, 200.0, 18.0, 0.7, k.good); } }
        "buttons" => { let sts = [ButtonState::Normal, ButtonState::Focus, ButtonState::Pressed, ButtonState::Disabled]; for (si, st) in sts.iter().enumerate() { l.button(&mut c, 40.0 + si as f32 * 300.0, 60.0, 260.0, 64.0, ["PLAY", "FOCUSED", "PRESSED", "DISABLED"][si], Some(["play_arrow", "star", "bolt", "lock"][si]), *st); }
            for (i, k) in LOOKS.iter().enumerate() { k.button(&mut c, 40.0 + (i % 4) as f32 * 300.0, 190.0 + (i / 4) as f32 * 100.0, 260.0, 64.0, k.name, Some("sports_esports"), ButtonState::Normal); } }
        "hud" => { let h = Hud { look: l }; h.standard(&mut c, 0.7, 12450, 83.0, &["COINS 12/20".into(), "ENEMIES 3".into()], "DRIVE INTO THE MONKEYS"); h.hearts(&mut c, 40.0, 190.0, 2.5, 5.0); h.coins(&mut c, 40.0, 250.0, 320); h.ammo(&mut c, 40.0, 320.0, 7, 12); h.combo(&mut c, 640.0, 200.0, 7, 0.6);
            h.speedo(&mut c, 1130.0, 560.0, 70.0, 0.62, 148.0); h.minimap(&mut c, 1070.0, 195.0, 170.0, &[(0.3, -0.4, l.bad), (-0.5, 0.2, l.good), (0.1, 0.6, l.accent)]); h.toast(&mut c, "emoji_events", "ACHIEVEMENT", "Squashed 10 monkeys", 1.0);
            h.touch_controls(&mut c, Vec2::new(0.4, -0.2), &[("bolt", 1100.0, 420.0), ("rocket_launch", 1190.0, 330.0)]); h.crosshair(&mut c, 640.0, 360.0, Crosshair::Cross); }
        "crosshairs" => { let h = Hud { look: l }; for (i, k) in CROSSHAIRS.iter().enumerate() { h.crosshair(&mut c, 120.0 + i as f32 * 200.0, 200.0, *k); } }
        "splash" => { splash(&mut c, l, &Splash::default(), t); }
        "loading" => { loading(&mut c, l, "Monkey Road Rage", 0.64, t, &[]); }
        "shop" => { let row = |t: &str, d: &str, p: &str, i: &str| crate::monetize::ShopRow { title: t.into(), detail: d.into(), price: p.into(), icon: i.into(), ..Default::default() };
            let mut rows = vec![row("Repair kit", "Fully repairs your car.", "$0.99", "build"), row("Head start", "Start with 3 monkeys squashed.", "$1.99", "bolt")];
            rows[1].owned = true; rows.push(crate::monetize::ShopRow { title: "Watch an ad: repair".into(), detail: String::new(), price: "FREE".into(), icon: "smart_display".into(), ad: true, ..Default::default() });
            crate::monetize::draw_shop(&mut c, l, &crate::monetize::ShopView { title: "SHOP".into(), rows, selected: 0, note: String::new() }); }
        _ => return None,
    }
    Some(c.v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn every_font_pack_parses_and_draws_latin_with_hebrew_fallback() {
        for p in FONT_PACKS { let f = font_pack(p.id); let (runs, w, _) = f.layout("Sailor 123", 30.0, None, Align::Start); assert!(runs.len() > 20 && w > 60.0, "{} draws: {} runs", p.id, runs.len()); }
        let (r, _, _) = font_pack("bangers").layout("שלום", 30.0, None, Align::Start); assert!(r.len() > 20, "Hebrew falls back to the default font");
        assert_eq!(font_ids().len(), FONT_PACKS.len() + 1);
    }
    #[test] fn icon_set_is_large_and_every_curated_name_exists() {
        assert!(icon_count() > 2000, "{}", icon_count());
        for (set, names) in ICON_SETS { for n in *names { assert!(icon_char(n).is_some(), "icon set {set} names unknown icon {n}"); } }
        let (runs, _, _) = icon_font().layout(&icon_char("favorite").unwrap().to_string(), 40.0, None, Align::Start); assert!(runs.len() > 10, "icon glyph has ink");
    }
    #[test] fn every_look_uses_a_real_font_and_readable_text() {
        assert_eq!(LOOKS.len(), 10);
        for l in LOOKS { assert!(font_ids().contains(&l.font), "{} font {}", l.id, l.font);
            let lum = |c: Color| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            // text must contrast with its panel (alpha-blended over the sky) and button text with the button
            let under = mix(l.sky_top, l.sky_bottom, 0.5); let panel = mix(under, [l.panel[0], l.panel[1], l.panel[2], 1.0], l.panel[3]);
            assert!((lum(l.text) - lum(panel)).abs() > 0.3, "{} text vs panel", l.id);
            let btn = mix(panel, [l.button[0], l.button[1], l.button[2], 1.0], l.button[3]); assert!((lum(l.button_text) - lum(btn)).abs() > 0.2 || l.button_style == ButtonStyle::Outline || l.button_style == ButtonStyle::Glow, "{} button text", l.id); }
        assert_eq!(look("nope").id, "toon");
    }
    #[test] fn all_sheets_render_for_every_look_and_splash_finishes() {
        for n in ["icons", "fonts", "looks", "buttons", "hud", "crosshairs", "splash", "loading"] { for l in LOOKS { let v = sheet(n, l.id, 1280, 720, 1.5).unwrap(); assert!(v.len() > 300 && v.len() % 3 == 0, "{n}/{}: {}", l.id, v.len()); assert!(v.iter().all(|q| q.pos[0].is_finite() && q.pos[1].is_finite() && q.color.iter().all(|x| x.is_finite()))); } }
        assert!(sheet("nope", "toon", 1280, 720, 0.0).is_none());
        let mut c = Canvas::new(1280, 720); assert!(!splash(&mut c, look("neon"), &Splash::default(), 1.0)); assert!(splash(&mut c, look("neon"), &Splash::default(), 3.0));
    }
    #[test] fn a_games_ui_block_is_validated_and_the_splash_appears_over_its_hud() {
        let text = include_str!("../games/monkey_road_rage.json");
        let (p, w) = crate::game::Project::from_json(text).expect("monkey road rage has a ui block"); assert!(w.iter().all(|i| !format!("{i:?}").contains("ui.")), "{w:?}");
        assert_eq!(p.ui.as_ref().unwrap().look, "toon");
        let bad = text.replace("\"look\": \"toon\"", "\"look\": \"vaporwave\""); assert!(crate::game::Project::from_json(&bad).is_err(), "unknown look is rejected with the list of real ones");
        let mut s = crate::gamerules::instantiate(p); s.step();
        let h = crate::hud::HudState::from_sim(&s); assert!(h.splash.is_some(), "splash shows at the start");
        let with = h.layout(1280, 720).len(); let mut h2 = h.clone(); h2.splash = None; assert!(with > h2.layout(1280, 720).len() + 500, "splash adds quads on top of the HUD");
        for _ in 0..(3.0 / crate::sim::STEP) as usize { s.step(); } assert!(crate::hud::HudState::from_sim(&s).splash.is_none(), "splash ends after its seconds");
    }
    #[test] fn loading_screen_progress_changes_the_bar() { let (mut a1, mut a2) = (Canvas::new(1280, 720), Canvas::new(1280, 720)); loading(&mut a1, look("toon"), "T", 0.1, 0.0, &[]); loading(&mut a2, look("toon"), "T", 0.9, 0.0, &[]); assert_ne!(a1.v, a2.v); }
}
