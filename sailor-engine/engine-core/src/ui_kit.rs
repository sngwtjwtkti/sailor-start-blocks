//! Retained UI: row/column layout with fixed and flex sizes, gamepad/d-pad focus navigation, hit testing, localization.
use glam::Vec2;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
impl Rect {
    pub fn center(&self) -> Vec2 { Vec2::new(self.x + self.w / 2.0, self.y + self.h / 2.0) }
    pub fn contains(&self, p: Vec2) -> bool { p.x >= self.x && p.x <= self.x + self.w && p.y >= self.y && p.y <= self.y + self.h }
}
#[derive(Clone, Copy, Debug, PartialEq)] pub enum Size { Fixed(f32), Flex(f32) }
#[derive(Clone, Copy, Debug, PartialEq)] pub enum Axis { Row, Col }

#[derive(Clone, Debug)]
pub struct Ui { pub id: String, pub axis: Axis, pub size: Size, pub pad: f32, pub gap: f32, pub focusable: bool, pub text: Option<String>, pub children: Vec<Ui> }
impl Ui {
    fn mk(id: &str, axis: Axis) -> Self { Self { id: id.into(), axis, size: Size::Flex(1.0), pad: 0.0, gap: 0.0, focusable: false, text: None, children: vec![] } }
    pub fn row(id: &str) -> Self { Self::mk(id, Axis::Row) }
    pub fn col(id: &str) -> Self { Self::mk(id, Axis::Col) }
    pub fn leaf(id: &str) -> Self { Self::mk(id, Axis::Row) }
    pub fn size(mut self, s: Size) -> Self { self.size = s; self }
    pub fn pad(mut self, p: f32) -> Self { self.pad = p; self }
    pub fn gap(mut self, g: f32) -> Self { self.gap = g; self }
    pub fn focus(mut self) -> Self { self.focusable = true; self }
    pub fn text(mut self, key: &str) -> Self { self.text = Some(key.into()); self }
    pub fn child(mut self, c: Ui) -> Self { self.children.push(c); self }
    pub fn focusables(&self) -> Vec<String> {
        let mut v = vec![]; if self.focusable { v.push(self.id.clone()); } for c in &self.children { v.extend(c.focusables()); } v
    }
}

pub fn layout(root: &Ui, area: Rect) -> BTreeMap<String, Rect> { let mut m = BTreeMap::new(); place(root, area, &mut m); m }
fn place(n: &Ui, r: Rect, out: &mut BTreeMap<String, Rect>) {
    out.insert(n.id.clone(), r);
    if n.children.is_empty() { return; }
    let inner = Rect { x: r.x + n.pad, y: r.y + n.pad, w: (r.w - 2.0 * n.pad).max(0.0), h: (r.h - 2.0 * n.pad).max(0.0) };
    let main = if n.axis == Axis::Row { inner.w } else { inner.h };
    let gaps = n.gap * (n.children.len() - 1) as f32;
    let fixed: f32 = n.children.iter().map(|c| if let Size::Fixed(f) = c.size { f } else { 0.0 }).sum();
    let flex: f32 = n.children.iter().map(|c| if let Size::Flex(w) = c.size { w.max(0.0) } else { 0.0 }).sum();
    let free = (main - fixed - gaps).max(0.0);
    let mut cursor = 0.0;
    for c in &n.children {
        let len = match c.size { Size::Fixed(f) => f, Size::Flex(w) => if flex > 0.0 { free * w.max(0.0) / flex } else { 0.0 } };
        let cr = if n.axis == Axis::Row { Rect { x: inner.x + cursor, y: inner.y, w: len, h: inner.h } } else { Rect { x: inner.x, y: inner.y + cursor, w: inner.w, h: len } };
        place(c, cr, out); cursor += len + n.gap;
    }
}

/// Move focus in a direction (screen coordinates, y down). Prefers targets straight ahead.
pub fn navigate(rects: &BTreeMap<String, Rect>, focusables: &[String], from: &str, dir: Vec2) -> Option<String> {
    let c0 = rects.get(from)?.center();
    focusables.iter().filter(|id| id.as_str() != from).filter_map(|id| {
        let d = rects.get(id)?.center() - c0; let along = d.dot(dir);
        if along <= 0.0 { return None; }
        Some((along + 2.0 * (d - dir * along).length(), id.clone()))
    }).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map(|x| x.1)
}
/// Topmost (last in tree order) focusable under the point.
pub fn hit(rects: &BTreeMap<String, Rect>, focusables: &[String], p: Vec2) -> Option<String> {
    focusables.iter().rev().find(|id| rects.get(*id).is_some_and(|r| r.contains(p))).cloned()
}

#[derive(Clone, Debug, Default)]
pub struct Strings { tables: BTreeMap<String, BTreeMap<String, String>>, pub locale: String }
impl Strings {
    pub fn new(locale: &str) -> Self { Self { tables: BTreeMap::new(), locale: locale.into() } }
    pub fn add(&mut self, locale: &str, key: &str, val: &str) { self.tables.entry(locale.into()).or_default().insert(key.into(), val.into()); }
    /// Current locale, then English, then the key itself so missing text is visible, never blank.
    pub fn get(&self, key: &str) -> String {
        [self.locale.as_str(), "en"].iter().find_map(|l| self.tables.get(*l).and_then(|t| t.get(key))).cloned().unwrap_or_else(|| key.to_string())
    }
    pub fn fmt(&self, key: &str, args: &[&str]) -> String {
        args.iter().enumerate().fold(self.get(key), |s, (i, a)| s.replace(&format!("{{{i}}}"), a))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn menu() -> Ui {
        Ui::col("root").pad(10.0).gap(10.0)
            .child(Ui::leaf("title").size(Size::Fixed(60.0)))
            .child(Ui::row("buttons").gap(10.0).child(Ui::leaf("play").focus()).child(Ui::leaf("options").focus()).child(Ui::leaf("quit").focus().size(Size::Flex(2.0))))
    }
    #[test]
    fn flex_and_fixed_sizes_fill_the_space_exactly() {
        let m = layout(&menu(), Rect { x: 0.0, y: 0.0, w: 420.0, h: 300.0 });
        assert_eq!(m["title"], Rect { x: 10.0, y: 10.0, w: 400.0, h: 60.0 });
        let (p, o, q) = (m["play"], m["options"], m["quit"]);
        assert!((p.w - 95.0).abs() < 1e-3 && (o.w - 95.0).abs() < 1e-3 && (q.w - 190.0).abs() < 1e-3, "{p:?} {o:?} {q:?}");
        assert!((q.x + q.w - 410.0).abs() < 1e-3 && (p.y - 80.0).abs() < 1e-3 && (p.h - 210.0).abs() < 1e-3);
    }
    #[test]
    fn dpad_focus_moves_to_the_neighbour_in_that_direction() {
        let ui = menu(); let m = layout(&ui, Rect { x: 0.0, y: 0.0, w: 420.0, h: 300.0 }); let f = ui.focusables();
        assert_eq!(navigate(&m, &f, "play", Vec2::X).as_deref(), Some("options"));
        assert_eq!(navigate(&m, &f, "options", Vec2::NEG_X).as_deref(), Some("play"));
        assert_eq!(navigate(&m, &f, "quit", Vec2::X), None); assert_eq!(navigate(&m, &f, "play", Vec2::NEG_Y), None);
    }
    #[test]
    fn touch_hits_the_right_control() {
        let ui = menu(); let m = layout(&ui, Rect { x: 0.0, y: 0.0, w: 420.0, h: 300.0 }); let f = ui.focusables();
        assert_eq!(hit(&m, &f, Vec2::new(300.0, 150.0)).as_deref(), Some("quit")); assert_eq!(hit(&m, &f, Vec2::new(200.0, 30.0)), None);
    }
    #[test]
    fn localization_falls_back_to_english_then_the_key() {
        let mut s = Strings::new("he"); s.add("en", "play", "Play"); s.add("he", "play", "שחק"); s.add("en", "coins", "Coins: {0}/{1}");
        assert_eq!(s.get("play"), "שחק"); assert_eq!(s.fmt("coins", &["3", "10"]), "Coins: 3/10"); assert_eq!(s.get("missing.key"), "missing.key");
    }
}
