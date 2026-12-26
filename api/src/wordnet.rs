//! Bundled WordNet relation lookup.
//!
//! Implementation assisted by meta-models/Muse-Glimmer-1.5-30B.

use std::collections::HashSet;
use std::io::Read;
use std::sync::LazyLock;

use flate2::read::GzDecoder;

static DATA: &[u8] = include_bytes!("../data/wordnet.tsv.gz");

static PAIRS: LazyLock<HashSet<String>> = LazyLock::new(|| {
    let mut decoder = GzDecoder::new(DATA);
    let mut text = String::new();
    if decoder.read_to_string(&mut text).is_err() {
        return HashSet::new();
    }
    text.lines().map(str::to_owned).collect()
});

pub(crate) fn related(word: &str, candidate: &str, opposite: bool) -> bool {
    let a = word.trim().to_ascii_lowercase();
    let b = candidate.trim().to_ascii_lowercase();

    if a.is_empty() || b.is_empty() || a == b {
        return false;
    }
    if a.contains('\t') || a.contains('\n') || a.contains('\r') {
        return false;
    }
    if b.contains('\t') || b.contains('\n') || b.contains('\r') {
        return false;
    }

    let (smaller, larger) = if a < b { (a, b) } else { (b, a) };
    let sign = if opposite { '-' } else { '+' };
    let key = format!("{smaller}\t{sign}\t{larger}");
    PAIRS.contains(&key)
}

#[cfg(test)]
mod tests {
    use super::related;

    #[test]
    fn manufacturer_producer_synonym() {
        assert!(related("manufacturer", "producer", false));
        assert!(!related("manufacturer", "producer", true));
    }

    #[test]
    fn fatal_deadly_synonym() {
        assert!(related("fatal", "deadly", false));
        assert!(!related("fatal", "deadly", true));
    }

    #[test]
    fn potential_actual_antonym() {
        assert!(related("potential", "actual", true));
        assert!(!related("potential", "actual", false));
    }

    #[test]
    fn retirement_pension_unrelated() {
        assert!(!related("retirement", "pension", false));
        assert!(!related("retirement", "pension", true));
    }

    #[test]
    fn unknown_word() {
        assert!(!related("zzzzunknown", "producer", false));
        assert!(!related("manufacturer", "zzzzunknown", false));
        assert!(!related("zzzzunknown", "producer", true));
    }

    #[test]
    fn reversed_and_case_insensitive() {
        assert!(related("producer", "manufacturer", false));
        assert!(related("Producer", "MANUFACTURER", false));
        assert!(related("DEADLY", "fatal", false));
        assert!(related("Actual", "POTENTIAL", true));
        assert!(!related("Producer", "MANUFACTURER", true));
        assert!(!related("actual", "potential", false));
    }
}
