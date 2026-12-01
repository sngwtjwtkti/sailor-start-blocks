//! Native 2D games (the genres the live platform ships): endless/goal **runner**, **match-3**, **quiz**.
//! Like the 3D contract (game.rs) each game is one JSON file, validated with plain-English errors and proven winnable
//! by a built-in bot. 2D games draw as screen-space quads + real text through `widgets::Canvas`, in 1280×720 design units.
//!   { "sailor2d": 1, "name": "...", "kind": "match3", "match3": { ... } }
use crate::{game::Issue, text::Align, widgets::{Canvas, Color}};
use glam::Vec2;
use serde::{Deserialize, Serialize};

pub const W: f32 = 1280.0;
pub const H: f32 = 720.0;
pub const DT: f32 = 1.0 / 60.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project2D { pub sailor2d: u32, pub name: String, pub kind: String, #[serde(default)] pub runner: Option<RunnerSpec>, #[serde(default)] pub match3: Option<Match3Spec>, #[serde(default)] pub quiz: Option<QuizSpec> }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerSpec {
    #[serde(default = "d_speed")] pub speed: f32, #[serde(default = "d_speedup")] pub speedup: f32, #[serde(default)] pub seed: u64,
    /// Metres to run to win. 0 = endless (score only).
    #[serde(default = "d_goal")] pub goal_metres: f32, #[serde(default = "d_lives")] pub lives: u32,
    #[serde(default = "d_gap")] pub gap: [f32; 2], #[serde(default = "d_coin")] pub coin_chance: f32,
}
fn d_speed() -> f32 { 380.0 } fn d_speedup() -> f32 { 0.01 } fn d_goal() -> f32 { 150.0 } fn d_lives() -> u32 { 3 } fn d_gap() -> [f32; 2] { [0.9, 1.7] } fn d_coin() -> f32 { 0.6 }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Match3Spec { #[serde(default = "d_dim")] pub rows: usize, #[serde(default = "d_dim")] pub cols: usize, #[serde(default = "d_kinds")] pub kinds: u8, #[serde(default = "d_moves")] pub moves: u32, pub target: u32, #[serde(default)] pub seed: u64 }
fn d_dim() -> usize { 8 } fn d_kinds() -> u8 { 5 } fn d_moves() -> u32 { 20 }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question { pub q: String, pub choices: Vec<String>, pub answer: usize }
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuizSpec { pub questions: Vec<Question>, #[serde(default = "d_secs")] pub seconds_per_question: f32, #[serde(default = "d_pass")] pub pass_fraction: f32 }
fn d_secs() -> f32 { 15.0 } fn d_pass() -> f32 { 0.6 }

impl Project2D {
    pub fn from_json(text: &str) -> Result<(Project2D, Vec<Issue>), Vec<Issue>> {
        let p: Project2D = serde_json::from_str(text).map_err(|e| vec![Issue { severity: "error", path: format!("line {} column {}", e.line(), e.column()), message: format!("{e}") }])?;
        let issues = p.validate();
        if issues.iter().any(|i| i.severity == "error") { Err(issues) } else { Ok((p, issues)) }
    }
    pub fn validate(&self) -> Vec<Issue> {
        let e = |p: &str, m: &str| Issue { severity: "error", path: p.into(), message: m.into() };
        let mut v = vec![];
        if self.sailor2d != 1 { v.push(e("sailor2d", "contract version must be 1")); }
        match self.kind.as_str() {
            "runner" => match &self.runner { None => v.push(e("runner", "kind is runner: add a `runner` section")), Some(r) => {
                if !(100.0..=900.0).contains(&r.speed) { v.push(e("runner.speed", "speed must be 100..900 px/s")); }
                if r.lives == 0 || r.lives > 9 { v.push(e("runner.lives", "lives must be 1..9")); }
                if r.gap[0] < 0.5 || r.gap[0] > r.gap[1] { v.push(e("runner.gap", "gap is [min,max] seconds between obstacles, min at least 0.5")); }
                if !(0.0..=1.0).contains(&r.coin_chance) { v.push(e("runner.coin_chance", "0..1")); }
                if r.goal_metres < 0.0 { v.push(e("runner.goal_metres", "must be >= 0")); } } },
            "match3" => match &self.match3 { None => v.push(e("match3", "kind is match3: add a `match3` section")), Some(m) => {
                if !(4..=10).contains(&m.rows) || !(4..=10).contains(&m.cols) { v.push(e("match3.rows", "rows and cols must be 4..10")); }
                if !(3..=8).contains(&m.kinds) { v.push(e("match3.kinds", "kinds (colours) must be 3..8")); }
                if m.moves == 0 || m.moves > 200 { v.push(e("match3.moves", "moves must be 1..200")); }
                if m.target == 0 { v.push(e("match3.target", "target score must be above 0")); } } },
            "quiz" => match &self.quiz { None => v.push(e("quiz", "kind is quiz: add a `quiz` section")), Some(q) => {
                if q.questions.is_empty() || q.questions.len() > 100 { v.push(e("quiz.questions", "1..100 questions")); }
                for (i, x) in q.questions.iter().enumerate() {
                    if !(2..=4).contains(&x.choices.len()) { v.push(e(&format!("quiz.questions[{i}].choices"), "each question needs 2 to 4 choices")); }
                    if x.answer >= x.choices.len() { v.push(e(&format!("quiz.questions[{i}].answer"), &format!("answer is a 0-based index into choices (0..{})", x.choices.len().saturating_sub(1)))); }
                    if x.q.trim().is_empty() { v.push(e(&format!("quiz.questions[{i}].q"), "question text is empty")); }
                }
                if !(3.0..=120.0).contains(&q.seconds_per_question) { v.push(e("quiz.seconds_per_question", "3..120")); }
                if !(0.0..=1.0).contains(&q.pass_fraction) { v.push(e("quiz.pass_fraction", "0..1")); } } },
            k => v.push(e("kind", &format!("unknown kind '{k}'. Use runner, match3 or quiz"))),
        }
        v
    }
    pub fn start(&self) -> Game2D {
        match self.kind.as_str() {
            "runner" => Game2D::Runner(Runner::new(self.runner.clone().unwrap_or_else(|| serde_json::from_str("{}").unwrap()))),
            "match3" => Game2D::Match3(Match3::new(self.match3.clone().unwrap())),
            _ => Game2D::Quiz(Quiz::new(self.quiz.clone().unwrap())),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Status2D { Playing, Won, Lost }
#[derive(Clone, Copy, Debug, Default)]
pub struct In2D { pub tap: Option<Vec2>, pub jump: bool, pub choice: Option<usize> }

fn rnd(s: &mut u64) -> f32 { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; ((*s >> 40) as f32) / 16_777_216.0 }
fn seed_of(s: u64) -> u64 { (s ^ 0x9E37_79B9_7F4A_7C15) | 1 }

// ---------------------------------------------------------------- runner
const GROUND: f32 = 560.0; const PX: f32 = 220.0; const PW: f32 = 44.0; const PH: f32 = 64.0;
const JUMP_V: f32 = 900.0; const GRAV: f32 = 2400.0;
#[derive(Clone, Debug)]
pub struct Runner { pub spec: RunnerSpec, pub t: f32, pub metres: f32, pub h: f32, vy: f32, pub obstacles: Vec<(f32, f32, f32)>, pub coins: Vec<(f32, f32)>, next: f32, pub score: u32, pub lives: u32, inv: f32, rng: u64, pub status: Status2D }
impl Runner {
    pub fn new(spec: RunnerSpec) -> Self { let mut rng = seed_of(spec.seed); let next = spec.gap[0] + rnd(&mut rng) * (spec.gap[1] - spec.gap[0]); Self { lives: spec.lives, spec, t: 0.0, metres: 0.0, h: 0.0, vy: 0.0, obstacles: vec![], coins: vec![], next, score: 0, inv: 0.0, rng, status: Status2D::Playing } }
    pub fn speed(&self) -> f32 { self.spec.speed * (1.0 + self.spec.speedup * self.t) }
    pub fn on_ground(&self) -> bool { self.h <= 0.5 && self.vy <= 0.0 }
    pub fn step(&mut self, i: &In2D) {
        if self.status != Status2D::Playing { return; }
        self.t += DT; let v = self.speed(); self.metres += v * DT / 100.0; self.inv = (self.inv - DT).max(0.0);
        if (i.jump || i.tap.is_some()) && self.on_ground() { self.vy = JUMP_V; }
        self.vy -= GRAV * DT; self.h += self.vy * DT; if self.h <= 0.0 { self.h = 0.0; self.vy = self.vy.max(0.0).min(0.0); }
        for o in &mut self.obstacles { o.0 -= v * DT; } for c in &mut self.coins { c.0 -= v * DT; }
        self.obstacles.retain(|o| o.0 + o.1 > -50.0); self.coins.retain(|c| c.0 > -50.0);
        self.next -= DT;
        if self.next <= 0.0 {
            let w = 36.0 + rnd(&mut self.rng) * 34.0; let h = 40.0 + rnd(&mut self.rng) * 50.0;
            self.obstacles.push((W + 40.0, w, h));
            if rnd(&mut self.rng) < self.spec.coin_chance { for k in 0..3 { self.coins.push((W + 40.0 - 170.0 - k as f32 * 46.0, GROUND - 60.0 - rnd(&mut self.rng) * 110.0)); } }
            self.next = (self.spec.gap[0] + rnd(&mut self.rng) * (self.spec.gap[1] - self.spec.gap[0])) * (self.spec.speed / v).sqrt();
        }
        let (px0, px1, py0, py1) = (PX + 6.0, PX + PW - 6.0, GROUND - self.h - PH + 6.0, GROUND - self.h);
        let mut hit = false;
        self.obstacles.retain(|o| { let hitting = self.inv <= 0.0 && o.0 < px1 && o.0 + o.1 > px0 && GROUND - o.2 < py1 && GROUND > py0; if hitting { hit = true; } !hitting });
        if hit { self.lives -= 1; self.inv = 1.2; if self.lives == 0 { self.status = Status2D::Lost; } }
        let before = self.coins.len(); self.coins.retain(|c| !(c.0 > PX - 10.0 && c.0 < PX + PW + 10.0 && c.1 > py0 - 16.0 && c.1 < py1 + 16.0)); self.score += (before - self.coins.len()) as u32 * 10;
        if self.spec.goal_metres > 0.0 && self.metres >= self.spec.goal_metres { self.status = Status2D::Won; }
    }
    pub fn bot(&self) -> In2D {
        let v = self.speed(); let jump = self.on_ground() && self.obstacles.iter().any(|o| { let d = o.0 - (PX + PW); d > -o.1 && d < v * 0.30 });
        In2D { jump, ..Default::default() }
    }
    pub fn draw(&self, c: &mut Canvas) {
        c.rect(0.0, 0.0, W.max(c.width()), H, [0.45, 0.72, 0.95, 1.0]); c.rect(0.0, GROUND, c.width(), H - GROUND, [0.3, 0.55, 0.25, 1.0]);
        for k in 0..12 { let x = ((k as f32 * 170.0) - (self.metres * 100.0 * 0.3) % 170.0).rem_euclid(c.width() + 170.0) - 80.0; c.rect(x, 120.0 + (k % 3) as f32 * 60.0, 120.0, 34.0, [1.0, 1.0, 1.0, 0.7]); }
        for o in &self.obstacles { c.rect(o.0, GROUND - o.2, o.1, o.2, [0.55, 0.3, 0.2, 1.0]); }
        for k in &self.coins { c.disc(k.0, k.1, 12.0, [1.0, 0.82, 0.15, 1.0]); }
        let blink = self.inv > 0.0 && (self.t * 14.0) as i32 % 2 == 0;
        if !blink { c.rect(PX, GROUND - self.h - PH, PW, PH, [0.2, 0.4, 0.9, 1.0]); c.rect(PX + 24.0, GROUND - self.h - PH + 12.0, 12.0, 12.0, [1.0; 4]); }
        c.text(24.0, 16.0, 30.0, &format!("{:.0} m   Score {}", self.metres, self.score), [1.0; 4], None, Align::Start);
        for l in 0..self.lives { c.rect(24.0 + l as f32 * 34.0, 62.0, 26.0, 26.0, [0.95, 0.25, 0.3, 1.0]); }
    }
}

// ---------------------------------------------------------------- match-3
#[derive(Clone, Debug)]
pub struct Match3 { pub spec: Match3Spec, pub grid: Vec<u8>, pub score: u32, pub moves: u32, pub sel: Option<(usize, usize)>, rng: u64, pub status: Status2D }
const CELL: f32 = 72.0;
impl Match3 {
    pub fn new(spec: Match3Spec) -> Self {
        let mut m = Self { grid: vec![0; spec.rows * spec.cols], score: 0, moves: spec.moves, sel: None, rng: seed_of(spec.seed), status: Status2D::Playing, spec };
        m.fresh(); m
    }
    fn fresh(&mut self) {
        loop {
            let (r, c, k) = (self.spec.rows, self.spec.cols, self.spec.kinds);
            for y in 0..r { for x in 0..c { loop {
                let v = (rnd(&mut self.rng) * k as f32) as u8 % k; self.grid[y * c + x] = v;
                let h = x >= 2 && self.grid[y * c + x - 1] == v && self.grid[y * c + x - 2] == v; let vt = y >= 2 && self.grid[(y - 1) * c + x] == v && self.grid[(y - 2) * c + x] == v;
                if !h && !vt { break; } } } }
            if self.best_move().is_some() { return; }
        }
    }
    fn at(&self, x: usize, y: usize) -> u8 { self.grid[y * self.spec.cols + x] }
    fn mask(&self) -> Vec<bool> {
        let (r, c) = (self.spec.rows, self.spec.cols); let mut m = vec![false; r * c];
        for y in 0..r { for x in 0..c { let v = self.at(x, y);
            if x + 2 < c && self.at(x + 1, y) == v && self.at(x + 2, y) == v { for d in 0..3 { m[y * c + x + d] = true; } }
            if y + 2 < r && self.at(x, y + 1) == v && self.at(x, y + 2) == v { for d in 0..3 { m[(y + d) * c + x] = true; } } } }
        m
    }
    fn resolve(&mut self) -> u32 {
        let (r, c) = (self.spec.rows, self.spec.cols); let (mut total, mut level) = (0u32, 1u32);
        loop {
            let m = self.mask(); let n = m.iter().filter(|b| **b).count() as u32; if n == 0 { return total; }
            total += n * 10 * level; level += 1;
            for x in 0..c { let kept: Vec<u8> = (0..r).rev().filter(|&y| !m[y * c + x]).map(|y| self.at(x, y)).collect();
                for (i, y) in (0..r).rev().enumerate() { self.grid[y * c + x] = if i < kept.len() { kept[i] } else { (rnd(&mut self.rng) * self.spec.kinds as f32) as u8 % self.spec.kinds }; } }
        }
    }
    /// Swap + resolve with no game bookkeeping: returns the score gained, or None (board untouched) if it makes no match.
    fn raw_swap(&mut self, a: (usize, usize), b: (usize, usize)) -> Option<u32> {
        if a.0.abs_diff(b.0) + a.1.abs_diff(b.1) != 1 || a.0 >= self.spec.cols || b.0 >= self.spec.cols || a.1 >= self.spec.rows || b.1 >= self.spec.rows { return None; }
        let c = self.spec.cols; self.grid.swap(a.1 * c + a.0, b.1 * c + b.0);
        if self.mask().iter().all(|m| !m) { self.grid.swap(a.1 * c + a.0, b.1 * c + b.0); return None; }
        Some(self.resolve())
    }
    pub fn try_swap(&mut self, a: (usize, usize), b: (usize, usize)) -> bool {
        if self.status != Status2D::Playing { return false; }
        let Some(gain) = self.raw_swap(a, b) else { return false };
        self.moves -= 1; self.score += gain;
        if self.best_move().is_none() { self.fresh(); }
        if self.score >= self.spec.target { self.status = Status2D::Won } else if self.moves == 0 { self.status = Status2D::Lost }
        true
    }
    /// The legal swap that scores most right now (cascades included).
    pub fn best_move(&self) -> Option<((usize, usize), (usize, usize))> {
        let mut best: Option<(u32, ((usize, usize), (usize, usize)))> = None;
        for y in 0..self.spec.rows { for x in 0..self.spec.cols { for (dx, dy) in [(1, 0), (0, 1)] {
            let mut t = self.clone();
            if let Some(g) = t.raw_swap((x, y), (x + dx, y + dy)) { if best.is_none_or(|(bg, _)| g > bg) { best = Some((g, ((x, y), (x + dx, y + dy)))); } }
        } } }
        best.map(|b| b.1)
    }
    pub fn origin(&self, w: f32) -> Vec2 { Vec2::new((w - self.spec.cols as f32 * CELL) / 2.0, 150.0) }
    pub fn cell_at(&self, p: Vec2, w: f32) -> Option<(usize, usize)> {
        let o = self.origin(w); let (fx, fy) = ((p.x - o.x) / CELL, (p.y - o.y) / CELL);
        (fx >= 0.0 && fy >= 0.0 && (fx as usize) < self.spec.cols && (fy as usize) < self.spec.rows).then(|| (fx as usize, fy as usize))
    }
    pub fn step(&mut self, i: &In2D) {
        if let Some(p) = i.tap { if let Some(cell) = self.cell_at(p, W) { match self.sel.take() { None => self.sel = Some(cell), Some(s) if s == cell => {}, Some(s) => { if !self.try_swap(s, cell) { self.sel = Some(cell); } } } } }
    }
    pub fn bot(&self) -> Option<((usize, usize), (usize, usize))> { self.best_move() }
    pub fn draw(&self, c: &mut Canvas) {
        const PAL: [Color; 8] = [[0.9, 0.25, 0.3, 1.0], [0.25, 0.6, 0.95, 1.0], [0.3, 0.85, 0.45, 1.0], [0.98, 0.8, 0.2, 1.0], [0.7, 0.4, 0.9, 1.0], [0.98, 0.55, 0.2, 1.0], [0.3, 0.85, 0.85, 1.0], [0.9, 0.9, 0.9, 1.0]];
        c.rect(0.0, 0.0, c.width(), H, [0.07, 0.08, 0.16, 1.0]); let o = self.origin(c.width());
        for y in 0..self.spec.rows { for x in 0..self.spec.cols { let k = self.at(x, y) as usize; let (px, py) = (o.x + x as f32 * CELL, o.y + y as f32 * CELL);
            c.rect(px + 3.0, py + 3.0, CELL - 6.0, CELL - 6.0, [0.12, 0.14, 0.26, 1.0]); c.disc(px + CELL / 2.0, py + CELL / 2.0, CELL / 2.0 - 10.0, PAL[k % 8]);
            c.disc(px + CELL / 2.0 - 8.0, py + CELL / 2.0 - 9.0, 6.0, [1.0, 1.0, 1.0, 0.35]); } }
        if let Some((x, y)) = self.sel { c.frame(crate::ui_kit::Rect { x: o.x + x as f32 * CELL, y: o.y + y as f32 * CELL, w: CELL, h: CELL }, 4.0, [1.0; 4]); }
        c.text(24.0, 20.0, 34.0, &format!("Score {} / {}", self.score, self.spec.target), [1.0, 0.9, 0.5, 1.0], None, Align::Start);
        c.text(24.0, 66.0, 28.0, &format!("Moves {}", self.moves), [0.8, 0.9, 1.0, 1.0], None, Align::Start);
    }
}

// ---------------------------------------------------------------- quiz
#[derive(Clone, Debug)]
pub struct Quiz { pub spec: QuizSpec, pub index: usize, pub time_left: f32, pub correct: u32, pub streak: u32, pub score: u32, pub shown: Option<(usize, bool)>, show_t: f32, pub status: Status2D }
pub fn quiz_rects(n: usize, w: f32) -> Vec<crate::ui_kit::Rect> { (0..n).map(|i| crate::ui_kit::Rect { x: (w - 900.0) / 2.0, y: 300.0 + i as f32 * 90.0, w: 900.0, h: 74.0 }).collect() }
impl Quiz {
    pub fn new(spec: QuizSpec) -> Self { let t = spec.seconds_per_question; Self { spec, index: 0, time_left: t, correct: 0, streak: 0, score: 0, shown: None, show_t: 0.0, status: Status2D::Playing } }
    pub fn current(&self) -> Option<&Question> { self.spec.questions.get(self.index) }
    fn answer(&mut self, choice: Option<usize>) {
        let Some(q) = self.current() else { return }; let ok = choice == Some(q.answer); let ans = q.answer;
        if ok { self.correct += 1; self.streak += 1; self.score += 100 + (self.time_left * 5.0) as u32 + 25 * (self.streak - 1).min(4); } else { self.streak = 0; }
        self.shown = Some((choice.unwrap_or(ans), ok)); self.show_t = 0.8;
    }
    pub fn step(&mut self, i: &In2D) {
        if self.status != Status2D::Playing { return; }
        if self.shown.is_some() {
            self.show_t -= DT;
            if self.show_t <= 0.0 { self.shown = None; self.index += 1; self.time_left = self.spec.seconds_per_question;
                if self.index >= self.spec.questions.len() { self.status = if self.correct as f32 / self.spec.questions.len() as f32 >= self.spec.pass_fraction { Status2D::Won } else { Status2D::Lost }; } }
            return;
        }
        self.time_left -= DT; if self.time_left <= 0.0 { self.answer(None); return; }
        let n = self.current().map_or(0, |q| q.choices.len());
        let tapped = i.tap.and_then(|p| quiz_rects(n, W).iter().position(|r| r.contains(p)));
        if let Some(c) = i.choice.or(tapped) { if c < n { self.answer(Some(c)); } }
    }
    pub fn bot(&self) -> In2D { In2D { choice: self.current().filter(|_| self.shown.is_none()).map(|q| q.answer), ..Default::default() } }
    pub fn draw(&self, c: &mut Canvas) {
        c.rect(0.0, 0.0, c.width(), H, [0.08, 0.1, 0.2, 1.0]);
        c.text(24.0, 18.0, 28.0, &format!("Question {}/{}   Score {}", (self.index + 1).min(self.spec.questions.len()), self.spec.questions.len(), self.score), [1.0, 0.9, 0.5, 1.0], None, Align::Start);
        c.rect(24.0, 62.0, c.width() - 48.0, 12.0, [0.0, 0.0, 0.0, 0.6]); c.rect(24.0, 62.0, (c.width() - 48.0) * (self.time_left / self.spec.seconds_per_question).clamp(0.0, 1.0), 12.0, if self.time_left < 5.0 { [0.95, 0.3, 0.25, 1.0] } else { [0.3, 0.8, 0.5, 1.0] });
        let Some(q) = self.current() else { return };
        c.text((c.width() - 900.0) / 2.0, 120.0, 38.0, &q.q, [1.0; 4], Some(900.0), Align::Start);
        for (i, (r, ch)) in quiz_rects(q.choices.len(), c.width()).iter().zip(&q.choices).enumerate() {
            let col = match self.shown { Some((sel, ok)) if sel == i => if ok { [0.2, 0.6, 0.3, 1.0] } else { [0.7, 0.2, 0.2, 1.0] }, Some(_) if i == q.answer => [0.2, 0.6, 0.3, 1.0], _ => [0.16, 0.22, 0.4, 1.0] };
            c.rect(r.x, r.y, r.w, r.h, col); c.text(r.x + 24.0, r.y + 16.0, 30.0, &format!("{}  {}", ["A", "B", "C", "D"][i], ch), [1.0; 4], Some(r.w - 48.0), Align::Start);
        }
    }
}

// ---------------------------------------------------------------- common
#[derive(Clone, Debug)]
pub enum Game2D { Runner(Runner), Match3(Match3), Quiz(Quiz) }
impl Game2D {
    pub fn status(&self) -> Status2D { match self { Game2D::Runner(g) => g.status, Game2D::Match3(g) => g.status, Game2D::Quiz(g) => g.status } }
    pub fn score(&self) -> u32 { match self { Game2D::Runner(g) => g.score + g.metres as u32, Game2D::Match3(g) => g.score, Game2D::Quiz(g) => g.score } }
    pub fn step(&mut self, i: &In2D) { match self { Game2D::Runner(g) => g.step(i), Game2D::Match3(g) => g.step(i), Game2D::Quiz(g) => g.step(i) } }
    pub fn draw(&self, c: &mut Canvas) {
        match self { Game2D::Runner(g) => g.draw(c), Game2D::Match3(g) => g.draw(c), Game2D::Quiz(g) => g.draw(c) }
        let (msg, col) = match self.status() { Status2D::Won => ("You win!", [1.0, 0.85, 0.2, 1.0]), Status2D::Lost => ("Game over", [1.0, 0.4, 0.35, 1.0]), Status2D::Playing => return };
        let w = c.width(); c.rect(0.0, 250.0, w, 150.0, [0.0, 0.0, 0.0, 0.7]); c.text(0.0, 276.0, 72.0, msg, col, Some(w), Align::Center); c.text(0.0, 360.0, 26.0, "Press R or tap to play again", [1.0; 4], Some(w), Align::Center);
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Report2D { pub outcome: &'static str, pub seconds: f32, pub score: u32 }
/// Bot plays to the end (or the time limit). Deterministic.
pub fn playtest(p: &Project2D, max_seconds: f32) -> Report2D {
    let mut g = p.start(); let mut t = 0.0; let mut cool = 0;
    while t < max_seconds && g.status() == Status2D::Playing {
        let inp = match &mut g {
            Game2D::Runner(r) => r.bot(), Game2D::Quiz(q) => q.bot(),
            Game2D::Match3(m) => { cool += 1; if cool % 20 == 0 { if let Some((a, b)) = m.bot() { m.try_swap(a, b); } } In2D::default() }
        };
        g.step(&inp); t += DT;
    }
    Report2D { outcome: match g.status() { Status2D::Won => "won", Status2D::Lost => "lost", Status2D::Playing => "timeout" }, seconds: t, score: g.score() }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RUN: &str = r#"{"sailor2d":1,"name":"Run","kind":"runner","runner":{"goal_metres":120,"lives":3,"seed":4}}"#;
    const M3: &str = r#"{"sailor2d":1,"name":"Gems","kind":"match3","match3":{"rows":8,"cols":8,"kinds":5,"moves":25,"target":1500,"seed":9}}"#;
    const QZ: &str = r#"{"sailor2d":1,"name":"Quiz","kind":"quiz","quiz":{"seconds_per_question":10,"pass_fraction":0.6,"questions":[
      {"q":"2 + 2 = ?","choices":["3","4","5"],"answer":1},{"q":"מה בירת ישראל?","choices":["חיפה","ירושלים","אילת"],"answer":1},{"q":"Largest planet?","choices":["Mars","Jupiter","Venus","Earth"],"answer":1}]}}"#;
    fn p(s: &str) -> Project2D { Project2D::from_json(s).unwrap().0 }
    #[test] fn the_bot_wins_all_three_genres() { for (n, s) in [("run", RUN), ("m3", M3), ("quiz", QZ)] { let r = playtest(&p(s), 300.0); assert_eq!(r.outcome, "won", "{n}: {r:?}"); } }
    #[test] fn playtests_are_deterministic() { for s in [RUN, M3, QZ] { assert_eq!(serde_json::to_string(&playtest(&p(s), 300.0)).unwrap(), serde_json::to_string(&playtest(&p(s), 300.0)).unwrap()); } }
    #[test] fn an_idle_runner_loses_and_endless_mode_never_wins() {
        let mut g = p(RUN).start(); for _ in 0..3000 { g.step(&In2D::default()); } assert_eq!(g.status(), Status2D::Lost);
        let mut e = Project2D::from_json(r#"{"sailor2d":1,"name":"E","kind":"runner","runner":{"goal_metres":0}}"#).unwrap().0.start();
        for _ in 0..600 { let i = match &e { Game2D::Runner(r) => r.bot(), _ => unreachable!() }; e.step(&i); } assert_eq!(e.status(), Status2D::Playing);
    }
    #[test] fn match3_swaps_clear_cascade_and_never_leave_a_matched_board() {
        let mut m = Match3::new(serde_json::from_str(r#"{"target":999999,"moves":200,"seed":3}"#).unwrap());
        assert!(m.mask().iter().all(|b| !b), "fresh board has no pending matches"); assert!(m.best_move().is_some());
        let before = m.grid.clone(); let (a, b) = m.best_move().unwrap(); assert!(m.try_swap(a, b) && m.score >= 30 && m.moves == 199 && m.grid != before);
        assert!(m.mask().iter().all(|b| !b), "cascades fully resolved");
        // an illegal swap costs nothing and changes nothing
        let g = m.grid.clone(); let mv = m.moves; let mut bad = None; for y in 0..8 { for x in 0..7 { let c = m.clone(); let mut t = c; if !t.try_swap((x, y), (x + 1, y)) { bad = Some((x, y)); } } if bad.is_some() { break; } }
        let (x, y) = bad.unwrap(); assert!(!m.try_swap((x, y), (x + 1, y)) && m.grid == g && m.moves == mv); assert!(!m.try_swap((0, 0), (2, 2)), "non-adjacent swap refused");
    }
    #[test] fn match3_tapping_two_neighbours_swaps_them_and_running_out_of_moves_loses() {
        let mut m = Match3::new(serde_json::from_str(r#"{"target":999999,"moves":2,"seed":5}"#).unwrap()); let o = m.origin(W);
        let tap = |c: (usize, usize)| In2D { tap: Some(Vec2::new(o.x + c.0 as f32 * CELL + 30.0, o.y + c.1 as f32 * CELL + 30.0)), ..Default::default() };
        for _ in 0..2 { let (a, b) = m.best_move().unwrap(); m.step(&tap(a)); assert_eq!(m.sel, Some(a)); m.step(&tap(b)); }
        assert_eq!(m.moves, 0); assert_eq!(m.status, Status2D::Lost);
    }
    #[test] fn quiz_scores_streaks_times_out_and_passes_or_fails() {
        let mut q = Quiz::new(match p(QZ).quiz { Some(q) => q, None => unreachable!() });
        q.step(&In2D { choice: Some(1), ..Default::default() }); assert_eq!(q.correct, 1); assert!(q.score >= 100); assert!(q.shown.is_some());
        for _ in 0..60 { q.step(&In2D::default()); } assert_eq!(q.index, 1, "moved on after the feedback pause");
        for _ in 0..(11 * 60) { q.step(&In2D::default()); } assert!(q.index >= 2 && q.streak == 0, "timeout counts wrong and breaks the streak");
        let mut all_wrong = Quiz::new(match p(QZ).quiz { Some(q) => q, None => unreachable!() });
        for _ in 0..3 { all_wrong.step(&In2D { choice: Some(0), ..Default::default() }); for _ in 0..60 { all_wrong.step(&In2D::default()); } } assert_eq!(all_wrong.status, Status2D::Lost);
    }
    #[test] fn validation_explains_every_mistake() {
        let e = |s: &str| Project2D::from_json(s).unwrap_err().iter().map(|i| format!("{}: {}", i.path, i.message)).collect::<Vec<_>>().join("\n");
        assert!(e(r#"{"sailor2d":1,"name":"x","kind":"match3"}"#).contains("add a `match3` section"));
        assert!(e(r#"{"sailor2d":1,"name":"x","kind":"pong"}"#).contains("unknown kind 'pong'"));
        assert!(e(r#"{"sailor2d":1,"name":"x","kind":"match3","match3":{"target":0,"kinds":2,"rows":3}}"#).contains("target score"));
        assert!(e(r#"{"sailor2d":1,"name":"x","kind":"quiz","quiz":{"questions":[{"q":"a","choices":["x","y"],"answer":5}]}}"#).contains("0-based index"));
        assert!(e(r#"{"sailor2d":1,"name":"x","kind":"runner","runner":{"speeed":5}}"#).contains("unknown field `speeed`"));
    }
    #[test] fn every_genre_draws_including_hebrew_text() {
        for s in [RUN, M3, QZ] { let g = p(s).start(); let mut c = Canvas::new(1280, 720); g.draw(&mut c); assert!(c.v.len() > 500, "{}", c.v.len()); }
        let mut g = p(QZ).start(); if let Game2D::Quiz(q) = &mut g { q.index = 1; } let mut c = Canvas::new(1280, 720); g.draw(&mut c); assert!(c.v.len() > 4000, "Hebrew question draws real glyphs: {}", c.v.len());
    }
}
