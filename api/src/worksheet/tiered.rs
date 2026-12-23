//! What several versions of a worksheet share: the neutral code on a student sheet
//! (「Version A／B／C」; teachers keep 基礎版／一般版／進階版), the 分層說明 and the check that a
//! support line does not say where the answer is (docs/SIOP_DESIGN_RULES.md section 三). The
//! versions themselves are made by [`super::differentiate`]; a 差異化學習單 made before #632
//! keeps its own support per version ([`super::ItemTier`]) and still prints.

use std::sync::LazyLock;

use regex::Regex;

use super::{Level, FMT_ORGANIZER, FMT_PARAGRAPH, FMT_SHORT, FMT_TABLE};

/// The limits of a level's written steps and worked example.
pub const STEP_CHARS: usize = 150;
pub const MIN_STEPS: usize = 2;
pub const MAX_STEPS: usize = 5;
pub const EXAMPLE_CHARS: usize = 300;

// ---------------------------------------------------------------- what a hint may not do (T3)

static LOCATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)
        \b(?:paragraphs?|paras?\.?|lines?|sentences?)\s*\(?\s*(?:\d+|one|two|three|four|five|six|seven|eight|nine|ten)\b
        | \b(?:first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|last|final|next|previous|opening|closing|middle)\s+(?:paragraph|sentence|line)s?\b
        | \[?\bP\d+\b\]?
        | \b(?:look|go\ back|go|refer|turn|check|see|read)\b[^.!?]{0,40}?\b(?:at|to|in)\s+(?:the\s+)?(?:paragraph|text|passage|story|article|line|sentence|reading)\b
        | \bfind\b[^.!?]{0,40}?\bin\s+(?:the\s+)?(?:paragraph|text|passage|story|article|reading)\b
        | 第\s*[0-9一二三四五六七八九十]+\s*[段行句]
        ",
    )
    .expect("valid regex")
});

/// Whether a support line points to where the answer is (「Look at paragraph 2.」): T3 forbids
/// giving the answer's location instead of language support.
pub fn points_to_answer_location(text: &str) -> bool {
    LOCATION.is_match(text)
}

// ---------------------------------------------------------------- answer formats

/// The formats the editor offers on a 差異化學習單 made before #632 (only the open ones);
/// shared with the web through `tests/fixtures/worksheet_rules.json`.
pub const OPEN_FORMATS: [&str; 4] = [FMT_SHORT, FMT_PARAGRAPH, FMT_TABLE, FMT_ORGANIZER];

// ---------------------------------------------------------------- the neutral code (T9)

/// The code a version's student sheet carries: 「A」, 「B」, 「C」 by the version's place in the
/// worksheet's `student_order` (when it lists exactly the worksheet's versions), else among
/// `levels`; `None` when the worksheet has only one version (nothing to tell apart).
pub fn version_code(levels: &[Level], student_order: &[Level], level: Level) -> Option<String> {
    if levels.len() < 2 || !levels.contains(&level) {
        return None;
    }
    let order = if same_versions(levels, student_order) {
        student_order
    } else {
        levels
    };
    order
        .iter()
        .position(|l| *l == level)
        .map(|i| ((b'A' + i as u8) as char).to_string())
}

/// Whether `order` lists each of `levels` exactly once.
fn same_versions(levels: &[Level], order: &[Level]) -> bool {
    order.len() == levels.len()
        && levels
            .iter()
            .all(|l| order.iter().filter(|o| *o == l).count() == 1)
}

/// The students' order for a newly generated 差異化學習單: the one it already has when that still
/// lists its versions (a regenerated worksheet keeps the codes printed before), else a random
/// order (T9: 「A」 must not mean 「the most support」).
pub fn student_order_for(levels: &[Level], existing: &[Level]) -> Vec<Level> {
    if levels.len() < 2 {
        return Vec::new();
    }
    if same_versions(levels, existing) {
        return existing.to_vec();
    }
    use rand::seq::SliceRandom;
    let mut order = levels.to_vec();
    order.shuffle(&mut rand::thread_rng());
    order
}

/// What the student sheet prints: 「Version A」. 「Version」 keeps it apart from the block letters
/// (「A. Find the Facts」, 「Part A · …」).
pub fn student_version_name(code: &str) -> String {
    format!("Version {code}")
}

/// The code in the teacher's words: 「A 版」.
pub fn version_label(code: &str) -> String {
    format!("{code} 版")
}

/// 分層說明 (teacher version only): why the versions differ.
pub const TIERED_REASON: &str =
    "三版的文章、學習目標和思考層次相同，每一題問同一件事；差在題目用字、怎麼開始和怎麼分享。";

/// The same for a worksheet whose versions were made before the 「差異化學習單」 button (#632):
/// their questions are identical and only the support differs.
pub const OLD_TIERED_REASON: &str = "差異化學習單：三個版本的學習目標、題目與 Bloom 分布相同，只差在支持的多寡。基礎版附預填克漏字、字庫或句型框架；一般版附較少的支持（字庫、句型框架或句首）；進階版只附句首或不附支持。答案示例與評分說明分版本寫：基礎版可接受片語，一般版與進階版要寫 1–2 個完整句。學生版只印 A／B／C 版，不印程度名稱。";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_that_give_the_answer_location_are_caught() {
        for bad in [
            "Look at paragraph 2.",
            "Read paragraph two again.",
            "Look at the second paragraph.",
            "The answer is in the last sentence.",
            "Go back to the text and find the word.",
            "See line 4.",
            "Find it in the story.",
            "Check [P3].",
            "看第 2 段。",
        ] {
            assert!(points_to_answer_location(bad), "{bad}");
        }
        for fine in [
            "The neighbors thought that ___.",
            "I think Mrs. Lin was ___ because ___.",
            "First, … Then, …",
            "trust, return, borrow",
            "The writer gives an example to show ___.",
        ] {
            assert!(!points_to_answer_location(fine), "{fine}");
        }
    }

    #[test]
    fn codes_follow_the_versions() {
        let all = Level::ALL.to_vec();
        assert_eq!(version_code(&all, &[], Level::Basic).as_deref(), Some("A"));
        assert_eq!(
            version_code(&all, &[], Level::Advanced).as_deref(),
            Some("C")
        );
        let two = [Level::Standard, Level::Advanced];
        assert_eq!(
            version_code(&two, &[], Level::Standard).as_deref(),
            Some("A")
        );
        assert_eq!(version_code(&[Level::Standard], &[], Level::Standard), None);
        // A stored order decides the letters; one that doesn't list the versions is ignored.
        let order = [Level::Advanced, Level::Basic, Level::Standard];
        assert_eq!(
            version_code(&all, &order, Level::Basic).as_deref(),
            Some("B")
        );
        assert_eq!(
            version_code(&all, &order, Level::Advanced).as_deref(),
            Some("A")
        );
        assert_eq!(
            version_code(&all, &order, Level::Standard).as_deref(),
            Some("C")
        );
        let partial = [Level::Advanced, Level::Basic];
        assert_eq!(
            version_code(&all, &partial, Level::Basic).as_deref(),
            Some("A")
        );
        // A new order lists every version once; an existing one is kept.
        for _ in 0..20 {
            let fresh = student_order_for(&all, &[]);
            assert_eq!(fresh.len(), 3);
            assert!(all.iter().all(|l| fresh.contains(l)));
        }
        assert_eq!(student_order_for(&all, &order), order.to_vec());
        assert!(student_order_for(&[Level::Standard], &[]).is_empty());
        assert_eq!(student_version_name("B"), "Version B");
        assert_eq!(version_label("C"), "C 版");
    }
}
