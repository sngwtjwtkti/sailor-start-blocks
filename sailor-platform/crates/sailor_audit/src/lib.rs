//! Phase 5 / audit: signature-verified webhooks, an append-only hash-chained audit log, and a
//! cross-platform wallet that credits purchases idempotently and revokes them on refund/chargeback.
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

type HmacSha256 = Hmac<Sha256>;
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 { return None; }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

#[derive(Debug, PartialEq, Eq)]
pub enum SigError { Malformed, Expired, Mismatch }

/// Stripe-style header `t=<unix>,v1=<hex hmac of "t.payload">`. Constant-time compare, replay window.
pub fn verify_signed_webhook(secret: &[u8], header: &str, payload: &[u8], now_unix: u64, tolerance_s: u64) -> Result<(), SigError> {
    let (mut t, mut sigs) = (None, Vec::new());
    for part in header.split(',') {
        match part.split_once('=') { Some(("t", v)) => t = v.parse::<u64>().ok(), Some(("v1", v)) => sigs.push(v), _ => {} }
    }
    let t = t.ok_or(SigError::Malformed)?;
    if sigs.is_empty() { return Err(SigError::Malformed); }
    if now_unix.abs_diff(t) > tolerance_s { return Err(SigError::Expired); }
    let mut signed = format!("{t}.").into_bytes(); signed.extend_from_slice(payload);
    for s in sigs {
        let Some(bytes) = unhex(s) else { continue };
        let mut mac = HmacSha256::new_from_slice(secret).map_err(|_| SigError::Malformed)?;
        mac.update(&signed);
        if mac.verify_slice(&bytes).is_ok() { return Ok(()); }
    }
    Err(SigError::Mismatch)
}
pub fn sign_webhook(secret: &[u8], t: u64, payload: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret).unwrap();
    mac.update(format!("{t}.").as_bytes()); mac.update(payload);
    format!("t={t},v1={}", hex(&mac.finalize().into_bytes()))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuditEntry { pub seq: u64, pub source: String, pub external_id: String, pub kind: String, pub player: String, pub amount: i64, pub prev_hash: String, pub hash: String }

#[derive(Default, Serialize, Deserialize)]
pub struct AuditLog { entries: Vec<AuditEntry> }
impl AuditLog {
    pub fn append(&mut self, source: &str, external_id: &str, kind: &str, player: &str, amount: i64) -> &AuditEntry {
        let prev = self.entries.last().map_or("genesis".to_string(), |e| e.hash.clone());
        let seq = self.entries.len() as u64;
        let mut h = Sha256::new();
        for part in [seq.to_string().as_str(), source, external_id, kind, player, &amount.to_string(), &prev] { h.update((part.len() as u32).to_le_bytes()); h.update(part.as_bytes()); }
        let hash = hex(&h.finalize());
        self.entries.push(AuditEntry { seq, source: source.into(), external_id: external_id.into(), kind: kind.into(), player: player.into(), amount, prev_hash: prev, hash });
        self.entries.last().unwrap()
    }
    pub fn entries(&self) -> &[AuditEntry] { &self.entries }
    /// Recomputes the whole chain; any edited, removed or reordered entry is detected.
    pub fn verify(&self) -> Result<(), u64> {
        let mut prev = "genesis".to_string();
        for (i, e) in self.entries.iter().enumerate() {
            let mut h = Sha256::new();
            for part in [e.seq.to_string().as_str(), &e.source, &e.external_id, &e.kind, &e.player, &e.amount.to_string(), &prev] { h.update((part.len() as u32).to_le_bytes()); h.update(part.as_bytes()); }
            if e.seq != i as u64 || e.prev_hash != prev || hex(&h.finalize()) != e.hash { return Err(i as u64); }
            prev = e.hash.clone();
        }
        Ok(())
    }
    #[cfg(test)] fn tamper(&mut self, i: usize, amount: i64) { self.entries[i].amount = amount; }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Applied { Credited, Duplicate, Revoked { clamped: bool }, UnknownPurchase }

/// One wallet per `sailor_player_id`, credited by Stripe / RevenueCat / Steam alike.
#[derive(Default)]
pub struct Ledger {
    pub audit: AuditLog,
    balances: BTreeMap<(String, String), i64>,
    seen: BTreeSet<(String, String)>,
    purchases: BTreeMap<(String, String), (String, String, i64)>,
    refunds: BTreeMap<String, u32>,
}
impl Ledger {
    pub fn balance(&self, player: &str, item: &str) -> i64 { *self.balances.get(&(player.into(), item.into())).unwrap_or(&0) }
    pub fn credit(&mut self, source: &str, external_id: &str, player: &str, item: &str, qty: i64) -> Applied {
        if !self.seen.insert((source.into(), external_id.into())) { return Applied::Duplicate; }
        *self.balances.entry((player.into(), item.into())).or_insert(0) += qty;
        self.purchases.insert((source.into(), external_id.into()), (player.into(), item.into(), qty));
        self.audit.append(source, external_id, "credit", player, qty);
        Applied::Credited
    }
    /// Refund / chargeback: take back what that purchase granted, never below zero.
    pub fn revoke(&mut self, source: &str, purchase_id: &str, refund_event_id: &str) -> Applied {
        if !self.seen.insert((source.into(), refund_event_id.into())) { return Applied::Duplicate; }
        let Some((player, item, qty)) = self.purchases.get(&(source.to_string(), purchase_id.to_string())).cloned() else { return Applied::UnknownPurchase };
        let bal = self.balances.entry((player.clone(), item)).or_insert(0);
        let clamped = *bal < qty; *bal = (*bal - qty).max(0);
        *self.refunds.entry(player.clone()).or_insert(0) += 1;
        self.audit.append(source, refund_event_id, "revoke", &player, -qty);
        Applied::Revoked { clamped }
    }
    pub fn flagged_for_abuse(&self, player: &str, threshold: u32) -> bool { self.refunds.get(player).copied().unwrap_or(0) >= threshold }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn webhook_signature_replay_and_tamper() {
        let h = sign_webhook(b"whsec", 1000, b"{\"id\":\"evt_1\"}");
        assert_eq!(verify_signed_webhook(b"whsec", &h, b"{\"id\":\"evt_1\"}", 1100, 300), Ok(()));
        assert_eq!(verify_signed_webhook(b"whsec", &h, b"{\"id\":\"evt_2\"}", 1100, 300), Err(SigError::Mismatch));
        assert_eq!(verify_signed_webhook(b"other", &h, b"{\"id\":\"evt_1\"}", 1100, 300), Err(SigError::Mismatch));
        assert_eq!(verify_signed_webhook(b"whsec", &h, b"{\"id\":\"evt_1\"}", 5000, 300), Err(SigError::Expired));
        assert_eq!(verify_signed_webhook(b"whsec", "garbage", b"x", 0, 1), Err(SigError::Malformed));
    }
    #[test]
    fn same_player_inventory_from_two_stores_and_idempotent_replays() {
        let mut l = Ledger::default();
        assert_eq!(l.credit("stripe", "evt_1", "p1", "sword", 1), Applied::Credited);
        assert_eq!(l.credit("revenuecat", "rc_9", "p1", "gems", 250), Applied::Credited);
        assert_eq!(l.credit("stripe", "evt_1", "p1", "sword", 1), Applied::Duplicate, "webhook retry must not double-credit");
        assert_eq!((l.balance("p1", "sword"), l.balance("p1", "gems")), (1, 250));
        assert!(l.audit.verify().is_ok() && l.audit.entries().len() == 2);
    }
    #[test]
    fn refund_revokes_clamps_and_flags_repeat_abuse() {
        let mut l = Ledger::default();
        l.credit("stripe", "pi_1", "p1", "gems", 500);
        l.credit("stripe", "pi_2", "p1", "gems", 500);
        l.credit("steam", "so_3", "p1", "gems", 100);
        l.balances.insert(("p1".into(), "gems".into()), 50); // player already spent most of it
        assert_eq!(l.revoke("stripe", "pi_1", "re_1"), Applied::Revoked { clamped: true });
        assert_eq!(l.balance("p1", "gems"), 0, "balance never goes negative");
        assert_eq!(l.revoke("stripe", "pi_1", "re_1"), Applied::Duplicate);
        assert_eq!(l.revoke("stripe", "nope", "re_2"), Applied::UnknownPurchase);
        l.revoke("stripe", "pi_2", "re_3");
        assert!(l.flagged_for_abuse("p1", 2));
    }
    #[test]
    fn audit_chain_detects_tampering() {
        let mut l = AuditLog::default();
        for i in 0..5 { l.append("stripe", &format!("e{i}"), "credit", "p1", 10); }
        assert!(l.verify().is_ok());
        l.tamper(2, 9999);
        assert_eq!(l.verify(), Err(2));
    }
}
