//! Real WebAuthn/FIDO2 cryptographic verification; biometric UI is owned by the OS.
//! No boolean "biometric succeeded" response is ever trusted. Challenges stay server-side.
use crate::{studio::{Principal, Studio, token, hash}, Error, Result};
use std::collections::HashMap;
use rusqlite::{params, OptionalExtension};
use webauthn_rs::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HighTrustAction { LinkAccount { provider: String }, Purchase { order_digest: String } }
struct Pending<T> { user: Uuid, expires: i64, state: T }
pub struct Passkeys {
    webauthn: Webauthn,
    registrations: HashMap<String,Pending<PasskeyRegistration>>,
    authentications: HashMap<String,Pending<(PasskeyAuthentication,HighTrustAction)>>,
    proofs: HashMap<String,Pending<HighTrustAction>>,
}
impl Passkeys {
    pub fn new(rp_id: &str, origin: &str) -> Result<Self> {
        let origin=Url::parse(origin).map_err(|_| Error::Invalid("passkey origin".into()))?;
        if origin.scheme()!="https" || origin.host_str().is_none() || !origin.username().is_empty() || origin.password().is_some() {
            return Err(Error::Invalid("passkeys require an HTTPS origin".into()));
        }
        let webauthn=WebauthnBuilder::new(rp_id,&origin).and_then(|b|b.rp_name("Sailor").build())
            .map_err(|e|Error::Invalid(e.to_string()))?;
        Ok(Self{webauthn,registrations:HashMap::new(),authentications:HashMap::new(),proofs:HashMap::new()})
    }
    fn prune(&mut self, now: i64) -> Result<()> {
        self.registrations.retain(|_,v|v.expires>now); self.authentications.retain(|_,v|v.expires>now); self.proofs.retain(|_,v|v.expires>now);
        if self.registrations.len()+self.authentications.len()+self.proofs.len()>=1000 {return Err(Error::Invalid("challenge capacity".into()))} Ok(())
    }
    fn credentials(db: &Studio, user: Uuid) -> Result<Vec<Passkey>> {
        db.db.execute_batch("CREATE TABLE IF NOT EXISTS passkeys(id TEXT PRIMARY KEY,member TEXT NOT NULL,credential TEXT NOT NULL)")?;
        let mut stmt=db.db.prepare("SELECT credential FROM passkeys WHERE member=?1")?;
        let rows=stmt.query_map([user.to_string()],|r|r.get::<_,String>(0))?;
        rows.map(|r|Ok(serde_json::from_str(&r?)?)).collect()
    }
    pub fn begin_registration(&mut self, db: &Studio, actor: &Principal, now: i64) -> Result<(String,CreationChallengeResponse)> {
        self.prune(now)?;
        let existing=Self::credentials(db,actor.user())?;
        if existing.len()>=10 {return Err(Error::Invalid("credential limit".into()))}
        let exclude=existing.iter().map(|c|c.cred_id().clone()).collect();
        let (challenge,state)=self.webauthn.start_passkey_registration(actor.user(),&actor.user().to_string(),"Sailor player",Some(exclude)).map_err(|e|Error::Invalid(e.to_string()))?;
        let id=token(); self.registrations.insert(hash(&id),Pending{user:actor.user(),expires:now.saturating_add(300),state}); Ok((id,challenge))
    }
    pub fn finish_registration(&mut self, db: &Studio, actor: &Principal, id: &str, credential: &RegisterPublicKeyCredential, now: i64) -> Result<()> {
        let p=self.registrations.remove(&hash(id)).ok_or(Error::Denied)?;
        if p.user!=actor.user() {return Err(Error::Denied)} if p.expires<=now {return Err(Error::Expired)}
        let key=self.webauthn.finish_passkey_registration(credential,&p.state).map_err(|_|Error::Denied)?;
        db.db.execute("INSERT INTO passkeys VALUES(?1,?2,?3)",params![hex::encode(key.cred_id().as_ref()),actor.user().to_string(),serde_json::to_string(&key)?])?; Ok(())
    }
    pub fn begin_action(&mut self, db: &Studio, actor: &Principal, action: HighTrustAction, now: i64) -> Result<(String,RequestChallengeResponse)> {
        self.prune(now)?;
        match &action {
            HighTrustAction::Purchase{order_digest} if order_digest.len()!=64 || !order_digest.bytes().all(|c|c.is_ascii_hexdigit()) => return Err(Error::Invalid("order digest".into())),
            HighTrustAction::LinkAccount{provider} if provider.is_empty() || provider.len()>64 => return Err(Error::Invalid("provider".into())), _=>{}
        }
        let keys=Self::credentials(db,actor.user())?;
        if keys.is_empty() {return Err(Error::Unavailable("register a passkey first".into()))}
        let (challenge,state)=self.webauthn.start_passkey_authentication(&keys).map_err(|e|Error::Invalid(e.to_string()))?;
        let id=token(); self.authentications.insert(hash(&id),Pending{user:actor.user(),expires:now.saturating_add(300),state:(state,action)}); Ok((id,challenge))
    }
    pub fn finish_action(&mut self, db: &Studio, actor: &Principal, id: &str, credential: &PublicKeyCredential, now: i64) -> Result<String> {
        let p=self.authentications.remove(&hash(id)).ok_or(Error::Denied)?;
        if p.user!=actor.user() {return Err(Error::Denied)} if p.expires<=now {return Err(Error::Expired)}
        let result=self.webauthn.finish_passkey_authentication(credential,&p.state.0).map_err(|_|Error::Denied)?;
        if !result.user_verified() {return Err(Error::Denied)}
        let key_id=hex::encode(result.cred_id().as_ref());
        let stored:Option<String>=db.db.query_row("SELECT credential FROM passkeys WHERE id=?1 AND member=?2",params![key_id,actor.user().to_string()],|r|r.get(0)).optional()?;
        let mut key:Passkey=serde_json::from_str(stored.as_deref().ok_or(Error::Denied)?)?;
        key.update_credential(&result).ok_or(Error::Denied)?;
        db.db.execute("UPDATE passkeys SET credential=?1 WHERE id=?2",params![serde_json::to_string(&key)?,key_id])?;
        let proof=token(); self.proofs.insert(hash(&proof),Pending{user:actor.user(),expires:now.saturating_add(60),state:p.state.1}); Ok(proof)
    }
    /// Consumed at the server's already-authorized account-link/payment boundary.
    pub fn consume(&mut self, actor: &Principal, proof: &str, action: &HighTrustAction, now: i64) -> Result<()> {
        let p=self.proofs.remove(&hash(proof)).ok_or(Error::Denied)?;
        if p.user!=actor.user() || &p.state!=action {return Err(Error::Denied)}
        if p.expires<=now {return Err(Error::Expired)} Ok(())
    }
}