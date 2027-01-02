//! In-game monetization for data-driven games: a shop (real-money purchases), rewarded ads and interstitial ads.
//!
//! The engine never talks to a payment or ad network. It raises `HostMsg`s ("buy this", "show a rewarded ad") and the host
//! answers with `HostEvent`s ("purchased", "ad finished"). On the web the host is the page (SailorShop + the ads runtime);
//! in tests and bot playtests it is `SimHost`. Prices come only from the saved catalog (`catalog`), so a game can never charge
//! more than its creator saved, and a grant is applied only when the host reports a verified purchase.
use crate::game::{Action, Issue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const SHOP_MIN_USD: f64 = 0.5;
pub const SHOP_MAX_USD: f64 = 99.99;
pub const SHOP_MAX_ITEMS: usize = 30;
pub const MAX_REWARDED: usize = 8;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Monetization {
    /// Things players can buy with real money. Each runs its `grants` actions when the purchase is confirmed.
    #[serde(default)] pub shop: Vec<ShopItem>,
    /// Optional "watch an ad to get something" offers, shown in the shop screen and usable from rules (`show_rewarded`).
    #[serde(default)] pub rewarded: Vec<RewardedAd>,
    /// Full-screen ad between rounds. Absent = never.
    #[serde(default)] pub interstitial: Option<Interstitial>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShopItem {
    pub id: String, pub name: String,
    #[serde(default)] pub description: String,
    pub price_usd: f64,
    /// "once" (a permanent unlock, bought one time) or "repeat" (can be bought again, e.g. coins).
    #[serde(default)] pub kind: ItemKind,
    /// Material icon name from the icon pack.
    #[serde(default = "d_icon")] pub icon: String,
    /// Actions run when the purchase is confirmed.
    pub grants: Vec<Action>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind { #[default] Once, Repeat }
fn d_icon() -> String { "shopping_cart".into() }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RewardedAd {
    pub id: String, pub label: String,
    /// Actions run when the player has watched the whole ad.
    pub reward: Vec<Action>,
    /// Seconds before the same ad can be offered again.
    #[serde(default = "d_cooldown")] pub cooldown: f32,
    /// At most this many times per run (0 = unlimited).
    #[serde(default)] pub max_per_run: u32,
}
fn d_cooldown() -> f32 { 60.0 }

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Interstitial {
    /// When it may show: any of "win", "lose".
    pub on: Vec<String>,
    /// Never closer together than this many seconds.
    #[serde(default = "d_gap")] pub min_gap: f32,
}
fn d_gap() -> f32 { 90.0 }

/// What the engine asks the host to do.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum HostMsg { Buy { item: String }, Ad { kind: String, id: String } }

/// What the host reports back.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum HostEvent {
    Purchased { item: String }, PurchaseFailed { item: String }, AdDone { id: String, ok: bool },
    /// A purchase the player already made (in an earlier visit or round) that the host has verified: a one-time item is unlocked again, a repeat item is delivered `times` times.
    Restore { item: String, #[serde(default = "d_times")] times: u32 },
}
fn d_times() -> u32 { 1 }

/// One line in the shop screen.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ShopRow { pub title: String, pub detail: String, pub price: String, pub icon: String, pub owned: bool, pub ad: bool, pub waiting: bool, pub disabled: bool }
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ShopView { pub title: String, pub rows: Vec<ShopRow>, pub selected: usize, pub note: String }

pub fn price_text(usd: f64) -> String { format!("${usd:.2}") }

/// The saved-catalog shape the web shop API stores (`shop/<game>.json`): ids, names and prices only.
pub fn catalog(m: &Monetization) -> serde_json::Value {
    serde_json::json!({ "items": m.shop.iter().map(|i| serde_json::json!({
        "id": i.id, "name": i.name, "priceUsd": (i.price_usd * 100.0).round() / 100.0, "kind": match i.kind { ItemKind::Once => "once", ItemKind::Repeat => "repeat" } })).collect::<Vec<_>>() })
}

fn id_ok(s: &str) -> bool { let b = s.as_bytes(); !b.is_empty() && b.len() <= 40 && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit()) && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-') }

/// Structure checks. Action contents (vars, templates...) are checked by the caller with the game's own checker.
pub fn validate(m: &Monetization) -> Vec<Issue> {
    let mut v = vec![];
    if m.shop.len() > SHOP_MAX_ITEMS { v.push(Issue::err("monetization.shop", format!("a shop can have up to {SHOP_MAX_ITEMS} items"))); }
    let mut seen = BTreeSet::new();
    for (i, it) in m.shop.iter().enumerate() {
        let p = format!("monetization.shop[{i}]");
        if !id_ok(&it.id) { v.push(Issue::err(format!("{p}.id"), "id must be lowercase letters, digits, - or _ (up to 40)")); }
        if !seen.insert(it.id.as_str()) { v.push(Issue::err(format!("{p}.id"), format!("two items are called '{}'", it.id))); }
        if it.name.trim().is_empty() || it.name.chars().count() > 60 { v.push(Issue::err(format!("{p}.name"), "name must be 1 to 60 characters")); }
        if it.description.chars().count() > 120 { v.push(Issue::err(format!("{p}.description"), "up to 120 characters")); }
        if !(SHOP_MIN_USD..=SHOP_MAX_USD).contains(&it.price_usd) || !it.price_usd.is_finite() { v.push(Issue::err(format!("{p}.price_usd"), format!("price must be between ${SHOP_MIN_USD:.2} and ${SHOP_MAX_USD}"))); }
        if crate::uipack::icon_char(&it.icon).is_none() { v.push(Issue::err(format!("{p}.icon"), format!("unknown icon '{}'", it.icon))); }
        if it.grants.is_empty() { v.push(Issue::err(format!("{p}.grants"), "an item that gives nothing can't be sold; add at least one grant")); }
    }
    if m.rewarded.len() > MAX_REWARDED { v.push(Issue::err("monetization.rewarded", format!("up to {MAX_REWARDED} rewarded ads"))); }
    for (i, r) in m.rewarded.iter().enumerate() {
        let p = format!("monetization.rewarded[{i}]");
        if !id_ok(&r.id) { v.push(Issue::err(format!("{p}.id"), "id must be lowercase letters, digits, - or _ (up to 40)")); }
        if !seen.insert(r.id.as_str()) { v.push(Issue::err(format!("{p}.id"), format!("'{}' is used twice", r.id))); }
        if r.label.trim().is_empty() || r.label.chars().count() > 60 { v.push(Issue::err(format!("{p}.label"), "label must be 1 to 60 characters")); }
        if !(r.cooldown.is_finite() && (5.0..=3600.0).contains(&r.cooldown)) { v.push(Issue::err(format!("{p}.cooldown"), "cooldown must be 5 to 3600 seconds")); }
        if r.reward.is_empty() { v.push(Issue::err(format!("{p}.reward"), "a rewarded ad needs a reward")); }
    }
    if let Some(x) = &m.interstitial {
        if x.on.is_empty() || x.on.iter().any(|o| o != "win" && o != "lose") { v.push(Issue::err("monetization.interstitial.on", "use \"win\" and/or \"lose\"")); }
        if !(x.min_gap.is_finite() && (30.0..=3600.0).contains(&x.min_gap)) { v.push(Issue::err("monetization.interstitial.min_gap", "min_gap must be 30 to 3600 seconds, so players are never flooded with ads")); }
    }
    if m.shop.is_empty() && m.rewarded.is_empty() && m.interstitial.is_none() { v.push(Issue::warn("monetization", "monetization is set but nothing is for sale and no ads are configured")); }
    v
}

/// Answers host messages on the spot, for headless tests and bot playtests. `approve` = the player says yes to everything.
pub struct SimHost { pub approve: bool, pub log: Vec<HostMsg> }
impl SimHost {
    pub fn new(approve: bool) -> Self { Self { approve, log: vec![] } }
    pub fn answer(&mut self, msgs: Vec<HostMsg>) -> Vec<HostEvent> {
        let mut out = vec![];
        for m in msgs { self.log.push(m.clone());
            match m {
                HostMsg::Buy { item } => out.push(if self.approve { HostEvent::Purchased { item } } else { HostEvent::PurchaseFailed { item } }),
                HostMsg::Ad { kind, id } => if kind == "rewarded" { out.push(HostEvent::AdDone { id, ok: self.approve }); },
            } }
        out
    }
}

/// Draws the shop screen over the game, in the game's UI look. Design space is 1280x720.
pub fn draw_shop(c: &mut crate::widgets::Canvas, look: &crate::uipack::Look, v: &ShopView) {
    use crate::text::Align; use crate::uipack::ButtonState;
    c.rect(0.0, 0.0, c.width(), 720.0, [0.0, 0.0, 0.0, 0.62]);
    let w = 640.0; let x = (c.width() - w) / 2.0; let rows = v.rows.len().max(1) as f32;
    let row_h = 78.0; let h = (96.0 + rows * row_h + 56.0).min(680.0); let y = (720.0 - h) / 2.0;
    look.panel(c, x, y, w, h);
    c.font_id = look.font;
    c.icon(x + 24.0, y + 20.0, 40.0, "shopping_cart", look.accent);
    c.text(x + 76.0, y + 22.0, 34.0, &v.title, look.text, Some(w - 100.0), Align::Start);
    for (i, r) in v.rows.iter().enumerate() {
        let ry = y + 84.0 + i as f32 * row_h; if ry + row_h > y + h - 40.0 { break; }
        let st = if r.disabled { ButtonState::Disabled } else if i == v.selected { ButtonState::Focus } else { ButtonState::Normal };
        look.button(c, x + 20.0, ry, w - 40.0, row_h - 10.0, "", None, st);
        c.icon(x + 36.0, ry + 12.0, 44.0, &r.icon, look.text);
        c.font_id = look.font;
        c.text(x + 92.0, ry + 8.0, 24.0, &r.title, look.text, Some(w - 300.0), Align::Start);
        if !r.detail.is_empty() { c.text(x + 92.0, ry + 38.0, 16.0, &r.detail, look.dim, Some(w - 300.0), Align::Start); }
        let tag = if r.waiting { "...".to_string() } else if r.owned { "OWNED".to_string() } else { r.price.clone() };
        c.text(x + w - 220.0, ry + 18.0, 26.0, &tag, if r.ad { look.good } else { look.accent }, Some(180.0), Align::End);
    }
    if v.rows.is_empty() { c.text(x + 30.0, y + 100.0, 22.0, "Nothing for sale yet", look.dim, Some(w - 60.0), Align::Start); }
    c.text(x + 24.0, y + h - 40.0, 16.0, if v.note.is_empty() { "UP/DOWN to choose   ENTER to buy   TAB to close" } else { &v.note }, look.dim, Some(w - 48.0), Align::Start);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn m(j: serde_json::Value) -> Monetization { serde_json::from_value(j).unwrap() }
    #[test] fn a_good_config_has_no_errors() {
        let c = m(json!({ "shop": [{ "id": "coins", "name": "Coin pack", "price_usd": 0.99, "kind": "repeat", "grants": [{ "act": "add", "var": "score", "value": 100 }] }],
            "rewarded": [{ "id": "heal", "label": "Free repair", "reward": [{ "act": "heal_player", "amount": 50 }] }], "interstitial": { "on": ["lose"] } }));
        assert!(validate(&c).iter().all(|i| i.severity != "error"), "{:?}", validate(&c));
    }
    #[test] fn bad_prices_ids_and_empty_grants_are_rejected() {
        let c = m(json!({ "shop": [{ "id": "Bad Id", "name": "x", "price_usd": 0.1, "grants": [] }, { "id": "ok", "name": "y", "price_usd": 500.0, "grants": [{ "act": "heal_player", "amount": 1 }] }] }));
        let e: Vec<_> = validate(&c).into_iter().filter(|i| i.severity == "error").map(|i| i.path).collect();
        for p in ["monetization.shop[0].id", "monetization.shop[0].price_usd", "monetization.shop[0].grants", "monetization.shop[1].price_usd"] { assert!(e.contains(&p.to_string()), "missing {p} in {e:?}"); }
    }
    #[test] fn interstitials_cannot_flood_players() {
        let c = m(json!({ "interstitial": { "on": ["lose"], "min_gap": 5 } }));
        assert!(validate(&c).iter().any(|i| i.path == "monetization.interstitial.min_gap"));
    }
    #[test] fn catalog_matches_the_web_shop_shape() {
        let c = m(json!({ "shop": [{ "id": "turbo", "name": "Turbo", "price_usd": 1.99, "grants": [{ "act": "heal_player", "amount": 1 }] }] }));
        assert_eq!(catalog(&c), json!({ "items": [{ "id": "turbo", "name": "Turbo", "priceUsd": 1.99, "kind": "once" }] }));
    }
    #[test] fn the_example_game_passes_the_shop_test() {
        let (p, _) = crate::game::Project::from_json(include_str!("../games/monkey_road_rage.json")).unwrap();
        let r = crate::gamerules::shop_test(&p); assert!(r.ok, "{:?}", r.problems); assert_eq!((r.items_tested, r.ads_tested), (2, 2));
    }
    #[test] fn rules_cannot_use_ads_or_shop_that_do_not_exist() {
        let mut j: serde_json::Value = serde_json::from_str(include_str!("../games/monkey_road_rage.json")).unwrap();
        j["rules"].as_array_mut().unwrap().push(json!({ "when": { "on": "every", "seconds": 30.0 }, "do": [ { "act": "show_rewarded", "ad": "nope" } ] }));
        let e = crate::game::Project::from_json(&j.to_string()).err().expect("unknown ad is an error");
        assert!(e.iter().any(|i| i.message.contains("no rewarded ad called 'nope'")), "{e:?}");
        j["monetization"] = serde_json::Value::Null; j.as_object_mut().unwrap().remove("monetization");
        j["rules"].as_array_mut().unwrap().pop(); j["rules"].as_array_mut().unwrap().push(json!({ "when": { "on": "every", "seconds": 30.0 }, "do": [ { "act": "open_shop" } ] }));
        let e = crate::game::Project::from_json(&j.to_string()).err().expect("shop without monetization is an error");
        assert!(e.iter().any(|i| i.message.contains("no `monetization` block")), "{e:?}");
    }
    #[test] fn a_bot_still_wins_with_the_shop_present_and_never_pays() {
        let (p, _) = crate::game::Project::from_json(include_str!("../games/monkey_road_rage.json")).unwrap();
        let r = crate::gamerules::playtest(&p, 150.0); assert_eq!(r.outcome, "won", "{r:?}");
    }
    #[test] fn host_messages_round_trip_as_json() {
        let s = serde_json::to_string(&HostMsg::Buy { item: "turbo".into() }).unwrap();
        assert_eq!(s, r#"{"op":"buy","item":"turbo"}"#);
        let e: HostEvent = serde_json::from_str(r#"{"op":"ad_done","id":"heal","ok":true}"#).unwrap();
        assert_eq!(e, HostEvent::AdDone { id: "heal".into(), ok: true });
    }
}

/// Browser bridge. The page polls `host_take` once per frame ("" when idle, else a JSON array of HostMsg) and answers with `host_apply`.
pub fn host_take(sim: &mut crate::sim::Sim) -> String {
    let Some(g) = sim.game.as_mut() else { return String::new() };
    let m = g.drain_outbox(); if m.is_empty() { String::new() } else { serde_json::to_string(&m).unwrap_or_default() }
}
/// Apply one HostEvent given as JSON. Returns false for malformed input.
pub fn host_apply(sim: &mut crate::sim::Sim, json: &str) -> bool {
    let Ok(ev) = serde_json::from_str::<HostEvent>(json) else { return false };
    let Some(mut g) = sim.game.take() else { return false };
    g.host_event(sim, ev); sim.game = Some(g); true
}

#[cfg(test)]
mod bridge_tests {
    use super::*;
    #[test] fn the_browser_bridge_buys_restores_and_rejects_junk() {
        let (p, _) = crate::game::Project::from_json(include_str!("../games/monkey_road_rage.json")).unwrap();
        let mut s = crate::gamerules::instantiate(p);
        assert_eq!(host_take(&mut s), "");
        s.health = 20.0; s.game.as_mut().unwrap().buy("repair_kit");
        assert_eq!(host_take(&mut s), r#"[{"op":"buy","item":"repair_kit"}]"#);
        assert!(host_apply(&mut s, r#"{"op":"purchased","item":"repair_kit"}"#)); assert_eq!(s.health.round() as i32, 100);
        assert!(!host_apply(&mut s, "not json") && !host_apply(&mut s, r#"{"op":"purchased"}"#));
        // A verified one-time purchase from an earlier visit unlocks again (kills +3 from head_start).
        assert!(host_apply(&mut s, r#"{"op":"restore","item":"head_start"}"#)); assert_eq!(s.game.as_ref().unwrap().owned("head_start"), 1);
        assert!(host_apply(&mut s, r#"{"op":"restore","item":"head_start"}"#)); assert_eq!(s.game.as_ref().unwrap().owned("head_start"), 1, "a one-time item never stacks");
    }
}
