//! Whether the teacher is still looking at a worksheet being made (issue #547): the worksheet's
//! page and the prep page poll `GET /api/worksheets/:id` or `…/jobs` every few seconds, so a
//! worksheet not asked about for [`WATCH_SECS`] has been left, and its teacher is told in the
//! bell when it is done. Kept in memory: after a restart nobody counts as watching, so the bell
//! rings (the safe side).

use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::time::Instant;

/// How long after the last poll a worksheet still counts as watched.
pub const WATCH_SECS: u64 = 30;

static SEEN: LazyLock<Mutex<HashMap<i64, Instant>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Records that the teacher is looking at this worksheet right now, and drops entries older than
/// ten minutes so the map stays small.
pub fn seen(worksheet_id: i64) {
    let mut map = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    map.insert(worksheet_id, now);
    map.retain(|_, seen_at| now.duration_since(*seen_at).as_secs() < 600);
}

/// Whether the teacher has looked at this worksheet within [`WATCH_SECS`].
pub fn watched(worksheet_id: i64) -> bool {
    let map = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    match map.get(&worksheet_id) {
        Some(seen_at) => seen_at.elapsed().as_secs() < WATCH_SECS,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_seen_is_not_watched() {
        assert!(!watched(9_000_001));
    }

    #[test]
    fn seen_is_watched() {
        seen(9_000_002);
        assert!(watched(9_000_002));
    }
}
