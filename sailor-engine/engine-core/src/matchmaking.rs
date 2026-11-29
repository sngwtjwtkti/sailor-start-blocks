//! Matchmaking: group queued players of similar skill and region; the allowed skill gap widens the longer they wait.
#[derive(Clone, Debug, PartialEq)]
pub struct Ticket { pub id: u64, pub skill: f32, pub region: String, pub party: u8, pub t: f64 }
#[derive(Clone, Debug)]
pub struct Config { pub players: usize, pub base_window: f32, pub growth_per_sec: f32, pub max_window: f32, pub any_region_after: f64 }
impl Default for Config { fn default() -> Self { Self { players: 2, base_window: 100.0, growth_per_sec: 20.0, max_window: 800.0, any_region_after: 30.0 } } }

fn window(c: &Config, t: &Ticket, now: f64) -> f32 { (c.base_window + c.growth_per_sec * (now - t.t).max(0.0) as f32).min(c.max_window) }

/// Remove and return every full match that can be formed right now. Oldest tickets are served first; no ticket is used twice.
pub fn find_matches(queue: &mut Vec<Ticket>, c: &Config, now: f64) -> Vec<Vec<Ticket>> {
    let mut out = vec![];
    'again: loop {
        queue.sort_by(|a, b| a.t.total_cmp(&b.t).then(a.id.cmp(&b.id)));
        for ai in 0..queue.len() {
            let a = queue[ai].clone(); let wa = window(c, &a, now);
            let mut cand: Vec<usize> = (0..queue.len()).filter(|&i| i != ai).filter(|&i| {
                let b = &queue[i]; let region_ok = a.region == b.region || now - a.t >= c.any_region_after || now - b.t >= c.any_region_after;
                region_ok && (a.skill - b.skill).abs() <= wa.min(window(c, b, now)) }).collect();
            cand.sort_by(|&x, &y| (queue[x].skill - a.skill).abs().total_cmp(&(queue[y].skill - a.skill).abs()).then(queue[x].id.cmp(&queue[y].id)));
            let (mut picked, mut total) = (vec![ai], a.party as usize);
            for i in cand { let p = queue[i].party as usize; if total + p <= c.players { picked.push(i); total += p; } if total == c.players { break; } }
            if total == c.players {
                picked.sort_unstable_by(|x, y| y.cmp(x)); let mut group: Vec<Ticket> = picked.iter().map(|&i| queue.remove(i)).collect(); group.reverse(); out.push(group); continue 'again;
            }
        }
        return out;
    }
}

const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// Six-character lobby code with no look-alike characters (no 0/O, 1/I).
pub fn lobby_code(seed: u64) -> String {
    let mut z = seed; (0..6).map(|_| { z = z.wrapping_add(0x9E3779B97F4A7C15); let mut x = z; x = (x ^ (x >> 30)).wrapping_mul(0xBF58476D1CE4E5B9); x = (x ^ (x >> 27)).wrapping_mul(0x94D049BB133111EB); ALPHABET[((x ^ (x >> 31)) % 32) as usize] as char }).collect()
}
pub fn normalize_code(s: &str) -> Option<String> { let u = s.trim().to_ascii_uppercase(); (u.len() == 6 && u.bytes().all(|b| ALPHABET.contains(&b))).then_some(u) }

#[cfg(test)]
mod tests {
    use super::*;
    fn t(id: u64, skill: f32, region: &str, party: u8, at: f64) -> Ticket { Ticket { id, skill, region: region.into(), party, t: at } }
    #[test] fn close_skill_matches_immediately_and_far_skill_waits() {
        let c = Config::default(); let mut q = vec![t(1, 1000.0, "eu", 1, 0.0), t(2, 1050.0, "eu", 1, 0.0), t(3, 1700.0, "eu", 1, 0.0)];
        let m = find_matches(&mut q, &c, 0.0); assert_eq!(m.len(), 1); assert_eq!(m[0].iter().map(|x| x.id).collect::<Vec<_>>(), vec![1, 2]); assert_eq!(q.len(), 1);
    }
    #[test] fn the_window_widens_with_waiting() {
        let c = Config::default(); let mut q = vec![t(1, 1000.0, "eu", 1, 0.0), t(2, 1500.0, "eu", 1, 0.0)];
        assert!(find_matches(&mut q, &c, 0.0).is_empty()); assert_eq!(find_matches(&mut q, &c, 30.0).len(), 1);
    }
    #[test] fn regions_stay_separate_until_the_wait_is_long() {
        let c = Config::default(); let mut q = vec![t(1, 1000.0, "eu", 1, 0.0), t(2, 1000.0, "us", 1, 0.0)];
        assert!(find_matches(&mut q, &c, 5.0).is_empty()); assert_eq!(find_matches(&mut q, &c, 31.0).len(), 1);
    }
    #[test] fn parties_fit_exactly_and_nobody_is_matched_twice() {
        let c = Config { players: 4, ..Default::default() };
        let mut q = vec![t(1, 1000.0, "eu", 2, 0.0), t(2, 1000.0, "eu", 1, 1.0), t(3, 1000.0, "eu", 1, 2.0), t(4, 1000.0, "eu", 2, 3.0), t(5, 1000.0, "eu", 1, 4.0)];
        let m = find_matches(&mut q, &c, 5.0); let ids: Vec<u64> = m.iter().flatten().map(|x| x.id).collect();
        assert!(m.iter().all(|g| g.iter().map(|x| x.party as usize).sum::<usize>() == 4)); let mut u = ids.clone(); u.sort(); u.dedup(); assert_eq!(u.len(), ids.len());
        assert_eq!(ids.len() + q.len(), 5);
    }
    #[test] fn lobby_codes_are_unambiguous_stable_and_parse_back() {
        let c = lobby_code(1); assert_eq!(c, lobby_code(1)); assert_ne!(c, lobby_code(2)); assert_eq!(c.len(), 6);
        assert!(!c.contains(['0', 'O', '1', 'I'])); assert_eq!(normalize_code(&format!(" {} ", c.to_lowercase())), Some(c)); assert_eq!(normalize_code("ABC0EF"), None);
        let set: std::collections::HashSet<_> = (0..5000).map(lobby_code).collect(); assert!(set.len() > 4990, "{}", set.len());
    }
}
