//! Durable signed outbox. Invoke only from a verified host event producer.
use crate::{studio::{Studio,Principal,Capability,token,bounded_id},Error,Result};
use hmac::{Hmac,Mac};
use sha2::Sha256;
use rusqlite::{params,OptionalExtension};
use serde::{Serialize,Deserialize};
use uuid::Uuid;

#[derive(Debug,Clone,Copy,Serialize,Deserialize)]
pub enum EventKind { GamePublished, PurchaseCompleted, CrashSpike, TournamentEnded }
impl EventKind {fn name(self)->&'static str {match self {Self::GamePublished=>"game.published",Self::PurchaseCompleted=>"purchase.completed",Self::CrashSpike=>"crash.spike",Self::TournamentEnded=>"tournament.ended"}}}
pub fn signature(key:&[u8],timestamp:i64,event:&str,body:&[u8])->Result<String> {
    if key.len()<32 {return Err(Error::Invalid("webhook signing key must have at least 32 bytes".into()))}
    let mut h=Hmac::<Sha256>::new_from_slice(key).map_err(|_|Error::Invalid("signing key".into()))?;
    h.update(format!("{timestamp}.{event}.").as_bytes());h.update(body);Ok(hex::encode(h.finalize().into_bytes()))
}
pub fn verify(key:&[u8],timestamp:i64,event:&str,body:&[u8],sig:&str,now:i64)->Result<()> {
    if timestamp.abs_diff(now)>300 || key.len()<32 {return Err(Error::Denied)}
    let bytes=hex::decode(sig).map_err(|_|Error::Denied)?;
    let mut h=Hmac::<Sha256>::new_from_slice(key).map_err(|_|Error::Denied)?;
    h.update(format!("{timestamp}.{event}.").as_bytes());h.update(body);h.verify_slice(&bytes).map_err(|_|Error::Denied)
}
#[derive(Debug)]
pub struct Delivery {pub id:String,pub event:String,pub url:String,pub secret_ref:String,pub body:Vec<u8>,pub lease:String,pub attempts:i64}
pub trait SecretResolver {fn resolve(&self,reference:&str)->Result<Vec<u8>>;}
pub fn valid_url(value:&str)->Result<url::Url> {
    let url=url::Url::parse(value).map_err(|_|Error::Invalid("webhook URL".into()))?;
    if url.scheme()!="https" || url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() || url.port().is_some_and(|p|p!=443) || url.fragment().is_some() {
        return Err(Error::Invalid("webhooks require credential-free HTTPS on port 443".into()));
    } Ok(url)
}
fn public_ip(ip:std::net::IpAddr)->bool {
    match ip {
        std::net::IpAddr::V4(ip)=>{
            let [a,b,_,_]=ip.octets();
            !ip.is_private() && !ip.is_loopback() && !ip.is_link_local() && !ip.is_multicast() && !ip.is_broadcast() && !ip.is_documentation()
                && a!=0 && a<224 && !(a==100 && (64..=127).contains(&b)) && !(a==198 && (b==18 || b==19)) && !(a==192 && b==0)
        },
        std::net::IpAddr::V6(ip)=>{
            let bytes=ip.octets();
            // Accept only global-unicast 2000::/3, excluding documentation and transition ranges.
            (bytes[0]&0xe0)==0x20 && !(bytes[..4]==[0x20,0x01,0x0d,0xb8]) && !(bytes[..2]==[0x20,0x02]) && !(bytes[..4]==[0x20,0x01,0,0])
        }
    }
}
impl Studio {
    pub fn webhook_endpoint(&self,actor:&Principal,workspace:&str,url:&str,secret_ref:&str)->Result<String> {
        self.authorize(actor,workspace,Capability::ManageCredentials)?;valid_url(url)?;bounded_id(secret_ref)?;
        let id=Uuid::new_v4().to_string();self.db.execute("INSERT INTO endpoints(id,workspace,url,secret_ref) VALUES(?1,?2,?3,?4)",params![id,workspace,url,secret_ref])?;Ok(id)
    }
    pub fn disable_webhook(&self,actor:&Principal,workspace:&str,id:&str)->Result<()> {
        self.authorize(actor,workspace,Capability::ManageCredentials)?;
        self.db.execute("UPDATE endpoints SET enabled=0 WHERE id=?1 AND workspace=?2",params![id,workspace])?;Ok(())
    }
    /// Stable event id prevents duplicate queueing. Host must source purchase events from verified receipts.
    pub fn emit(&mut self,actor:&Principal,workspace:&str,event_id:&str,kind:EventKind,data:&serde_json::Value,now:i64)->Result<()> {
        self.authorize(actor,workspace,Capability::Publish)?;bounded_id(event_id)?;
        let body=serde_json::to_string(&serde_json::json!({"id":event_id,"type":kind.name(),"workspace":workspace,"created":now,"data":data}))?;
        if body.len()>65536 {return Err(Error::Invalid("event body limit".into()))}
        let tx=self.db.transaction()?;
        let existing:Option<(String,String)>=tx.query_row("SELECT workspace,body FROM events WHERE id=?1",[event_id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
        if let Some((w,b))=existing {if w!=workspace || b!=body {return Err(Error::Invalid("event id reused with different content".into()))}return Ok(())}
        tx.execute("INSERT INTO events VALUES(?1,?2,?3,?4,?5)",params![event_id,workspace,kind.name(),body,now])?;
        let ids={let mut q=tx.prepare("SELECT id FROM endpoints WHERE workspace=?1 AND enabled=1")?;let rows=q.query_map([workspace],|r|r.get::<_,String>(0))?;rows.collect::<std::result::Result<Vec<_>,_>>()?};
        for endpoint in ids {tx.execute("INSERT INTO deliveries(id,event,endpoint,due) VALUES(?1,?2,?3,?4)",params![Uuid::new_v4().to_string(),event_id,endpoint,now])?;}
        tx.commit()?;Ok(())
    }
    pub fn claim_delivery(&mut self,now:i64)->Result<Option<Delivery>> {
        let tx=self.db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute("UPDATE deliveries SET state='pending',lease=NULL WHERE state='sending' AND lease_until<=?1",[now])?;
        let row:Option<(String,String,String,String,String,i64)>=tx.query_row("SELECT d.id,d.event,p.url,p.secret_ref,e.body,d.attempts FROM deliveries d JOIN endpoints p ON d.endpoint=p.id JOIN events e ON d.event=e.id WHERE d.state='pending' AND d.due<=?1 AND p.enabled=1 ORDER BY d.due,d.id LIMIT 1",[now],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional()?;
        let Some((id,event,url,secret_ref,body,attempts))=row else {return Ok(None)};
        let lease=token();tx.execute("UPDATE deliveries SET state='sending',lease=?1,lease_until=?2 WHERE id=?3",params![lease,now.saturating_add(60),id])?;tx.commit()?;
        Ok(Some(Delivery{id,event,url,secret_ref,body:body.into_bytes(),lease,attempts}))
    }
    pub fn complete_delivery(&self,delivery:&Delivery,status:Option<u16>,now:i64)->Result<()> {
        let attempts=delivery.attempts+1;
        let state=match status {Some(200..=299)=>"delivered",Some(400..=499) if !matches!(status,Some(408|429))=>"dead",_ if attempts>=8=>"dead",_=>"pending"};
        let delay=(5_i64*(1_i64<<attempts.min(10))).min(3600);
        if self.db.execute("UPDATE deliveries SET state=?1,attempts=?2,due=?3,lease=NULL,lease_until=NULL WHERE id=?4 AND state='sending' AND lease=?5 AND lease_until>?6",params![state,attempts,now.saturating_add(delay),delivery.id,delivery.lease,now])?==0 {return Err(Error::Denied)}Ok(())
    }
    /// Re-resolve and pin public IPs on every attempt; redirects/proxies are disabled.
    pub fn dispatch_one(&mut self,secrets:&impl SecretResolver,now:i64)->Result<bool> {
        use std::net::ToSocketAddrs;
        let Some(delivery)=self.claim_delivery(now)? else {return Ok(false)};
        let outcome=(||->Result<Option<u16>>{
            let url=valid_url(&delivery.url)?;let host=url.host_str().ok_or(Error::Denied)?;
            let addresses:Vec<_>=(host,443).to_socket_addrs().map_err(|_|Error::Unavailable("webhook DNS".into()))?.collect();
            if addresses.is_empty() || addresses.iter().any(|a|!public_ip(a.ip())) {return Ok(Some(403))}
            let key=secrets.resolve(&delivery.secret_ref)?;let sig=signature(&key,now,&delivery.event,&delivery.body)?;
            let client=reqwest::blocking::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).timeout(std::time::Duration::from_secs(10)).resolve_to_addrs(host,&addresses).build().map_err(|_|Error::Unavailable("webhook client".into()))?;
            Ok(client.post(url).header("content-type","application/json").header("sailor-event-id",&delivery.event).header("sailor-timestamp",now.to_string()).header("sailor-signature",sig).body(delivery.body.clone()).send().ok().map(|r|r.status().as_u16()))
        })();
        self.complete_delivery(&delivery,outcome.as_ref().ok().copied().flatten(),now)?;
        outcome?;Ok(true)
    }
}