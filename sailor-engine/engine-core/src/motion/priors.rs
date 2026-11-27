//! Learned motion-prior adapters (JCA — "Joints, Camera, Action!", ARDY, GenRA). Each is a
//! slot for a rig-conditioned generative model that would propose motion for an arbitrary
//! skeleton; their output would be projected through the same contact and physics solvers.
//! No model weights or inference runtime ship with the engine, so every adapter reports
//! Unavailable and the procedural synthesizer is used — never a faked "AI" result.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PriorStatus { Available, Unavailable(String) }

pub trait MotionPrior { fn id(&self) -> &'static str; fn status(&self) -> PriorStatus; }

pub struct Jca; pub struct Ardy; pub struct GenRa;
const MISSING: &str = "no model weights or inference runtime connected to the engine";
impl MotionPrior for Jca { fn id(&self) -> &'static str { "jca" } fn status(&self) -> PriorStatus { PriorStatus::Unavailable(MISSING.into()) } }
impl MotionPrior for Ardy { fn id(&self) -> &'static str { "ardy" } fn status(&self) -> PriorStatus { PriorStatus::Unavailable(MISSING.into()) } }
impl MotionPrior for GenRa { fn id(&self) -> &'static str { "genra" } fn status(&self) -> PriorStatus { PriorStatus::Unavailable(MISSING.into()) } }

pub fn registry() -> Vec<Box<dyn MotionPrior>> { vec![Box::new(Jca), Box::new(Ardy), Box::new(GenRa)] }

/// Picks the first available prior, otherwise the procedural synthesizer; returns (route, log).
pub fn route() -> (String, Vec<String>) {
    let mut log = vec![];
    for p in registry() { match p.status() { PriorStatus::Available => return (p.id().into(), log), PriorStatus::Unavailable(r) => log.push(format!("{}: unavailable ({r})", p.id())) } }
    log.push("using sailor-procedural synthesizer".into()); ("sailor-procedural".into(), log)
}
