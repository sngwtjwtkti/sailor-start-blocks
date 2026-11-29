//! Job runner state machine for "describe a game": plan, assets, rig, animate, assemble, judge, deliver.
//! Handles retries with backoff, a spending cap per job, duplicate requests, and judge-driven revisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage { Plan, Assets, Rig, Animate, Assemble, Judge, Deliver }
impl Stage { fn next(self) -> Option<Self> { use Stage::*; Some(match self { Plan => Assets, Assets => Rig, Rig => Animate, Animate => Assemble, Assemble => Judge, Judge => Deliver, Deliver => return None }) } }
#[derive(Clone, Debug, PartialEq)]
pub enum Status { Queued, Running, Done, Failed(String), Halted(String) }
#[derive(Clone, Debug)]
pub struct Job { pub id: u64, pub key: String, pub stage: Stage, pub status: Status, pub attempt: u32, pub revisions: u32, pub budget_cents: u32, pub spent_cents: u32, pub ready_at: f64 }
pub struct Queue { pub jobs: Vec<Job>, pub max_attempts: u32, pub max_revisions: u32, pub backoff_base: f64 }
impl Queue {
    pub fn new() -> Self { Self { jobs: vec![], max_attempts: 3, max_revisions: 2, backoff_base: 5.0 } }
    /// Same key twice returns the same job, so a double-tapped button never starts (or bills) twice.
    pub fn submit(&mut self, key: &str, budget_cents: u32) -> u64 {
        if let Some(j) = self.jobs.iter().find(|j| j.key == key) { return j.id; }
        let id = self.jobs.len() as u64 + 1; self.jobs.push(Job { id, key: key.into(), stage: Stage::Plan, status: Status::Queued, attempt: 0, revisions: 0, budget_cents, spent_cents: 0, ready_at: 0.0 }); id
    }
    fn get(&mut self, id: u64) -> &mut Job { self.jobs.iter_mut().find(|j| j.id == id).expect("unknown job") }
    pub fn next_ready(&mut self, now: f64) -> Option<u64> { let j = self.jobs.iter_mut().find(|j| j.status == Status::Queued && j.ready_at <= now)?; j.status = Status::Running; Some(j.id) }
    /// A stage finished and cost `cost_cents`. Going over budget halts the job before more money is spent.
    pub fn complete(&mut self, id: u64, cost_cents: u32) {
        let j = self.get(id); j.spent_cents += cost_cents; j.attempt = 0;
        if j.spent_cents > j.budget_cents { j.status = Status::Halted(format!("spent {} of {} cents", j.spent_cents, j.budget_cents)); return; }
        match j.stage.next() { Some(n) => { j.stage = n; j.status = Status::Queued; } None => j.status = Status::Done }
    }
    pub fn fail(&mut self, id: u64, now: f64, why: &str) {
        let (max, base) = (self.max_attempts, self.backoff_base); let j = self.get(id); j.attempt += 1;
        if j.attempt >= max { j.status = Status::Failed(why.into()); } else { j.status = Status::Queued; j.ready_at = now + base * 2f64.powi(j.attempt as i32 - 1); }
    }
    /// The judge's verdict: pass goes on to delivery, fail sends the job back to assembly for a limited number of revisions.
    pub fn judged(&mut self, id: u64, pass: bool, cost_cents: u32) {
        if pass { self.complete(id, cost_cents); return; }
        let maxr = self.max_revisions; let j = self.get(id); j.spent_cents += cost_cents; j.revisions += 1; j.attempt = 0;
        if j.spent_cents > j.budget_cents { j.status = Status::Halted("budget".into()); } else if j.revisions > maxr { j.status = Status::Failed("judge rejected every revision".into()); } else { j.stage = Stage::Assemble; j.status = Status::Queued; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run_to(q: &mut Queue, id: u64, stage: Stage) { while q.jobs[id as usize - 1].stage != stage { assert_eq!(q.next_ready(0.0), Some(id)); q.complete(id, 1); } }
    #[test] fn a_job_walks_every_stage_to_done() {
        let mut q = Queue::new(); let id = q.submit("game-1", 100); run_to(&mut q, id, Stage::Judge);
        assert_eq!(q.next_ready(0.0), Some(id)); q.judged(id, true, 1); assert_eq!(q.next_ready(0.0), Some(id)); q.complete(id, 0); assert_eq!(q.jobs[0].status, Status::Done);
    }
    #[test] fn duplicate_submissions_share_one_job() { let mut q = Queue::new(); assert_eq!(q.submit("k", 5), q.submit("k", 500)); assert_eq!(q.jobs.len(), 1); assert_eq!(q.jobs[0].budget_cents, 5); }
    #[test] fn failures_retry_with_growing_delay_then_give_up() {
        let mut q = Queue::new(); let id = q.submit("k", 100); q.next_ready(0.0); q.fail(id, 0.0, "gpu busy");
        assert_eq!(q.next_ready(1.0), None, "must wait out the backoff"); assert_eq!(q.next_ready(5.0), Some(id)); q.fail(id, 5.0, "gpu busy"); assert_eq!(q.next_ready(14.0), None); assert_eq!(q.next_ready(15.0), Some(id));
        q.fail(id, 15.0, "gpu busy"); assert_eq!(q.jobs[0].status, Status::Failed("gpu busy".into()));
    }
    #[test] fn the_budget_cap_stops_spending() { let mut q = Queue::new(); let id = q.submit("k", 10); q.next_ready(0.0); q.complete(id, 11); assert!(matches!(q.jobs[0].status, Status::Halted(_))); assert_eq!(q.next_ready(1e9), None); }
    #[test] fn a_rejected_build_is_revised_a_limited_number_of_times() {
        let mut q = Queue::new(); let id = q.submit("k", 1000); run_to(&mut q, id, Stage::Judge);
        for _ in 0..2 { q.next_ready(0.0); q.judged(id, false, 1); assert_eq!(q.jobs[0].stage, Stage::Assemble); run_to(&mut q, id, Stage::Judge); }
        q.next_ready(0.0); q.judged(id, false, 1); assert!(matches!(q.jobs[0].status, Status::Failed(_)));
    }
}
