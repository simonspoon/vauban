//! System adapters. Production defaults for [`Clock`] and [`IdGen`].

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use vauban_contract::diagram::DiagramId;

use crate::ports::{Clock, IdGen};

/// Wall-clock [`Clock`] backed by `SystemTime::now`.
pub struct SystemClock;

impl SystemClock {
    pub fn new() -> Self {
        Self
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self
    }
}

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// Base36 8-char slug [`IdGen`]. Seed = epoch millis. Subsequent ids
/// increment an atomic counter and re-encode, guaranteeing uniqueness
/// within one process. Collision across independent processes is
/// tolerated — the store `create` call returns `StoreError` on dup.
pub struct Base36IdGen {
    counter: AtomicU64,
}

impl Base36IdGen {
    pub fn new() -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        Self {
            counter: AtomicU64::new(seed),
        }
    }
}

impl Default for Base36IdGen {
    fn default() -> Self {
        Self::new()
    }
}

impl IdGen for Base36IdGen {
    fn next_id(&self) -> DiagramId {
        let n = self.counter.fetch_add(1, Ordering::SeqCst);
        DiagramId(to_base36(n, 8))
    }
}

/// Encode `n` as base36, zero-padded (from the right) to `width` chars.
/// If `n` exceeds the width, the least-significant digits win — this is
/// fine for id purposes, collision is handled at the store layer.
fn to_base36(mut n: u64, width: usize) -> String {
    const ALPHABET: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut buf = [b'0'; 32];
    let mut i = buf.len();
    if n == 0 {
        i -= 1;
        buf[i] = b'0';
    } else {
        while n > 0 && i > 0 {
            i -= 1;
            buf[i] = ALPHABET[(n % 36) as usize];
            n /= 36;
        }
    }
    let digits = &buf[i..];
    let s = std::str::from_utf8(digits).expect("ascii");
    if s.len() >= width {
        s[s.len() - width..].to_string()
    } else {
        let mut out = String::with_capacity(width);
        for _ in 0..(width - s.len()) {
            out.push('0');
        }
        out.push_str(s);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base36_width_padded() {
        assert_eq!(to_base36(0, 8), "00000000");
        assert_eq!(to_base36(1, 8), "00000001");
        assert_eq!(to_base36(35, 8), "0000000z");
        assert_eq!(to_base36(36, 8), "00000010");
    }

    #[test]
    fn base36_truncates_when_too_wide() {
        // u64::MAX in base36 is 13 chars — truncates to last 8.
        let s = to_base36(u64::MAX, 8);
        assert_eq!(s.len(), 8);
    }

    #[test]
    fn id_gen_unique_per_call() {
        let g = Base36IdGen::new();
        let a = g.next_id();
        let b = g.next_id();
        assert_ne!(a, b);
        assert_eq!(a.as_str().len(), 8);
    }
}
