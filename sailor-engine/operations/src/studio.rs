//! Service-side workspace authority, independent of creator profiles and client storage.
use crate::{Error, Result};
use rand::RngCore;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub trait IdentityVerifier { fn verify(&self, bearer: &str) -> Result<Uuid>; }
#[derive(Debug, Clone)]
pub struct Principal { user: Uuid }
impl Principal {
    pub fn authenticate(verifier: &impl IdentityVerifier, bearer: &str) -> Result<Self> {
        Ok(Self { user: verifier.verify(bearer)? })
    }
    pub fn user(&self) -> Uuid { self.user }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role { Owner, Editor, Playtester, FinanceReadOnly }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability { ManageTeam, Edit, Playtest, Publish, ReadFinance, ManageCredentials, ReadFeedback }
impl Role {
    pub fn allows(self, cap: Capability) -> bool {
        match self {
            Self::Owner => true,
            Self::Editor => matches!(cap, Capability::Edit | Capability::Playtest | Capability::ReadFeedback),
            Self::Playtester => cap == Capability::Playtest,
            Self::FinanceReadOnly => cap == Capability::ReadFinance,
        }
    }
    fn name(self) -> &'static str { match self { Self::Owner=>"owner",Self::Editor=>"editor",Self::Playtester=>"playtester",Self::FinanceReadOnly=>"finance" } }
    fn parse(s: &str) -> Result<Self> { match s {"owner"=>Ok(Self::Owner),"editor"=>Ok(Self::Editor),"playtester"=>Ok(Self::Playtester),"finance"=>Ok(Self::FinanceReadOnly),_=>Err(Error::Denied)} }
}
pub(crate) fn token() -> String { let mut bytes=[0u8;32]; rand::rngs::OsRng.fill_bytes(&mut bytes); hex::encode(bytes) }
pub(crate) fn hash(s: &str) -> String { hex::encode(Sha256::digest(s.as_bytes())) }
pub(crate) fn bounded_id(s: &str) -> Result<()> {
    if s.is_empty() || s.len()>128 || !s.chars().all(|c| c.is_ascii_alphanumeric() || c=='-' || c=='_') { return Err(Error::Invalid("identifier".into())); } Ok(())
}
pub struct Studio { pub(crate) db: Connection }
impl Studio {
    pub fn open(path: &std::path::Path) -> Result<Self> { Self::from_connection(Connection::open(path)?) }
    pub fn memory() -> Result<Self> { Self::from_connection(Connection::open_in_memory()?) }
    fn from_connection(db: Connection) -> Result<Self> {
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.execute_batch(include_str!("schema.sql"))?; Ok(Self { db })
    }
    pub fn create_workspace(&mut self, actor: &Principal, name: &str) -> Result<String> {
        if name.trim().is_empty() || name.len()>200 { return Err(Error::Invalid("workspace name".into())); }
        let id=Uuid::new_v4().to_string(); let tx=self.db.transaction()?;
        tx.execute("INSERT INTO workspaces(id,name) VALUES(?1,?2)",params![id,name])?;
        tx.execute("INSERT INTO memberships VALUES(?1,?2,'owner')",params![id,actor.user.to_string()])?;
        tx.commit()?; Ok(id)
    }
    pub fn role(&self, actor: &Principal, workspace: &str) -> Result<Role> {
        let r:Option<String>=self.db.query_row("SELECT role FROM memberships WHERE workspace=?1 AND member=?2",params![workspace,actor.user.to_string()],|r|r.get(0)).optional()?;
        Role::parse(r.as_deref().ok_or(Error::Denied)?)
    }
    pub fn authorize(&self, actor: &Principal, workspace: &str, cap: Capability) -> Result<()> {
        if self.role(actor,workspace)?.allows(cap) {Ok(())} else {Err(Error::Denied)}
    }
    /// Invite is bound to an already verified account, not a caller-supplied role on accept.
    pub fn invite(&self, actor: &Principal, workspace: &str, member: Uuid, role: Role, now: i64, expires: i64) -> Result<String> {
        self.authorize(actor,workspace,Capability::ManageTeam)?;
        if role==Role::Owner || expires<=now || expires.saturating_sub(now)>30*86400 || member==actor.user { return Err(Error::Invalid("invite role/expiry/member".into())); }
        let key=token(); self.db.execute("INSERT INTO team_invites VALUES(?1,?2,?3,?4,?5,0)",params![hash(&key),workspace,member.to_string(),role.name(),expires])?; Ok(key)
    }
    pub fn accept(&mut self, actor: &Principal, key: &str, now: i64) -> Result<()> {
        let tx=self.db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let row:Option<(String,String,String,i64,i64)>=tx.query_row("SELECT workspace,member,role,expires,used FROM team_invites WHERE key_hash=?1",[hash(key)],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional()?;
        let (workspace,member,role,expires,used)=row.ok_or(Error::Denied)?;
        if member!=actor.user.to_string() {return Err(Error::Denied)}
        if expires<=now || used!=0 {return Err(Error::Expired)}
        // Never overwrite an existing membership, especially an owner.
        tx.execute("INSERT INTO memberships VALUES(?1,?2,?3)",params![workspace,member,role])?;
        tx.execute("UPDATE team_invites SET used=1 WHERE key_hash=?1",[hash(key)])?; tx.commit()?; Ok(())
    }
    pub fn revoke_invite(&self, actor: &Principal, workspace: &str, key: &str) -> Result<()> {
        self.authorize(actor,workspace,Capability::ManageTeam)?;
        self.db.execute("UPDATE team_invites SET used=1 WHERE workspace=?1 AND key_hash=?2",params![workspace,hash(key)])?; Ok(())
    }
    pub fn remove_member(&self, actor: &Principal, workspace: &str, member: Uuid) -> Result<()> {
        self.authorize(actor,workspace,Capability::ManageTeam)?;
        let changed=self.db.execute("DELETE FROM memberships WHERE workspace=?1 AND member=?2 AND role!='owner'",params![workspace,member.to_string()])?;
        if changed==0 {return Err(Error::Denied)} Ok(())
    }
    pub fn transfer_owner(&mut self, actor: &Principal, workspace: &str, member: Uuid) -> Result<()> {
        self.authorize(actor,workspace,Capability::ManageTeam)?;
        if member==actor.user {return Err(Error::Invalid("same owner".into()))}
        let tx=self.db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let exists:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM memberships WHERE workspace=?1 AND member=?2)",params![workspace,member.to_string()],|r|r.get(0))?;
        if !exists {return Err(Error::Denied)}
        tx.execute("UPDATE memberships SET role='editor' WHERE workspace=?1 AND role='owner'",[workspace])?;
        tx.execute("UPDATE memberships SET role='owner' WHERE workspace=?1 AND member=?2",params![workspace,member.to_string()])?; tx.commit()?; Ok(())
    }
}