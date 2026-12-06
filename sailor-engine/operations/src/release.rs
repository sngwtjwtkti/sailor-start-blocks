//! Closed distribution authority. Every pack read must re-check a live session.
use crate::{studio::{Studio,Principal,Capability,token,hash,bounded_id}, Error,Result};
use rusqlite::{params,OptionalExtension};
use serde::{Serialize,Deserialize};
use uuid::Uuid;

#[derive(Debug,Clone,Copy,Serialize,Deserialize)]
pub enum RingKind { Internal, ClosedBeta, PressEmbargo, Public }
impl RingKind { fn name(self)->&'static str {match self {Self::Internal=>"internal",Self::ClosedBeta=>"closed",Self::PressEmbargo=>"press",Self::Public=>"public"}} }
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct RingSpec { pub game:String,pub build_hash:String,pub kind:RingKind,pub opens:i64,pub expires:i64,pub embargo:i64,pub watermark:bool }
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct Access { pub ring:String,pub game:String,pub build_hash:String,pub expires:i64,pub embargo:i64,pub watermark_tag:Option<String> }
impl Studio {
    pub fn create_ring(&self, actor:&Principal, workspace:&str, spec:&RingSpec, now:i64)->Result<String> {
        self.authorize(actor,workspace,Capability::Publish)?; bounded_id(&spec.game)?;
        if spec.build_hash.len()!=64 || !spec.build_hash.bytes().all(|c|c.is_ascii_hexdigit()) || spec.expires<=now || spec.opens>=spec.expires || spec.embargo>spec.expires || spec.embargo<spec.opens {
            return Err(Error::Invalid("release times/build hash".into()));
        }
        let id=Uuid::new_v4().to_string(); self.db.execute("INSERT INTO rings(id,workspace,game,build_hash,kind,opens,expires,embargo,watermark) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",params![id,workspace,spec.game,spec.build_hash,spec.kind.name(),spec.opens,spec.expires,spec.embargo,spec.watermark])?; Ok(id)
    }
    pub fn ring_invite(&self, actor:&Principal, workspace:&str, ring:&str, member:Uuid, expires:i64, now:i64)->Result<String> {
        self.authorize(actor,workspace,Capability::Publish)?;
        let end:Option<i64>=self.db.query_row("SELECT expires FROM rings WHERE id=?1 AND workspace=?2 AND revoked=0 AND kind!='public'",params![ring,workspace],|r|r.get(0)).optional()?;
        if expires<=now || expires>end.ok_or(Error::Denied)? {return Err(Error::Invalid("invite expiry".into()))}
        let key=token(); self.db.execute("INSERT INTO ring_keys(key_hash,ring,member,expires) VALUES(?1,?2,?3,?4)",params![hash(&key),ring,member.to_string(),expires])?; Ok(key)
    }
    pub fn redeem_ring(&mut self, actor:&Principal, key:&str, now:i64)->Result<String> {
        let tx=self.db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let row:Option<(String,String,i64,i64,i64,i64,i64,i64)>=tx.query_row("SELECT k.ring,k.member,k.expires,k.used,k.revoked,r.opens,r.expires,r.revoked FROM ring_keys k JOIN rings r ON r.id=k.ring WHERE k.key_hash=?1",[hash(key)],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?))).optional()?;
        let (ring,member,end,used,revoked,opens,ring_end,ring_revoked)=row.ok_or(Error::Denied)?;
        if member!=actor.user().to_string() || now<opens {return Err(Error::Denied)}
        if end<=now || ring_end<=now || used!=0 || revoked!=0 || ring_revoked!=0 {return Err(Error::Expired)}
        let session=token(); let tag=format!("SL-{}",Uuid::new_v4().simple());
        tx.execute("UPDATE ring_keys SET used=1 WHERE key_hash=?1",[hash(key)])?;
        tx.execute("INSERT INTO ring_sessions(session_hash,ring,member,expires,watermark_tag) VALUES(?1,?2,?3,?4,?5)",params![hash(&session),ring,member,end.min(ring_end),tag])?; tx.commit()?; Ok(session)
    }
    pub fn ring_access(&self, actor:&Principal, session:&str, now:i64)->Result<Access> {
        let row:Option<(String,String,String,String,i64,i64,i64,i64,i64,bool,String)>=self.db.query_row("SELECT s.ring,s.member,r.game,r.build_hash,s.expires,r.opens,r.expires,s.revoked,r.revoked,r.watermark,s.watermark_tag FROM ring_sessions s JOIN rings r ON r.id=s.ring WHERE s.session_hash=?1",[hash(session)],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?,r.get(9)?,r.get(10)?))).optional()?;
        let (ring,member,game,build_hash,end,opens,ring_end,revoked,ring_revoked,watermark,tag)=row.ok_or(Error::Denied)?;
        if member!=actor.user().to_string() || now<opens {return Err(Error::Denied)}
        if end<=now || ring_end<=now || revoked!=0 || ring_revoked!=0 {return Err(Error::Expired)}
        let embargo=self.db.query_row("SELECT embargo FROM rings WHERE id=?1",[&ring],|r|r.get(0))?;
        Ok(Access{ring,game,build_hash,expires:end.min(ring_end),embargo,watermark_tag:watermark.then_some(tag)})
    }
    pub fn revoke_ring(&self, actor:&Principal, workspace:&str, ring:&str)->Result<()> {
        self.authorize(actor,workspace,Capability::Publish)?;
        if self.db.execute("UPDATE rings SET revoked=1 WHERE id=?1 AND workspace=?2",params![ring,workspace])?==0 {return Err(Error::Denied)} Ok(())
    }
    pub fn revoke_ring_member(&self, actor:&Principal, workspace:&str, ring:&str, member:Uuid)->Result<()> {
        self.authorize(actor,workspace,Capability::Publish)?;
        let belongs:bool=self.db.query_row("SELECT EXISTS(SELECT 1 FROM rings WHERE id=?1 AND workspace=?2)",params![ring,workspace],|r|r.get(0))?;
        if !belongs {return Err(Error::Denied)}
        self.db.execute("UPDATE ring_keys SET revoked=1 WHERE ring=?1 AND member=?2",params![ring,member.to_string()])?;
        self.db.execute("UPDATE ring_sessions SET revoked=1 WHERE ring=?1 AND member=?2",params![ring,member.to_string()])?; Ok(())
    }
    pub fn promote_public(&self, actor:&Principal, workspace:&str, ring:&str, now:i64)->Result<()> {
        self.authorize(actor,workspace,Capability::Publish)?;
        if self.db.execute("UPDATE rings SET kind='public' WHERE id=?1 AND workspace=?2 AND embargo<=?3 AND opens<=?3 AND expires>?3 AND revoked=0",params![ring,workspace,now])?==0 {return Err(Error::Denied)} Ok(())
    }
    /// Public discovery never returns an invite-only/embargoed/expired manifest.
    pub fn public_release(&self, ring:&str, now:i64)->Result<Access> {
        self.db.query_row("SELECT id,game,build_hash,expires,embargo FROM rings WHERE id=?1 AND kind='public' AND opens<=?2 AND embargo<=?2 AND expires>?2 AND revoked=0",params![ring,now],|r|Ok(Access{ring:r.get(0)?,game:r.get(1)?,build_hash:r.get(2)?,expires:r.get(3)?,embargo:r.get(4)?,watermark_tag:None})).optional()?.ok_or(Error::Denied)
    }
    pub fn submit_feedback(&self, actor:&Principal, session:&str, text:&str, now:i64)->Result<String> {
        let access=self.ring_access(actor,session,now)?;
        if text.trim().is_empty() || text.len()>8192 {return Err(Error::Invalid("feedback length".into()))}
        let id=Uuid::new_v4().to_string(); self.db.execute("INSERT INTO feedback VALUES(?1,?2,?3,?4,?5)",params![id,access.ring,actor.user().to_string(),text,now])?; Ok(id)
    }
    pub fn feedback(&self, actor:&Principal, workspace:&str, ring:&str)->Result<Vec<String>> {
        self.authorize(actor,workspace,Capability::ReadFeedback)?;
        let mut q=self.db.prepare("SELECT f.text FROM feedback f JOIN rings r ON f.ring=r.id WHERE f.ring=?1 AND r.workspace=?2 ORDER BY f.created,f.id")?;
        let rows=q.query_map(params![ring,workspace],|r|r.get(0))?; Ok(rows.collect::<std::result::Result<Vec<_>,_>>()?)
    }
}
/// A repeated opaque session-code mosaic changes real RGBA frame pixels.
/// Deterrence only: this is not tamper-proof DRM or invisible forensic attribution.
pub fn watermark_rgba(frame:&mut [u8],width:u32,height:u32,tag:&str)->Result<()> {
    let expected=(width as usize).checked_mul(height as usize).and_then(|v|v.checked_mul(4)).ok_or_else(||Error::Invalid("frame dimensions".into()))?;
    if expected!=frame.len() || width<32 || height<32 {return Err(Error::Invalid("frame dimensions".into()))}
    let bits=ShaBits::new(tag);
    for oy in (8..height.saturating_sub(16)).step_by(120) { for ox in (8..width.saturating_sub(16)).step_by(180) {
        for y in 0..8 {for x in 0..8 {if bits.on(x,y) {for dy in 0..2 {for dx in 0..2 {
            let i=(((oy+y*2+dy)*width+ox+x*2+dx)*4) as usize;
            for c in 0..3 {frame[i+c]=((frame[i+c] as u16*3+255)/4) as u8;}
        }}}}}
    }} Ok(())
}
struct ShaBits([u8;32]);
impl ShaBits {fn new(tag:&str)->Self {use sha2::{Digest,Sha256};Self(Sha256::digest(tag.as_bytes()).into())} fn on(&self,x:u32,y:u32)->bool {let bit=(y*8+x) as usize;self.0[bit/8]&(1<<(bit%8))!=0}}