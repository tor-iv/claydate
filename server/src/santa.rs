//! Secret Santa domain logic, ported 1:1 from src/lib/santa/*.ts so a seed
//! replays the same draw in either implementation.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

// ── RNG ─────────────────────────────────────────────────────────────────────

/// mulberry32, bit-for-bit identical to the JS version.
pub struct Mulberry32(u32);

impl Mulberry32 {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }
    pub fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64) / 4_294_967_296.0
    }
}

pub fn random_seed() -> u32 {
    use rand::Rng;
    rand::thread_rng().gen_range(0..(i32::MAX as u32))
}

/// Fisher–Yates on a copy.
pub fn shuffle<T: Clone>(items: &[T], rng: &mut Mulberry32) -> Vec<T> {
    let mut out = items.to_vec();
    for i in (1..out.len()).rev() {
        let j = (rng.next_f64() * (i + 1) as f64).floor() as usize;
        out.swap(i, j);
    }
    out
}

// ── Matching ────────────────────────────────────────────────────────────────

pub enum MatchResult {
    Ok(Vec<(String, String)>),
    Err { reason: String, blocked_id: Option<String> },
}

const DEFAULT_MAX_STEPS: i64 = 1_000_000;

/// Each participant's drawable set, kept in roster order (like the JS Set).
fn build_allowed(participants: &[String], exclusions: &[(String, String)]) -> HashMap<String, Vec<String>> {
    let mut allowed: HashMap<String, Vec<String>> = participants
        .iter()
        .map(|p| (p.clone(), participants.iter().filter(|q| *q != p).cloned().collect()))
        .collect();
    for (a, b) in exclusions {
        if let Some(v) = allowed.get_mut(a) {
            v.retain(|x| x != b);
        }
        if let Some(v) = allowed.get_mut(b) {
            v.retain(|x| x != a);
        }
    }
    allowed
}

fn search(
    slots: usize,
    candidates_for: &dyn Fn(usize, &[String]) -> Vec<String>,
    accept_final: &dyn Fn(&[String]) -> bool,
    rng: &mut Mulberry32,
    steps: &mut i64,
) -> Option<Vec<String>> {
    fn fill(
        i: usize,
        slots: usize,
        chosen: &mut Vec<String>,
        used: &mut HashSet<String>,
        candidates_for: &dyn Fn(usize, &[String]) -> Vec<String>,
        accept_final: &dyn Fn(&[String]) -> bool,
        rng: &mut Mulberry32,
        steps: &mut i64,
    ) -> bool {
        if i == slots {
            return accept_final(chosen);
        }
        for c in shuffle(&candidates_for(i, chosen), rng) {
            if used.contains(&c) {
                continue;
            }
            if *steps <= 0 {
                return false;
            }
            *steps -= 1;
            used.insert(c.clone());
            chosen.push(c);
            if fill(i + 1, slots, chosen, used, candidates_for, accept_final, rng, steps) {
                return true;
            }
            let c = chosen.pop().unwrap();
            used.remove(&c);
            if *steps <= 0 {
                return false;
            }
        }
        false
    }
    let mut chosen = Vec::with_capacity(slots);
    let mut used = HashSet::new();
    fill(0, slots, &mut chosen, &mut used, candidates_for, accept_final, rng, steps).then_some(chosen)
}

pub fn match_people(
    participants: &[String],
    exclusions: &[(String, String)],
    no_mutual_pairs: bool,
    rng: &mut Mulberry32,
    max_steps: Option<i64>,
) -> MatchResult {
    let n = participants.len();
    let min_people = if no_mutual_pairs { 3 } else { 2 };
    if n < min_people {
        return MatchResult::Err {
            reason: if no_mutual_pairs {
                "one big gift chain needs at least 3 people".into()
            } else {
                "need at least 2 people to draw".into()
            },
            blocked_id: None,
        };
    }
    let allowed = build_allowed(participants, exclusions);
    for p in participants {
        if allowed[p].is_empty() {
            return MatchResult::Err { reason: format!("{p} has no one they can draw"), blocked_id: Some(p.clone()) };
        }
    }

    let mut steps = max_steps.unwrap_or(DEFAULT_MAX_STEPS);
    let chosen = if no_mutual_pairs {
        search(
            n,
            &|i, path| if i == 0 { vec![participants[0].clone()] } else { allowed[&path[i - 1]].clone() },
            &|path| allowed[&path[n - 1]].contains(&path[0]),
            rng,
            &mut steps,
        )
    } else {
        search(n, &|i, _| allowed[&participants[i]].clone(), &|_| true, rng, &mut steps)
    };

    match chosen {
        None => MatchResult::Err {
            reason: if steps <= 0 {
                "couldn't find a valid arrangement in time — loosen the exclusions".into()
            } else {
                "no valid arrangement exists with these exclusions — loosen them".into()
            },
            blocked_id: None,
        },
        Some(chosen) => MatchResult::Ok(if no_mutual_pairs {
            (0..n).map(|i| (chosen[i].clone(), chosen[(i + 1) % n].clone())).collect()
        } else {
            participants.iter().cloned().zip(chosen).collect()
        }),
    }
}

// ── Reveal PIN ──────────────────────────────────────────────────────────────

pub fn is_valid_passcode(code: &str) -> bool {
    (4..=6).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_digit())
}

fn scrypt32(code: &str, salt: &[u8]) -> [u8; 32] {
    // Node's crypto.scrypt defaults: N=16384 (log2 14), r=8, p=1
    let params = scrypt::Params::new(14, 8, 1, 32).expect("static params");
    let mut out = [0u8; 32];
    scrypt::scrypt(code.as_bytes(), salt, &params, &mut out).expect("valid output length");
    out
}

/// "saltHex:hashHex", same as src/lib/santa/passcode.ts.
pub fn hash_passcode(code: &str) -> String {
    let salt: [u8; 16] = rand::random();
    format!("{}:{}", hex::encode(salt), hex::encode(scrypt32(code, &salt)))
}

pub fn verify_passcode(code: &str, stored: &str) -> bool {
    use subtle::ConstantTimeEq;
    let Some((salt_hex, hash_hex)) = stored.split_once(':') else { return false };
    let (Ok(salt), Ok(expected)) = (hex::decode(salt_hex), hex::decode(hash_hex)) else { return false };
    if expected.len() != 32 {
        return false;
    }
    bool::from(scrypt32(code, &salt).ct_eq(&expected))
}

pub fn session_key_for(pin_hash: &str) -> String {
    let start = pin_hash.len().saturating_sub(16);
    pin_hash[start..].to_string()
}

// ── Lockout ─────────────────────────────────────────────────────────────────

pub const LOCKOUT_MAX_ATTEMPTS: u32 = 5;
pub const LOCKOUT_MS: i64 = 5 * 60 * 1000;

#[derive(Default)]
pub struct Lockout(Mutex<HashMap<String, (u32, i64)>>);

impl Lockout {
    /// Same policy as passcode.ts: lock for LOCKOUT_MS from the Nth failure, no
    /// extension while locked, counter restarts after the lock expires.
    pub fn register_failed(&self, id: &str, now: i64) {
        let mut m = self.0.lock().unwrap();
        let (count, locked_until) = m.get(id).copied().unwrap_or((0, 0));
        if locked_until > now {
            return;
        }
        let count = if locked_until == 0 { count + 1 } else { 1 };
        if count >= LOCKOUT_MAX_ATTEMPTS {
            m.insert(id.to_string(), (0, now + LOCKOUT_MS));
        } else {
            m.insert(id.to_string(), (count, 0));
        }
    }
    pub fn is_locked(&self, id: &str, now: i64) -> bool {
        let mut m = self.0.lock().unwrap();
        match m.get(id) {
            Some(&(_, until)) if until > now => true,
            Some(&(_, until)) if until != 0 => {
                m.remove(id);
                false
            }
            _ => false,
        }
    }
    pub fn clear(&self, id: &str) {
        self.0.lock().unwrap().remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("p{i}")).collect()
    }

    #[test]
    fn rng_matches_js() {
        let expected: Vec<f64> = serde_json::from_str(include_str!("../tests/fixtures/rng.json")).unwrap();
        let mut r = Mulberry32::new(42);
        for e in expected {
            assert_eq!(r.next_f64(), e);
        }
    }

    #[test]
    fn verifies_node_scrypt_hash() {
        let stored = include_str!("../tests/fixtures/pin.txt").trim();
        assert!(verify_passcode("4321", stored));
        assert!(!verify_passcode("4322", stored));
        assert!(!verify_passcode("1111", "garbage"));
        let fresh = hash_passcode("1111");
        assert!(verify_passcode("1111", &fresh));
    }

    #[test]
    fn draws_are_valid_permutations() {
        for seed in 0..200 {
            let p = people(6);
            let MatchResult::Ok(pairs) = match_people(&p, &[], false, &mut Mulberry32::new(seed), None) else { panic!() };
            let mut givers: Vec<_> = pairs.iter().map(|x| x.0.clone()).collect();
            let mut receivers: Vec<_> = pairs.iter().map(|x| x.1.clone()).collect();
            givers.sort();
            receivers.sort();
            assert_eq!(givers, p);
            assert_eq!(receivers, p);
            assert!(pairs.iter().all(|(g, r)| g != r));
        }
    }

    #[test]
    fn chain_mode_never_has_mutual_pairs_and_respects_exclusions() {
        let p = people(7);
        let ex = vec![("p0".to_string(), "p2".to_string()), ("p3".to_string(), "p4".to_string())];
        for seed in 0..100 {
            let MatchResult::Ok(pairs) = match_people(&p, &ex, true, &mut Mulberry32::new(seed), None) else { panic!() };
            let map: HashMap<_, _> = pairs.iter().cloned().collect();
            for (g, r) in &pairs {
                assert_ne!(map[r], *g, "mutual pair");
            }
            for (a, b) in &ex {
                assert_ne!(&map[a], b);
                assert_ne!(&map[b], a);
            }
        }
    }

    #[test]
    fn impossible_and_budget_errors() {
        // p0 excluded from everyone
        let p = people(3);
        let ex = vec![("p0".into(), "p1".into()), ("p0".into(), "p2".into())];
        let MatchResult::Err { blocked_id, .. } = match_people(&p, &ex, false, &mut Mulberry32::new(1), None) else { panic!() };
        assert_eq!(blocked_id.as_deref(), Some("p0"));
        let MatchResult::Err { reason, .. } = match_people(&people(25), &[], false, &mut Mulberry32::new(1), Some(1)) else { panic!() };
        assert!(reason.contains("in time"));
        assert!(matches!(match_people(&people(1), &[], false, &mut Mulberry32::new(1), None), MatchResult::Err { .. }));
    }

    #[test]
    fn same_seed_gives_same_draw_as_typescript() {
        let fixtures: Vec<serde_json::Value> = serde_json::from_str(include_str!("../tests/fixtures/draws.json")).unwrap();
        let ex = vec![("p0".to_string(), "p2".to_string())];
        for (no_mutual, fx) in [false, true].into_iter().zip(fixtures) {
            let expected: Vec<(String, String)> = serde_json::from_value(fx["pairs"].clone()).unwrap();
            let MatchResult::Ok(pairs) = match_people(&people(7), &ex, no_mutual, &mut Mulberry32::new(123), None) else { panic!() };
            assert_eq!(pairs, expected, "noMutualPairs={no_mutual}");
        }
    }

    #[test]
    fn deterministic_for_same_seed() {
        let a = match_people(&people(8), &[], false, &mut Mulberry32::new(7), None);
        let b = match_people(&people(8), &[], false, &mut Mulberry32::new(7), None);
        let (MatchResult::Ok(a), MatchResult::Ok(b)) = (a, b) else { panic!() };
        assert_eq!(a, b);
    }

    #[test]
    fn lockout_policy() {
        let l = Lockout::default();
        let t0 = 1_000_000;
        for _ in 0..LOCKOUT_MAX_ATTEMPTS - 1 {
            l.register_failed("a", t0);
        }
        assert!(!l.is_locked("a", t0));
        l.register_failed("a", t0);
        assert!(l.is_locked("a", t0 + LOCKOUT_MS - 1));
        assert!(!l.is_locked("b", t0));
        assert!(!l.is_locked("a", t0 + LOCKOUT_MS));
        for _ in 0..LOCKOUT_MAX_ATTEMPTS {
            l.register_failed("a", t0);
        }
        l.clear("a");
        assert!(!l.is_locked("a", t0));
    }
}
