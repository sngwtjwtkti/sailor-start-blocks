//! Behavior trees: Selector, Sequence, Inverter, Cooldown, Wait, Condition, Action. Re-evaluated each tick (reactive).
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status { Success, Failure, Running }

#[derive(Clone, Debug)]
pub enum Node {
    Sequence(Vec<Node>), Selector(Vec<Node>), Inverter(Box<Node>),
    /// After the child succeeds, fail for `secs`. `id` must be unique per tree.
    Cooldown { id: u32, secs: f32, child: Box<Node> },
    /// Running for `secs`, then Success.
    Wait { id: u32, secs: f32 },
    Condition(&'static str), Action(&'static str),
}

#[derive(Clone, Debug, Default)]
pub struct Blackboard { pub floats: BTreeMap<String, f32>, pub flags: BTreeMap<String, bool>, cooldowns: BTreeMap<u32, f32>, waits: BTreeMap<u32, f32> }
impl Blackboard {
    pub fn tick(&mut self, dt: f32) { for v in self.cooldowns.values_mut() { *v = (*v - dt).max(0.0); } }
    pub fn flag(&self, k: &str) -> bool { self.flags.get(k).copied().unwrap_or(false) }
}

pub trait Context {
    fn condition(&mut self, name: &str, bb: &Blackboard) -> bool;
    fn action(&mut self, name: &str, bb: &mut Blackboard, dt: f32) -> Status;
}

impl Node {
    pub fn tick(&self, cx: &mut dyn Context, bb: &mut Blackboard, dt: f32) -> Status {
        match self {
            Node::Sequence(cs) => { for c in cs { match c.tick(cx, bb, dt) { Status::Success => {} s => return s } } Status::Success }
            Node::Selector(cs) => { for c in cs { match c.tick(cx, bb, dt) { Status::Failure => {} s => return s } } Status::Failure }
            Node::Inverter(c) => match c.tick(cx, bb, dt) { Status::Success => Status::Failure, Status::Failure => Status::Success, s => s },
            Node::Cooldown { id, secs, child } => {
                if bb.cooldowns.get(id).copied().unwrap_or(0.0) > 0.0 { return Status::Failure; }
                let s = child.tick(cx, bb, dt);
                if s == Status::Success { bb.cooldowns.insert(*id, *secs); }
                s
            }
            Node::Wait { id, secs } => {
                let e = bb.waits.entry(*id).or_insert(0.0); *e += dt;
                if *e >= *secs { bb.waits.remove(id); Status::Success } else { Status::Running }
            }
            Node::Condition(n) => if cx.condition(n, bb) { Status::Success } else { Status::Failure },
            Node::Action(n) => cx.action(n, bb, dt),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Node::*;
    struct Guard { log: Vec<String>, sees: bool }
    impl Context for Guard {
        fn condition(&mut self, n: &str, _: &Blackboard) -> bool { match n { "sees_player" => self.sees, _ => false } }
        fn action(&mut self, n: &str, _: &mut Blackboard, _: f32) -> Status { self.log.push(n.into()); if n == "attack" { Status::Running } else { Status::Success } }
    }
    fn tree() -> Node { Selector(vec![Sequence(vec![Condition("sees_player"), Action("chase")]), Action("patrol")]) }
    #[test]
    fn selector_falls_back_and_sequence_gates() {
        let (mut g, mut bb) = (Guard { log: vec![], sees: false }, Blackboard::default());
        tree().tick(&mut g, &mut bb, 0.1); g.sees = true; tree().tick(&mut g, &mut bb, 0.1);
        assert_eq!(g.log, ["patrol", "chase"]);
    }
    #[test]
    fn running_propagates_and_inverter_flips() {
        let (mut g, mut bb) = (Guard { log: vec![], sees: true }, Blackboard::default());
        assert_eq!(Sequence(vec![Condition("sees_player"), Action("attack")]).tick(&mut g, &mut bb, 0.1), Status::Running);
        assert_eq!(Inverter(Box::new(Condition("sees_player"))).tick(&mut g, &mut bb, 0.1), Status::Failure);
    }
    #[test]
    fn cooldown_blocks_until_it_expires() {
        let (mut g, mut bb) = (Guard { log: vec![], sees: true }, Blackboard::default());
        let n = Cooldown { id: 1, secs: 1.0, child: Box::new(Action("shout")) };
        assert_eq!(n.tick(&mut g, &mut bb, 0.1), Status::Success);
        assert_eq!(n.tick(&mut g, &mut bb, 0.1), Status::Failure);
        bb.tick(1.1); assert_eq!(n.tick(&mut g, &mut bb, 0.1), Status::Success);
    }
    #[test]
    fn wait_runs_then_succeeds() {
        let (mut g, mut bb) = (Guard { log: vec![], sees: false }, Blackboard::default());
        let w = Wait { id: 9, secs: 0.3 };
        let s: Vec<Status> = (0..4).map(|_| w.tick(&mut g, &mut bb, 0.1)).collect();
        assert_eq!(s, [Status::Running, Status::Running, Status::Success, Status::Running]);
    }
}
