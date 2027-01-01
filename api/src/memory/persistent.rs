//! Whether something the teacher typed may state a lasting habit ([`looks_persistent`]): the
//! deterministic filter in front of [`super::detect`]. It reads how the sentence is put, not
//! what it is about. A hit is only worth a question to the model, which still refuses a request
//! for this one worksheet; a miss means the teacher is never asked.
//!
//! Three strengths, because teachers use the same words for a habit and for the worksheet at hand:
//! - [`LASTING`] (以後、每次、不要再) counts whatever stands next to it;
//! - [`HABITUAL`] (我通常、我的學生比較…) says what the teacher does in general, unless the same
//!   clause is about one thing at hand (這份、第 2 題);
//! - [`BROAD`] (都要、固定) counts only when nothing in the sentence is about one thing at hand.
//!
//! The example sentences next to this file (`persistent_examples.tsv`) say how well it does.
use std::sync::LazyLock;

use regex::Regex;

/// Phrases that signal a lasting preference (lowercase; the text is lowercased first).
const MARKERS: &[&str] = &[
    // 中文
    "之後",
    "以後",
    "往後",
    "日後",
    "從現在起",
    "從現在開始",
    "從今以後",
    "每次",
    "每份",
    "每一份",
    "每個學習單",
    "都要",
    "一律",
    "固定",
    "總是",
    "永遠",
    "一直",
    "我習慣",
    "我喜歡",
    "我偏好",
    "我通常",
    "我的學生都",
    "我的學生總是",
    "不要再",
    "別再",
    "再也不要",
    "不要總是",
    // English
    "from now on",
    "going forward",
    "in the future",
    "every time",
    "each time",
    "whenever",
    "always",
    "never",
    "i prefer",
    "i like",
    "i usually",
    "i always",
    "don't ever",
    "do not ever",
    "stop using",
    "no longer",
];

/// Whether the text may state a lasting preference and is worth asking the model about. A miss
/// costs nothing; a hit still has to pass the model (a one-time request is `persistent=false`).
pub fn legacy(text: &str) -> bool {
    let text = text.trim();
    if text.chars().count() < 4 {
        return false;
    }
    let lower = text.to_lowercase();
    MARKERS.iter().any(|m| lower.contains(m))
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid pattern")
}

/// Words quoted or named as material (「我習慣」 as the phrase to practise) are not the teacher's.
static QUOTED: LazyLock<Regex> = LazyLock::new(|| re(r#"「[^」]*」|『[^』]*』|“[^”]*”|"[^"]*""#));

static LASTING: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"往後|日後|今後|從現在(起|開始)|從今(以後|天起)|從今往後",
        r"|每次|每一次|每回|每份|每一份|每個學習單|每當|凡是|一律",
        r"|不要再|別再|再也不要|不要總是",
        // asked in so many words
        r"|幫我記|(請|要|你)記(住|得|下)我|記住(我|這點|這件事)",
        r"|from now on|going forward|in the future|every time|each time|whenever",
        r"|don't ever|do not ever|stop using|no longer|as a rule|by default",
        r"|(remember|keep in mind) that (i|my)\b",
    ))
});

/// 之後 and 以後 mean "from now on", or only "after that" (讀完之後、暖身之後接…).
static LATER: LazyLock<Regex> = LazyLock::new(|| re(r"之後|以後"));
static STEP_BEFORE: LazyLock<Regex> =
    LazyLock::new(|| re(r"讀|看|聽|寫|做|作答|練習|討論|活動|暖身|介紹|結束|上課|下課|放學|考"));
static STEP_NEXT: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(再|接|進行|才|的(活動|課|練習|討論|複習))"));
static RULE_NEXT: LazyLock<Regex> = LazyLock::new(|| re(r"^(也|請|就)?(都|一律|不要|別|每)"));

static HABITUAL: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"總是|永遠|通常|平常|平時|一向|向來|從來|慣例|原則上|基本上|大部分時候|多半",
        // what the teacher does, likes and avoids
        r"|我.{0,8}習慣(先|用|把|是|不|在|讓|給|出|放|從|會|都|每)",
        r"|我的?習慣|我.{0,8}有個習慣|習慣上|我的(風格|做法|原則|作風)",
        r"|我.{0,6}(喜歡|偏好|偏愛|討厭|不愛|受不了|堅持|盡量|傾向|頂多|最多)",
        r"|我.{0,6}(一般|固定|很少|常常|經常|常)",
        r"|我(從|都)?不(太|大|常|會)?(出|用|放|給|考|教|寫|印)",
        r"|我.{0,8}都(會|是|用|先|不|讓|請|給|放|把|希望|要|從|只|有)",
        r"|我(上課|出題|備課|教|帶).{0,8}會",
        // all of the teacher's work, whatever the lesson
        r"|(所有|全部|任何)的?學習單|每(一)?(課|單元|個單元|堂課|節課|週|學期|張學習單)",
        r"|(不管|無論|不論)(是|哪|什麼|教)|只要(是|有|遇到|教到|出)",
        // what the teacher's students are like
        r"|(我的|我們班的?|我們|我班上?的?)學生.{0,6}",
        r"(比較|普遍|大多|大部分|容易|常|總|怕|不太|不會|不喜歡|喜歡|程度|都|需要|很)",
        r"|我(教|帶)的.{0,8}(是|都|大多|大部分|普遍|比較)",
        r"|學生(普遍|大多|程度)",
    ))
});

/// English words count in an English sentence only: in a Chinese one they are being taught.
static HABITUAL_ENGLISH: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"\b(always|never)\b|\bi (really |just |also )?(prefer|like|usually|normally|typically|generally",
        r"|often|rarely|seldom|avoid|hate|dislike|tend to|don't (like|use|want))\b",
        r"|\b(all|most) (of )?my (worksheets|lessons|classes|tests|quizzes|handouts)\b",
        r"|\bmy (students|classes|kids|learners) (\w+ )?(always|usually|often|tend|struggle|need",
        r"|are|get|can't|don't|have|prefer|like|find|hate)\b",
    ))
});

static BROAD: LazyLock<Regex> = LazyLock::new(|| re(r"都要|一直|固定([^搭片句詞用]|用[^法語]|$)"));

/// About one thing at hand. 這樣、這種、這學期、這班 and 這是我的… are not.
static AT_HAND: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"這([^樣種類學班個是點]|個[^班]|$)|本(次|課|單元)|此次|今天|明天|後天|下週|下周|待會|等一下",
        r"|剛剛|剛才|上面|下面|目前|上一?(版|題|份)|那(份|題|張|篇|區|段|一)",
        r"|第 ?[0-9一二三四五六七八九十兩]",
        r"|\b(this|these|today|tomorrow|tonight|here|for now|that one|it better)\b",
        r"|\bthe (first|second|third|last|new) |\b(question|part|section|item) \d",
    ))
});
/// Changing what is already there: with a broad word only, that is this worksheet.
static EDIT: LazyLock<Regex> = LazyLock::new(|| re(r"改成|改為|換成|換掉|重做|重出"));

fn has_cjk(text: &str) -> bool {
    text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

/// 之後／以後 as "from now on".
fn from_now_on(clause: &str) -> bool {
    LATER.find_iter(clause).any(|m| {
        let (before, next) = (clause[..m.start()].trim(), clause[m.end()..].trim());
        let finished = before.ends_with(['完', '了', '過']);
        !STEP_NEXT.is_match(next)
            && !finished
            && (RULE_NEXT.is_match(next) || !STEP_BEFORE.is_match(before))
    })
}

/// Whether the text may state a lasting preference and is worth asking the model about.
pub fn looks_persistent(text: &str) -> bool {
    let text = text.trim();
    if text.chars().count() < 4 {
        return false;
    }
    let lower = text.to_lowercase().replace('’', "'");
    let own = QUOTED.replace_all(&lower, "…");
    own.split(['。', '！', '？', '!', '?', ';', '；', '\n'])
        .any(|sentence| {
            let english = !has_cjk(sentence);
            let broad = !AT_HAND.is_match(sentence) && !EDIT.is_match(sentence);
            sentence.split(['，', ',', '、', '：', ':']).any(|clause| {
                let habitual =
                    HABITUAL.is_match(clause) || (english && HABITUAL_ENGLISH.is_match(clause));
                LASTING.is_match(clause)
                    || from_now_on(clause)
                    || (habitual && !AT_HAND.is_match(clause))
                    || (broad && BROAD.is_match(clause))
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLES: &str = include_str!("persistent_examples.tsv");

    // Frozen comparison for #721. Old markers always pass the exclusion filter.
    #[test]
    fn blind2_prefilter_comparison() {
        let mut counts = [[0; 2]; 3];
        for line in EXAMPLES.lines().filter(|l| l.starts_with("blind2\t")) {
            let (_, rest) = line.split_once('\t').unwrap();
            let (label, text) = rest.split_once('\t').unwrap();
            let old = legacy(text);
            let exclusion = old
                || (!AT_HAND.is_match(&text.to_lowercase())
                    && !EDIT.is_match(text)
                    && !text.contains("拿掉")
                    && !text.contains(['?', '？'])
                    && !text.ends_with('嗎'));
            for (count, hit) in counts
                .iter_mut()
                .zip([old, looks_persistent(text), exclusion])
            {
                count[usize::from(label == "one_off")] += i32::from(hit);
            }
        }
        assert_eq!(counts, [[17, 7], [36, 4], [37, 15]]);
    }

    /// The sentences of one set the filter gets wrong: lasting ones missed, one-off ones hit.
    fn wrong(set: &str) -> (Vec<&'static str>, Vec<&'static str>) {
        let (mut missed, mut hit, mut lasting, mut one_off) = (vec![], vec![], 0, 0);
        for line in EXAMPLES.lines().filter(|l| !l.starts_with('#')) {
            let columns: Vec<&str> = line.split('\t').collect();
            let [of, label, text] = columns[..] else {
                panic!("three columns: {line}");
            };
            if of != set {
                continue;
            }
            match label {
                "lasting" => {
                    lasting += 1;
                    if !looks_persistent(text) {
                        missed.push(text);
                    }
                }
                "one_off" => {
                    one_off += 1;
                    if looks_persistent(text) {
                        hit.push(text);
                    }
                }
                _ => panic!("unknown label: {line}"),
            }
        }
        assert!(lasting >= 30 && one_off >= 30, "{set} is too small");
        (missed, hit)
    }

    /// The limits are what the rules reached when they were written: a change may not do worse.
    #[test]
    fn the_examples_are_told_apart_at_least_as_well_as_before() {
        for (set, max_missed, max_hit) in [("own", 0, 1), ("blind1", 5, 1), ("blind2", 4, 4)] {
            let (missed, hit) = wrong(set);
            assert!(missed.len() <= max_missed, "{set} missed: {missed:#?}");
            assert!(hit.len() <= max_hit, "{set} wrongly hit: {hit:#?}");
        }
    }

    #[test]
    fn what_was_noticed_before_is_still_noticed() {
        for hit in [
            "之後選擇題都用三個選項",
            "以後每份學習單都附反思問題",
            "我習慣題目先放短文",
            "從現在起題幹不要用 Which of the following",
            "不要再出填充題了",
            "From now on use three options",
            "I always want a vocabulary box",
            "Every time, add a warm-up question",
            "我的學生都不太會讀長句，題目要短",
        ] {
            assert!(looks_persistent(hit), "{hit}");
        }
        for miss in [
            "這次改成三題",
            "第 2 題太難，換簡單一點",
            "把第一區的題目改成配對題",
            "請幫我設計一份閱讀學習單",
            "Make question 2 easier",
            "好",
            "",
        ] {
            assert!(!looks_persistent(miss), "{miss}");
        }
    }

    #[test]
    fn a_habit_next_to_a_request_for_this_worksheet_is_still_noticed() {
        assert!(looks_persistent("這份先出三題，我平常是出五題"));
        assert!(looks_persistent("這份的選項太多了。以後都三個就好"));
        assert!(!looks_persistent("這份的選項太多了，都要三個"));
    }

    #[test]
    fn after_a_step_is_not_from_now_on() {
        assert!(looks_persistent("段考之後都不要出聽力"));
        assert!(!looks_persistent("讀完文章之後出三題"));
        assert!(!looks_persistent("先看影片，之後再做配對"));
    }
}
