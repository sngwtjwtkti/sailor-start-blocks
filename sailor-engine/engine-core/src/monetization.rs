//! Server-authoritative economy: wallets, catalog purchases, entitlements, ad rewards and verified IAP receipts,
//! with creator revenue accounting. The engine takes 0% royalty. Client state is never trusted: every credit comes
//! from a verified receipt or reward token, each counted at most once, and no balance can go negative.
use std::collections::{BTreeMap, BTreeSet};
use serde::{Deserialize, Serialize};

/// Royalty the engine takes from creator revenue, in basis points. Fixed at zero.
pub const ENGINE_ROYALTY_BPS: u32 = 0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item { pub id: String, pub price_coins: u64 }

/// Store receipt as sent by a client; untrusted until a verifier accepts it.
#[derive(Clone, Debug)]
pub struct Receipt { pub store: String, pub transaction_id: String, pub product_id: String, pub player: String, pub payload: String }

/// What a store (Google Play, App Store, Stripe) confirmed for a receipt.
#[derive(Clone, Debug, PartialEq)]
pub struct Verified { pub product_id: String, pub player: String, pub gross_minor: u64, pub coins: u64 }

/// Hook for real store verification (server side). Tests use a deterministic fake.
pub trait ReceiptVerifier { fn verify(&self, r: &Receipt) -> Option<Verified>; }

#[derive(Debug, PartialEq)]
pub enum EconomyError { Corrupt(String), UnknownItem, InsufficientFunds, AlreadyOwned, InvalidReceipt, DuplicateTransaction, RewardCapReached, Mismatch, Overflow }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Entry { Iap { tx: String, player: String, coins: u64, gross_minor: u64, store_fee_minor: u64, creator_minor: u64 },
    AdReward { token: String, player: String, coins: u64 }, Purchase { player: String, item: String, coins: u64 } }

pub struct Economy {
    pub catalog: BTreeMap<String, Item>,
    pub wallets: BTreeMap<String, u64>,
    pub entitlements: BTreeMap<String, BTreeSet<String>>,
    pub ledger: Vec<Entry>,
    /// Store fee (e.g. 3000 = 30%) taken by the payment store before the creator share.
    pub store_fee_bps: u32,
    pub ad_reward_coins: u64, pub ad_rewards_per_day: u32,
    pub creator_earnings_minor: u64,
    seen_tx: BTreeSet<String>, seen_tokens: BTreeSet<String>, rewards_today: BTreeMap<(String, u32), u32>,
}

impl Economy {
    pub fn new(items: Vec<Item>, store_fee_bps: u32) -> Self {
        Self { catalog: items.into_iter().map(|i| (i.id.clone(), i)).collect(), wallets: BTreeMap::new(), entitlements: BTreeMap::new(),
            ledger: vec![], store_fee_bps: store_fee_bps.min(10_000), ad_reward_coins: 10, ad_rewards_per_day: 5, creator_earnings_minor: 0,
            seen_tx: BTreeSet::new(), seen_tokens: BTreeSet::new(), rewards_today: BTreeMap::new() }
    }
    pub fn balance(&self, player: &str) -> u64 { *self.wallets.get(player).unwrap_or(&0) }
    pub fn owns(&self, player: &str, item: &str) -> bool { self.entitlements.get(player).is_some_and(|s| s.contains(item)) }

    /// Split gross revenue: store fee first, then 0% engine royalty, the creator keeps the rest. Rounds in the creator's favour never beyond gross.
    pub fn split(&self, gross_minor: u64) -> (u64, u64, u64) {
        let fee = gross_minor * self.store_fee_bps as u64 / 10_000;
        let royalty = (gross_minor - fee) * ENGINE_ROYALTY_BPS as u64 / 10_000;
        (fee, royalty, gross_minor - fee - royalty)
    }

    /// Credit coins only for a receipt the store verified, for the same player and product, once per transaction.
    pub fn redeem_receipt(&mut self, r: &Receipt, v: &dyn ReceiptVerifier) -> Result<u64, EconomyError> {
        let key = format!("{}:{}", r.store, r.transaction_id);
        if self.seen_tx.contains(&key) { return Err(EconomyError::DuplicateTransaction); }
        let ok = v.verify(r).ok_or(EconomyError::InvalidReceipt)?;
        if ok.player != r.player || ok.product_id != r.product_id { return Err(EconomyError::Mismatch); }
        let bal = self.balance(&r.player).checked_add(ok.coins).ok_or(EconomyError::Overflow)?;
        let (fee, _, creator) = self.split(ok.gross_minor);
        self.seen_tx.insert(key);
        self.wallets.insert(r.player.clone(), bal);
        self.creator_earnings_minor += creator;
        self.ledger.push(Entry::Iap { tx: r.transaction_id.clone(), player: r.player.clone(), coins: ok.coins, gross_minor: ok.gross_minor, store_fee_minor: fee, creator_minor: creator });
        Ok(bal)
    }

    /// Grant a rewarded-ad payout for a server-issued token, once per token and up to the daily cap.
    pub fn grant_ad_reward(&mut self, player: &str, token: &str, day: u32) -> Result<u64, EconomyError> {
        if token.is_empty() { return Err(EconomyError::InvalidReceipt); }
        if self.seen_tokens.contains(token) { return Err(EconomyError::DuplicateTransaction); }
        let key = (player.to_string(), day);
        if *self.rewards_today.get(&key).unwrap_or(&0) >= self.ad_rewards_per_day { return Err(EconomyError::RewardCapReached); }
        let bal = self.balance(player).checked_add(self.ad_reward_coins).ok_or(EconomyError::Overflow)?;
        *self.rewards_today.entry(key).or_insert(0) += 1; self.seen_tokens.insert(token.to_string());
        self.wallets.insert(player.to_string(), bal);
        self.ledger.push(Entry::AdReward { token: token.into(), player: player.into(), coins: self.ad_reward_coins });
        Ok(bal)
    }

    /// Buy a catalog item at the catalog price; nothing changes unless the whole purchase succeeds.
    pub fn buy(&mut self, player: &str, item: &str) -> Result<u64, EconomyError> {
        let price = self.catalog.get(item).ok_or(EconomyError::UnknownItem)?.price_coins;
        if self.owns(player, item) { return Err(EconomyError::AlreadyOwned); }
        let bal = self.balance(player).checked_sub(price).ok_or(EconomyError::InsufficientFunds)?;
        self.wallets.insert(player.into(), bal);
        self.entitlements.entry(player.into()).or_default().insert(item.into());
        self.ledger.push(Entry::Purchase { player: player.into(), item: item.into(), coins: price });
        Ok(bal)
    }

    /// Persistable snapshot (economy.json beside scene.json): the full ledger plus replay-protection sets.
    pub fn snapshot(&self) -> String {
        let snap = EconomySnapshot { version: ECONOMY_SNAPSHOT_VERSION, catalog: self.catalog.values().cloned().collect(),
            store_fee_bps: self.store_fee_bps, ad_reward_coins: self.ad_reward_coins, ad_rewards_per_day: self.ad_rewards_per_day,
            ledger: self.ledger.clone(), wallets: self.wallets.clone(), entitlements: self.entitlements.clone(),
            creator_earnings_minor: self.creator_earnings_minor, seen_tx: self.seen_tx.clone(), seen_tokens: self.seen_tokens.clone(),
            rewards_today: self.rewards_today.iter().map(|((p, d), n)| (p.clone(), *d, *n)).collect() };
        serde_json::to_string_pretty(&snap).expect("economy snapshot serializes")
    }
    /// Restore a snapshot. Wallets, entitlements and creator earnings must match a replay of the ledger, so an edited
    /// balance file is rejected instead of trusted.
    pub fn restore(json: &str) -> Result<Self, EconomyError> {
        let s: EconomySnapshot = serde_json::from_str(json).map_err(|e| EconomyError::Corrupt(e.to_string()))?;
        if s.version != ECONOMY_SNAPSHOT_VERSION { return Err(EconomyError::Corrupt(format!("unsupported version {}", s.version))); }
        let mut e = Economy::new(s.catalog, s.store_fee_bps);
        e.ad_reward_coins = s.ad_reward_coins; e.ad_rewards_per_day = s.ad_rewards_per_day; e.ledger = s.ledger;
        e.seen_tx = s.seen_tx; e.seen_tokens = s.seen_tokens;
        e.rewards_today = s.rewards_today.into_iter().map(|(p, d, n)| ((p, d), n)).collect();
        let mut ents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new(); let mut creator = 0u64;
        for x in &e.ledger { match x {
            Entry::Purchase { player, item, .. } => { ents.entry(player.clone()).or_default().insert(item.clone()); }
            Entry::Iap { creator_minor, .. } => creator += creator_minor, Entry::AdReward { .. } => {} } }
        let replay: BTreeMap<String, u64> = e.replay_balances().into_iter().filter(|(_, b)| *b > 0).collect();
        let stored: BTreeMap<String, u64> = s.wallets.into_iter().filter(|(_, b)| *b > 0).collect();
        if replay != stored || ents != s.entitlements || creator != s.creator_earnings_minor {
            return Err(EconomyError::Corrupt("balances do not match the ledger".into()));
        }
        e.wallets = stored; e.entitlements = ents; e.creator_earnings_minor = creator;
        Ok(e)
    }

    /// Replaying the ledger must reproduce every wallet exactly (audit invariant).
    pub fn replay_balances(&self) -> BTreeMap<String, u64> {
        let mut w: BTreeMap<String, u64> = BTreeMap::new();
        for e in &self.ledger { match e {
            Entry::Iap { player, coins, .. } | Entry::AdReward { player, coins, .. } => *w.entry(player.clone()).or_default() += coins,
            Entry::Purchase { player, coins, .. } => *w.entry(player.clone()).or_default() -= coins,
        } }
        w
    }
}

pub const ECONOMY_SNAPSHOT_VERSION: u32 = 1;
#[derive(Serialize, Deserialize)]
struct EconomySnapshot {
    version: u32, catalog: Vec<Item>, store_fee_bps: u32, ad_reward_coins: u64, ad_rewards_per_day: u32,
    ledger: Vec<Entry>, wallets: BTreeMap<String, u64>, entitlements: BTreeMap<String, BTreeSet<String>>, creator_earnings_minor: u64,
    seen_tx: BTreeSet<String>, seen_tokens: BTreeSet<String>, rewards_today: Vec<(String, u32, u32)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake;
    impl ReceiptVerifier for Fake {
        fn verify(&self, r: &Receipt) -> Option<Verified> {
            (r.payload == format!("signed:{}", r.transaction_id)).then(|| Verified { product_id: "coins_100".into(), player: r.player.clone(), gross_minor: 199, coins: 100 })
        }
    }
    fn eco() -> Economy { Economy::new(vec![Item { id: "sword".into(), price_coins: 80 }, Item { id: "cape".into(), price_coins: 50 }], 3000) }
    fn rc(tx: &str, payload: &str) -> Receipt { Receipt { store: "play".into(), transaction_id: tx.into(), product_id: "coins_100".into(), player: "ava".into(), payload: payload.into() } }

    #[test]
    fn a_verified_receipt_credits_once_and_duplicates_are_rejected() {
        let mut e = eco();
        assert_eq!(e.redeem_receipt(&rc("t1", "signed:t1"), &Fake), Ok(100));
        assert_eq!(e.redeem_receipt(&rc("t1", "signed:t1"), &Fake), Err(EconomyError::DuplicateTransaction));
        assert_eq!(e.balance("ava"), 100);
    }
    #[test]
    fn forged_or_mismatched_receipts_credit_nothing() {
        let mut e = eco();
        assert_eq!(e.redeem_receipt(&rc("t2", "forged"), &Fake), Err(EconomyError::InvalidReceipt));
        let mut wrong = rc("t3", "signed:t3"); wrong.product_id = "coins_9999".into();
        assert_eq!(e.redeem_receipt(&wrong, &Fake), Err(EconomyError::Mismatch));
        assert_eq!(e.balance("ava"), 0);
        // A rejected receipt can still be redeemed later once it verifies.
        assert_eq!(e.redeem_receipt(&rc("t2", "signed:t2"), &Fake), Ok(100));
    }
    #[test]
    fn purchases_never_take_a_balance_below_zero() {
        let mut e = eco();
        assert_eq!(e.buy("ava", "sword"), Err(EconomyError::InsufficientFunds));
        e.redeem_receipt(&rc("t1", "signed:t1"), &Fake).unwrap();
        assert_eq!(e.buy("ava", "sword"), Ok(20));
        assert_eq!(e.buy("ava", "sword"), Err(EconomyError::AlreadyOwned));
        assert_eq!(e.buy("ava", "cape"), Err(EconomyError::InsufficientFunds));
        assert_eq!(e.buy("ava", "crown"), Err(EconomyError::UnknownItem));
        assert!(e.owns("ava", "sword") && !e.owns("ava", "cape"));
        assert_eq!(e.balance("ava"), 20);
        assert_eq!(e.replay_balances().get("ava"), Some(&20));
    }
    #[test]
    fn ad_rewards_are_once_per_token_and_capped_daily() {
        let mut e = eco();
        for i in 0..5 { e.grant_ad_reward("ava", &format!("tok{i}"), 1).unwrap(); }
        assert_eq!(e.grant_ad_reward("ava", "tok9", 1), Err(EconomyError::RewardCapReached));
        assert_eq!(e.grant_ad_reward("ava", "tok0", 2), Err(EconomyError::DuplicateTransaction));
        assert_eq!(e.grant_ad_reward("ava", "", 2), Err(EconomyError::InvalidReceipt));
        assert_eq!(e.grant_ad_reward("ava", "tok9", 2), Ok(60));
    }
    #[test]
    fn creator_keeps_everything_after_the_store_fee_with_zero_engine_royalty() {
        let mut e = eco();
        assert_eq!(ENGINE_ROYALTY_BPS, 0);
        assert_eq!(e.split(1000), (300, 0, 700));
        assert_eq!(Economy::new(vec![], 0).split(199), (0, 0, 199));
        e.redeem_receipt(&rc("t1", "signed:t1"), &Fake).unwrap();
        assert_eq!(e.creator_earnings_minor, 199 - 59);
    }
    #[test]
    fn snapshot_round_trip_keeps_balances_entitlements_and_replay_protection() {
        let mut e = eco();
        e.redeem_receipt(&rc("t1", "signed:t1"), &Fake).unwrap(); e.buy("ava", "sword").unwrap();
        e.grant_ad_reward("ava", "tok1", 3).unwrap();
        let json = e.snapshot();
        let mut back = Economy::restore(&json).unwrap();
        assert_eq!((back.balance("ava"), back.owns("ava", "sword"), back.creator_earnings_minor), (30, true, e.creator_earnings_minor));
        assert_eq!(back.snapshot(), json, "re-save is byte-identical");
        assert_eq!(back.redeem_receipt(&rc("t1", "signed:t1"), &Fake), Err(EconomyError::DuplicateTransaction));
        assert_eq!(back.grant_ad_reward("ava", "tok1", 3), Err(EconomyError::DuplicateTransaction));
    }
    #[test]
    fn a_tampered_snapshot_is_rejected() {
        let mut e = eco(); e.redeem_receipt(&rc("t1", "signed:t1"), &Fake).unwrap();
        let forged = e.snapshot().replacen("\"ava\": 100", "\"ava\": 999999", 1);
        assert!(forged.contains("999999"));
        assert!(matches!(Economy::restore(&forged), Err(EconomyError::Corrupt(_))));
        assert!(matches!(Economy::restore("not json"), Err(EconomyError::Corrupt(_))));
    }
}
