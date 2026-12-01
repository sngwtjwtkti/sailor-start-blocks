//! Event log scripts and the engine emit to; tests and the evaluator assert on it.
use std::collections::BTreeSet;

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Channel { Motion, Sound, Visual, Ui }
impl Channel {
    pub fn parse(s: &str) -> Option<Self> {
        match s { "motion" => Some(Self::Motion), "sound" => Some(Self::Sound), "visual" => Some(Self::Visual), "ui" => Some(Self::Ui), _ => None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record { pub tick: u64, pub channel: Channel, pub cause: String, pub name: String }

#[derive(Clone, Debug, Default)]
pub struct Telemetry { pub records: Vec<Record> }
impl Telemetry {
    pub fn emit(&mut self, tick: u64, channel: Channel, cause: &str, name: &str) {
        if self.records.len() < 100_000 { self.records.push(Record { tick, channel, cause: cause.into(), name: name.into() }); }
    }
    pub fn channels_for(&self, cause: &str) -> BTreeSet<Channel> {
        self.records.iter().filter(|r| r.cause == cause).map(|r| r.channel).collect()
    }
    pub fn causes(&self) -> BTreeSet<String> { self.records.iter().map(|r| r.cause.clone()).collect() }
    /// Layered-feedback rule: every listed primary action must reach at least two channels.
    pub fn layered_feedback_violations(&self, primary: &[&str]) -> Vec<String> {
        primary.iter().filter(|c| self.causes().contains(**c) && self.channels_for(c).len() < 2)
            .map(|c| format!("action '{c}' reached only {} channel(s)", self.channels_for(c).len())).collect()
    }
}
