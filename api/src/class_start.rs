//! 班級特性 is where the students start, not a reason to ask less of them (#635): what every
//! prompt that writes a worksheet or an activity is told about the class.

use crate::text::or_blank;

const UNKNOWN: &str = "（沒有寫班級特性：照一般高中班級設計，不要自行猜測這個班的樣子。）";

const PRINCIPLE: &str = "【班級特性怎麼用】上面的班級特性是學生的起點：從起點安排步驟、分組和語言支持，幫學生往語言目標前進。
可以調整步驟、分組和語言支持；不可降低目標、減少思考，或拿掉聽、說、讀、寫任何一項練習；最後一定要讓學生開口分享。
- 不愛開口：自己想 → 寫下來 → 用句型念給夥伴聽 → 兩人向另一組分享 → 向全班分享。不要改用手勢或免發表。
- 很吵：分配角色、限定時間、每人用到目標句型、最後寫下結論。不要全部改成安靜寫作。
- 程度落差大：問同一件事，調整用字、怎麼開始、怎麼分享。不要給程度弱的學生簡單的題目。";

const GOALS: &str = "【班級特性怎麼用】上面的班級特性是學生的起點，不是降低目標的理由：不可以因此降低目標、減少思考，或避開聽、說、讀、寫任何一項。";

/// The class profile as a prompt that writes gets it: with the principle, or (blank) with the
/// words that keep the model from guessing. What the teacher is shown stays their own words.
pub fn for_prompt(profile: &str) -> String {
    with(profile, PRINCIPLE)
}

/// The same for a prompt that suggests learning objectives: they are not lowered for the class.
pub fn for_goals(profile: &str) -> String {
    with(profile, GOALS)
}

fn with(profile: &str, rule: &str) -> String {
    if profile.trim().is_empty() {
        format!("{}{UNKNOWN}", or_blank(profile))
    } else {
        format!("{}\n\n{rule}", profile.trim())
    }
}

/// Words that take the speaking away from an arrangement.
const SILENCING: [&str; 14] = [
    "不要求發表",
    "不要求公開發表",
    "不要求開口",
    "不必開口",
    "不用開口",
    "不需開口",
    "不必發表",
    "不用發表",
    "不需發表",
    "免發表",
    "無聲",
    "只用手勢",
    "改用手勢",
    "不必說話",
];

/// The words in `text` that would take the speaking away, if any.
pub fn silencing(text: &str) -> Option<&'static str> {
    SILENCING.into_iter().find(|w| text.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_profile_is_not_guessed_about() {
        for blank in ["", "  \n"] {
            for text in [for_prompt(blank), for_goals(blank)] {
                assert!(text.starts_with("（尚未填寫）"), "{text}");
                assert!(text.contains("不要自行猜測"), "{text}");
                assert!(!text.contains("起點"), "{text}");
            }
        }
    }

    #[test]
    fn a_profile_comes_with_the_principle_and_its_examples() {
        let text = for_prompt(" 不愛開口 ");
        assert!(text.starts_with("不愛開口\n\n"), "{text}");
        for part in [
            "起點",
            "不可降低目標",
            "開口分享",
            "- 不愛開口",
            "- 很吵",
            "- 程度落差大",
        ] {
            assert!(text.contains(part), "{part}");
        }
        let goals = for_goals(" 不愛開口 ");
        assert!(goals.starts_with("不愛開口\n\n"), "{goals}");
        assert!(goals.contains("不是降低目標的理由"), "{goals}");
    }

    #[test]
    fn an_arrangement_that_drops_speaking_is_named() {
        assert_eq!(
            silencing("用手指投票，不要求公開發表。"),
            Some("不要求公開發表")
        );
        assert_eq!(silencing("全程無聲完成"), Some("無聲"));
        assert_eq!(silencing("先安靜寫，再念給夥伴聽"), None);
    }
}
