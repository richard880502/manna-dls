//! A numbered list of what to do (「1. Read the story again. 2. Underline the key words.」) is
//! not a list of questions.

use std::sync::LazyLock;

use regex::Regex;

use super::{has_blank, regex};

/// Words before the verb that change nothing: 「Then」, 「In pairs,」, 「請」.
static LEAD: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)^(?:(?:(?:first|then|next|now|finally|last|please)\b[,，]?|(?:in\s+(?:pairs|groups)|with\s+(?:a|your)\s+partner)[,，]|請|再|然後|最後)[\s　]*)+",
    )
});
/// Verbs that only tell students how to work. 「Find the main idea.」 is a question, so 「find」 and
/// 「choose」 are not here.
static PROCEDURE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)^(?:(?:read|reread|listen|look|underline|circle|highlight|open|work|share|tell|talk|check|think|take\s+turns)\b|讀|聽|看|圈|畫線|分享|和同學)",
    )
});
/// Other verbs a step may start with.
static IMPERATIVE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)^(?:(?:find|choose|write|explain|describe|compare|list|discuss|summari[sz]e|retell|draw|answer|complete|match|say|ask|make|use|fill|put|copy|cut|paste|colou?r|count|mark|number|practi[cs]e|show|present|turn|repeat|point|collect|hand|swap|exchange|pick|select|order|sort|act)\b|找|寫|說|畫|回答|完成|討論|比較|解釋|描述|列|填|勾|想|選)",
    )
});

/// Whether the numbered lines are the steps of one task: each starts with an imperative, at
/// least one with a verb of procedure, and none asks a question or has a blank.
pub(super) fn are_steps(lines: &[&str]) -> bool {
    let mut procedure = false;
    lines.iter().all(|line| {
        let line = line.trim();
        let line = LEAD.find(line).map_or(line, |m| &line[m.end()..]);
        let step = PROCEDURE.is_match(line);
        procedure |= step;
        (step || IMPERATIVE.is_match(line)) && !line.contains(['?', '？']) && !has_blank(line)
    }) && procedure
}
