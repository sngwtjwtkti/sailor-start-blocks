//! HUD state derived from the simulation, laid out as screen-space quads (bars, pips and a 3×5 pixel font).
use crate::{ai::AiState, sim::{Sim, MAX_HEALTH, MAX_STAMINA}};

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct HudVertex { pub pos: [f32; 2], pub color: [f32; 4] }

#[derive(Clone, Debug, PartialEq)]
pub struct HudState {
    pub score: u32, pub active_chunks: usize, pub guards: Vec<AiState>, pub health: f32, pub stamina: f32,
    pub coins_left: usize, pub objective: String,
    /// Present when a data-driven game is running: replaces the demo's panels.
    pub game: Option<crate::gamerules::GameHud>,
    /// Splash screen to draw over everything: (look id, title, subtitle, seconds since start, total seconds). Only games with a `ui` block set this.
    pub splash: Option<(String, String, String, f32, f32)>,
    /// What people are saying right now: just above the head, words, seconds since they started, seconds left.
    pub speech: Vec<(glam::Vec3, String, f32, f32)>,
    /// Opponents: where their bar hangs, health left, health a moment ago, seconds since the last blow. And the streaks blades leave.
    pub foes: Vec<(glam::Vec3, [f32; 3])>, pub trails: Vec<Vec<(glam::Vec3, glam::Vec3)>>,
    /// The camera this frame is seen through; without it nothing is pinned to the world.
    pub view: Option<glam::Mat4>,
}
impl HudState {
    pub fn from_sim(s: &Sim) -> Self {
        let mut guards: Vec<AiState> = s.ecs.entities().filter_map(|e| s.brains.get(e).map(|b| b.state)).collect();
        guards.truncate(12);
        let coins_left = s.ecs.entities().filter(|&e| s.pickups.get(e).is_some()).count();
        let zone_done = s.ecs.entities().any(|e| s.triggers.get(e).is_some_and(|t| t.entered > 0));
        let objective = if s.health <= 0.0 { "CAUGHT - GAME OVER".into() }
            else if coins_left > 0 { format!("COLLECT COINS {coins_left} LEFT") }
            else if !zone_done { "REACH THE BLUE ZONE".into() } else { "ALL OBJECTIVES DONE".into() };
        let speech = s.ecs.entities().filter_map(|e| { let l = s.actors.get(e)?; let x = l.features.line.as_ref()?; Some((s.ecs.transforms.get(e)?.position + glam::Vec3::Y * (l.actor.eye_height() - l.foot + 0.24), x.text.clone(), x.t, x.secs - x.t)) }).collect();
        let foes = s.fighters.iter().filter(|f| Some(f.who) != s.player && f.vigour[2] < 6.0).filter_map(|f| { let l = s.actors.get(f.who)?; Some((s.ecs.transforms.get(f.who)?.position + glam::Vec3::Y * (l.actor.eye_height() - l.foot + 0.34), f.vigour)) }).collect(); let trails = s.fighters.iter().filter(|f| f.trail.len() > 1).map(|f| f.trail.clone()).collect();
        Self { speech, foes, trails, view: None, score: s.score, active_chunks: s.streamer.active_count(), guards, health: s.health.clamp(0.0, MAX_HEALTH),
            stamina: s.stamina.clamp(0.0, MAX_STAMINA), coins_left, objective, game: s.game.as_ref().map(|g| g.hud(s)),
            splash: s.game.as_ref().and_then(|g| g.p.ui.as_ref().filter(|u| u.splash && g.elapsed < u.splash_seconds).map(|u| (u.look.clone(), u.splash_title.clone().unwrap_or_else(|| g.p.name.clone()), u.splash_subtitle.clone().unwrap_or_else(|| "Made with Sailor".into()), g.elapsed, u.splash_seconds))) }
    }
    /// Pins speech bubbles to the people speaking, as seen through this camera.
    pub fn seen(mut self, view_proj: glam::Mat4) -> Self { self.view = Some(view_proj); self }
    pub fn alerted(&self) -> usize { self.guards.iter().filter(|g| **g == AiState::Chase).count() }

    /// Build triangles in NDC for a `w`×`h` target. Layout is in a 1280×720 design space scaled to the real height.
    pub fn layout(&self, w: u32, h: u32) -> Vec<HudVertex> {
        let mut q = Quads { v: vec![], w: w.max(1) as f32, h: h.max(1) as f32, k: h.max(1) as f32 / 720.0 };
        let panel = [0.02, 0.03, 0.06, 0.62];
        if let Some(g) = &self.game { let mut c = crate::widgets::Canvas::new(w, h); if let Some(m) = self.view { for t in &self.trails { crate::uipack::streak(&mut c, m, t); } for (at, v) in &self.foes { crate::uipack::foe_bar(&mut c, m, *at, *v); } for (at, text, age, left) in &self.speech { crate::uipack::speech(&mut c, crate::uipack::look(&g.look), m, *at, text, (age / 0.15).min(left / 0.25).clamp(0.0, 1.0)); } } crate::uipack::game_hud(&mut c, crate::uipack::look(&g.look), g, self.health / MAX_HEALTH, self.stamina / MAX_STAMINA); q.v.extend(c.v);
            if let Some((look, title, sub, t, secs)) = &self.splash { let mut c = crate::widgets::Canvas::new(w, h); crate::uipack::splash(&mut c, crate::uipack::look(look), &crate::uipack::Splash { title: title.clone(), subtitle: sub.clone(), seconds: *secs }, *t); q.v.extend(c.v); }
            if let Some((look, view)) = self.game.as_ref().and_then(|g| g.shop.as_ref()) { let mut c = crate::widgets::Canvas::new(w, h); crate::monetize::draw_shop(&mut c, crate::uipack::look(look), view); q.v.extend(c.v); }
            return q.v; }
        // Top-left: score + vitals.
        q.rect(16.0, 16.0, 300.0, 112.0, panel);
        q.text(30.0, 28.0, 4.0, "SCORE", [0.75, 0.8, 0.9, 1.0]);
        q.text(30.0, 56.0, 6.0, &self.score.to_string(), [1.0, 0.82, 0.15, 1.0]);
        q.bar(140.0, 34.0, 160.0, 14.0, self.health / MAX_HEALTH, [0.9, 0.18, 0.2, 1.0]);
        q.bar(140.0, 58.0, 160.0, 10.0, self.stamina / MAX_STAMINA, [0.25, 0.85, 0.45, 1.0]);
        q.text(140.0, 80.0, 3.0, "HP", [0.9, 0.9, 0.9, 1.0]); q.text(170.0, 80.0, 3.0, "STAMINA", [0.9, 0.9, 0.9, 1.0]);
        // Top-right: guard state pips and streaming readout (right-anchored to the real width).
        let right = q.w / q.k - 16.0;
        let pw = 26.0 * self.guards.len().max(1) as f32 + 20.0;
        q.rect(right - pw.max(170.0), 16.0, pw.max(170.0), 70.0, panel);
        for (i, g) in self.guards.iter().enumerate() {
            let c = match g { AiState::Idle => [0.6, 0.6, 0.65, 1.0], AiState::Patrol => [0.95, 0.6, 0.15, 1.0],
                AiState::Chase => [0.95, 0.15, 0.15, 1.0], AiState::Cooldown => [0.6, 0.3, 0.85, 1.0] };
            q.rect(right - pw.max(170.0) + 12.0 + i as f32 * 26.0, 26.0, 18.0, 18.0, c);
        }
        q.text(right - pw.max(170.0) + 12.0, 56.0, 3.0, &format!("CHUNKS {}", self.active_chunks), [0.8, 0.85, 0.95, 1.0]);
        // Alert banner while any guard is chasing.
        if self.alerted() > 0 { let t = "ALERT"; let tw = text_width(t, 5.0); q.text((q.w / q.k - tw) / 2.0, 24.0, 5.0, t, [1.0, 0.25, 0.2, 1.0]); }
        // Bottom-centre objective.
        let tw = text_width(&self.objective, 4.0); let x = (q.w / q.k - tw) / 2.0;
        q.rect(x - 16.0, 720.0 - 64.0, tw + 32.0, 44.0, panel);
        q.text(x, 720.0 - 52.0, 4.0, &self.objective, [1.0, 1.0, 1.0, 1.0]);
        q.v
    }
}

struct Quads { v: Vec<HudVertex>, w: f32, h: f32, k: f32 }
impl Quads {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        let n = |px: f32, py: f32| [px * self.k / self.w * 2.0 - 1.0, 1.0 - py * self.k / self.h * 2.0];
        let (a, b, c, d) = (n(x, y), n(x + w, y), n(x + w, y + h), n(x, y + h));
        for pos in [a, b, c, a, c, d] { self.v.push(HudVertex { pos, color }); }
    }
    fn bar(&mut self, x: f32, y: f32, w: f32, h: f32, fill: f32, color: [f32; 4]) {
        self.rect(x, y, w, h, [0.0, 0.0, 0.0, 0.7]);
        let f = if fill.is_finite() { fill.clamp(0.0, 1.0) } else { 0.0 };
        if f > 0.0 { self.rect(x + 2.0, y + 2.0, (w - 4.0) * f, h - 4.0, color); }
    }
    fn text(&mut self, x: f32, y: f32, px: f32, s: &str, color: [f32; 4]) {
        let mut cx = x;
        for ch in s.chars() {
            let g = glyph(ch);
            for (row, bits) in g.iter().enumerate() { for col in 0..3 {
                if bits & (0b100 >> col) != 0 { self.rect(cx + col as f32 * px, y + row as f32 * px, px, px, color); }
            } }
            cx += 4.0 * px;
        }
    }
}
pub fn text_width(s: &str, px: f32) -> f32 { (s.chars().count() as f32 * 4.0 - 1.0).max(0.0) * px }

/// 3×5 bitmap font, one 3-bit row per entry (MSB = left column). Unknown characters render blank.
pub fn glyph(c: char) -> [u8; 5] {
    match c.to_ascii_uppercase() {
        '0' => [7, 5, 5, 5, 7], '1' => [2, 6, 2, 2, 7], '2' => [7, 1, 7, 4, 7], '3' => [7, 1, 3, 1, 7], '4' => [5, 5, 7, 1, 1],
        '5' => [7, 4, 7, 1, 7], '6' => [7, 4, 7, 5, 7], '7' => [7, 1, 2, 2, 2], '8' => [7, 5, 7, 5, 7], '9' => [7, 5, 7, 1, 7],
        'A' => [2, 5, 7, 5, 5], 'B' => [6, 5, 6, 5, 6], 'C' => [7, 4, 4, 4, 7], 'D' => [6, 5, 5, 5, 6], 'E' => [7, 4, 6, 4, 7],
        'F' => [7, 4, 6, 4, 4], 'G' => [7, 4, 5, 5, 7], 'H' => [5, 5, 7, 5, 5], 'I' => [7, 2, 2, 2, 7], 'J' => [1, 1, 1, 5, 7],
        'K' => [5, 5, 6, 5, 5], 'L' => [4, 4, 4, 4, 7], 'M' => [5, 7, 7, 5, 5], 'N' => [6, 5, 5, 5, 5], 'O' => [7, 5, 5, 5, 7],
        'P' => [7, 5, 7, 4, 4], 'Q' => [7, 5, 5, 7, 1], 'R' => [6, 5, 6, 5, 5], 'S' => [7, 4, 7, 1, 7], 'T' => [7, 2, 2, 2, 2],
        'U' => [5, 5, 5, 5, 7], 'V' => [5, 5, 5, 5, 2], 'W' => [5, 5, 7, 7, 5], 'X' => [5, 5, 2, 5, 5], 'Y' => [5, 5, 2, 2, 2],
        'Z' => [7, 1, 2, 4, 7], '-' => [0, 0, 7, 0, 0], '/' => [1, 1, 2, 4, 4], ':' => [0, 2, 0, 2, 0], '!' => [2, 2, 2, 0, 2], '.' => [0, 0, 0, 0, 2], ',' => [0, 0, 0, 2, 4], '+' => [0, 2, 7, 2, 0], '?' => [7, 1, 3, 0, 2], '%' => [5, 1, 2, 4, 5], _ => [0; 5],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    #[test]
    fn hud_tracks_the_demo_world() {
        let s = Sim::demo();
        let h = HudState::from_sim(&s);
        assert_eq!((h.score, h.guards.len(), h.coins_left), (0, 3, 4));
        assert_eq!(h.health, MAX_HEALTH);
        assert_eq!(h.active_chunks, 25);
        assert_eq!(h.objective, "COLLECT COINS 4 LEFT");
    }
    #[test]
    fn full_objective_loop_completes() {
        let mut s = Sim::demo(); let p = s.player.unwrap();
        let mut seen = vec![HudState::from_sim(&s).objective];
        let goto = |s: &mut Sim, at: Vec3| { for _ in 0..3 { s.ecs.transforms.get_mut(p).unwrap().position = at; s.step(); } };
        let coins: Vec<Vec3> = s.ecs.entities().filter(|&e| s.pickups.get(e).is_some()).map(|e| s.ecs.transforms.get(e).unwrap().position).collect();
        for c in coins { goto(&mut s, c); seen.push(HudState::from_sim(&s).objective); }
        assert_eq!(s.score > 0, true);
        assert_eq!(seen.last().unwrap(), "REACH THE BLUE ZONE");
        let zone = s.ecs.entities().find(|&e| s.triggers.get(e).is_some()).map(|e| s.ecs.transforms.get(e).unwrap().position).unwrap();
        goto(&mut s, zone);
        assert_eq!(HudState::from_sim(&s).objective, "ALL OBJECTIVES DONE");
        assert_eq!(seen[..4], ["COLLECT COINS 4 LEFT", "COLLECT COINS 3 LEFT", "COLLECT COINS 2 LEFT", "COLLECT COINS 1 LEFT"]);
    }
    #[test]
    fn layout_is_triangles_inside_the_screen() {
        let mut s = Sim::demo(); s.score = 1234567; s.health = f32::NAN;
        let mut h = HudState::from_sim(&s); h.health = f32::NAN;
        for (w, hh) in [(1280, 720), (720, 1280), (1, 1)] {
            let v = h.layout(w, hh);
            assert!(!v.is_empty() && v.len() % 3 == 0);
            assert!(v.iter().all(|p| p.pos.iter().all(|c| c.is_finite() && (-1.001..=1.001).contains(c))), "{w}x{hh}");
        }
    }
    #[test]
    fn font_covers_hud_text_and_vertex_layout_is_24_bytes() {
        for c in "SCORE HP STAMINA CHUNKS ALERT COLLECT COINS LEFT REACH THE BLUE ZONE ALL OBJECTIVES DONE CAUGHT GAME OVER 0123456789".chars() {
            assert!(c == ' ' || glyph(c) != [0; 5], "{c} missing");
        }
        assert_eq!(std::mem::size_of::<HudVertex>(), 24);
    }
}
