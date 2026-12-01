//! Privacy-safe analytics and crash reports: events are sampled, scrubbed of personal fields, batched; crashes carry the last few log lines.
use std::collections::{BTreeMap, VecDeque};

const BANNED: &[&str] = &["email", "name", "phone", "ip", "address", "token", "password", "gps", "location"];
#[derive(Clone, Debug, PartialEq)]
pub struct Event { pub name: String, pub t: f64, pub props: BTreeMap<String, String> }

fn h(s: &str) -> u64 { let mut x = 0xcbf29ce484222325u64; for b in s.bytes() { x ^= b as u64; x = x.wrapping_mul(0x100000001b3); } x }
pub struct Analytics { pub session: u64, pub sample: f32, pub max_batch: usize, pub flush_after: f64, buf: Vec<Event>, last_flush: f64 }
impl Analytics {
    pub fn new(session: u64, sample: f32) -> Self { Self { session, sample, max_batch: 50, flush_after: 30.0, buf: vec![], last_flush: 0.0 } }
    /// Record an event. Personal-looking keys are dropped and values clipped. Sampling is per session, so a session is either fully in or out.
    pub fn track(&mut self, name: &str, t: f64, props: &[(&str, &str)]) -> bool {
        if ((h(&self.session.to_string()) % 10_000) as f32 / 10_000.0) >= self.sample { return false; }
        let props = props.iter().filter(|(k, _)| { let k = k.to_lowercase(); !BANNED.iter().any(|b| k.contains(b)) }).map(|(k, v)| (k.to_string(), v.chars().take(64).collect())).collect();
        self.buf.push(Event { name: name.chars().take(48).collect(), t, props }); true
    }
    /// Returns a batch to send when it is full or old enough.
    pub fn flush(&mut self, now: f64) -> Option<Vec<Event>> {
        if self.buf.len() >= self.max_batch || (!self.buf.is_empty() && now - self.last_flush >= self.flush_after) { self.last_flush = now; return Some(std::mem::take(&mut self.buf)); } None
    }
}

pub struct CrashRecorder { ring: VecDeque<String>, cap: usize, pub build: String }
impl CrashRecorder {
    pub fn new(build: &str, cap: usize) -> Self { Self { ring: VecDeque::new(), cap, build: build.into() } }
    pub fn log(&mut self, line: &str) { if self.ring.len() == self.cap { self.ring.pop_front(); } self.ring.push_back(line.chars().take(200).collect()); }
    pub fn report(&self, message: &str) -> String { format!("build {}\ncrash: {}\nlast {} lines:\n{}\n", self.build, message.chars().take(300).collect::<String>(), self.ring.len(), self.ring.iter().cloned().collect::<Vec<_>>().join("\n")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn personal_fields_never_leave_the_device_and_values_are_clipped() {
        let mut a = Analytics::new(1, 1.0); a.track("level_done", 0.0, &[("level", "3"), ("email", "x@y.z"), ("User_Name", "dave"), ("note", &"z".repeat(500))]);
        let e = a.flush(100.0).unwrap(); assert_eq!(e[0].props.keys().collect::<Vec<_>>(), vec!["level", "note"]); assert_eq!(e[0].props["note"].len(), 64);
    }
    #[test] fn sampling_is_per_session_and_close_to_the_rate() {
        let kept = (0..2000u64).filter(|s| Analytics::new(*s, 0.25).track("x", 0.0, &[])).count(); assert!((400..600).contains(&kept), "{kept}");
        let mut a = Analytics::new(7, 0.5); let first = a.track("x", 0.0, &[]); assert!((0..20).all(|_| a.track("x", 0.0, &[]) == first));
    }
    #[test] fn batches_flush_by_size_or_age() {
        let mut a = Analytics::new(1, 1.0); a.max_batch = 3; a.track("a", 0.0, &[]); a.track("b", 0.0, &[]); assert!(a.flush(1.0).is_none()); a.track("c", 0.0, &[]); assert_eq!(a.flush(1.0).unwrap().len(), 3);
        a.track("d", 2.0, &[]); assert!(a.flush(10.0).is_none()); assert_eq!(a.flush(40.0).unwrap().len(), 1); assert!(a.flush(100.0).is_none());
    }
    #[test] fn a_crash_report_keeps_only_the_most_recent_lines() {
        let mut c = CrashRecorder::new("1.2.3", 3); for i in 0..10 { c.log(&format!("line {i}")); } let r = c.report("boom");
        assert!(r.contains("line 9") && r.contains("line 7") && !r.contains("line 6") && r.contains("build 1.2.3") && r.contains("boom"));
    }
}
