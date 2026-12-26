//! The student level a teacher states on 新增備課 (#631): the page puts it in the request as one
//! line, and the prompts that write or judge a worksheet are told what the level means.

/// What `levelLine` in `web/src/lib/start.ts` writes right before the level.
const MARKER: &str = "英語程度 CEFR ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cefr {
    A1,
    A2,
    B1,
    B2,
    C1,
    C2,
}

impl Cefr {
    const ALL: [Cefr; 6] = [Cefr::A1, Cefr::A2, Cefr::B1, Cefr::B2, Cefr::C1, Cefr::C2];

    fn code(self) -> &'static str {
        match self {
            Cefr::A1 => "A1",
            Cefr::A2 => "A2",
            Cefr::B1 => "B1",
            Cefr::B2 => "B2",
            Cefr::C1 => "C1",
            Cefr::C2 => "C2",
        }
    }

    fn line(self) -> &'static str {
        match self {
            Cefr::A1 => "A1：只用最基本的常用字和很短的簡單句，一句只說一件事；較難的字附中文。開放題給簡單句型或句子開頭，答案一個詞到一句就夠。",
            Cefr::A2 => "A2：用常見字和簡單句，可以用 and、but、because 連接；較難的字附中文。開放題給句型，答案一到兩句。",
            Cefr::B1 => "B1：以常見字為主，可以用複合句。開放題給關鍵字或句子開頭，答案兩到三句，要說出理由。",
            Cefr::B2 => "B2：可以用較抽象的字和較長的句子。開放題要求說明理由並引用課文，鷹架只給提示。",
            Cefr::C1 => "C1：用字和句型不必簡化。開放題要求推論、比較觀點或評論作者的寫法，鷹架減到最少。",
            Cefr::C2 => "C2：用字和句型不必簡化，可以問語氣、立場和細微的語意差別。開放題要求有條理的完整論述，不必給句型。",
        }
    }
}

/// The level of the page's line. A level merely mentioned in the request is not a stated one.
pub fn stated_level(request: &str) -> Option<Cefr> {
    request.match_indices(MARKER).find_map(|(at, _)| {
        let rest = &request[at + MARKER.len()..];
        Cefr::ALL.into_iter().find(|level| {
            rest.strip_prefix(level.code())
                .is_some_and(|after| !after.starts_with(|c: char| c.is_ascii_alphanumeric()))
        })
    })
}

/// The teacher's request as a prompt gets it: with the guidance for the level it states. What is
/// stored and shown to the teacher stays the request itself.
pub fn for_prompt(request: &str) -> String {
    let request = request.trim();
    let Some(level) = stated_level(request) else {
        return request.to_string();
    };
    format!(
        "{request}\n\n學生的英語程度是 CEFR {}。題目、作答指示、選項、例句和鷹架的英文都照這個程度寫；課文照原文，不要改寫。題數、題型和 Bloom 層次照原本的設定，不因程度增減。有基礎版和進階版時，一般版照這個程度，基礎版多給支持，進階版少給支持。不要在學習單上寫出 CEFR 等級，也不要把它換算成年級或大考詞彙級數。\n{}",
        level.code(),
        level.line()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_three_forms_the_page_writes() {
        for (request, level) in [
            ("學生：高職一，英語程度 CEFR A2。", Some(Cefr::A2)),
            ("學生的英語程度 CEFR C1。\n多一點選擇題", Some(Cefr::C1)),
            ("學生：高職一。", None),
            ("英語程度 CEFR B1", Some(Cefr::B1)),
        ] {
            assert_eq!(stated_level(request), level, "{request}");
        }
    }

    #[test]
    fn a_mention_is_not_a_stated_level() {
        for request in [
            "把 CEFR B2 的字換掉",
            "B1",
            "英語程度 CEFR B12",
            "英語程度 CEFR B1a",
            "英語程度 CEFR D1",
        ] {
            assert_eq!(stated_level(request), None, "{request}");
        }
        // The first stated level wins.
        assert_eq!(
            stated_level("學生的英語程度 CEFR A1。英語程度 CEFR C2。"),
            Some(Cefr::A1)
        );
    }

    #[test]
    fn a_request_without_a_level_is_only_trimmed() {
        assert_eq!(for_prompt("  把 CEFR B2 的字換掉\n"), "把 CEFR B2 的字換掉");
        assert_eq!(for_prompt(" "), "");
    }

    #[test]
    fn each_level_gets_its_own_line() {
        for level in Cefr::ALL {
            let request = format!("學生的英語程度 CEFR {}。", level.code());
            let prompt = for_prompt(&request);
            assert!(prompt.starts_with(&format!(
                "{request}\n\n學生的英語程度是 CEFR {}。",
                level.code()
            )));
            let last = prompt.lines().last().unwrap();
            assert!(last.starts_with(&format!("{}：", level.code())), "{last}");
        }
    }
}
