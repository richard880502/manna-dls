use super::*;

// ---------------------------------------------------------------- expansion into blocks

/// One block to generate: a section, and the paragraph it covers when it is repeated per
/// paragraph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Index into `sections`.
    pub section: usize,
    /// 1-based paragraph number of the new material.
    pub paragraph: Option<usize>,
    /// A per-paragraph section generated once over the whole text (the cap was reached).
    pub collapsed: bool,
}

/// Each section becomes one block; a per-paragraph section one block per paragraph. The total
/// stays within [`MAX_BLOCKS`]: a per-paragraph section whose expansion would go over it is
/// generated once over the whole text instead, and a notice says why.
pub fn plan_blocks(t: &WsTemplate, paragraphs: usize) -> (Vec<Target>, Vec<String>) {
    let mut total = t.sections.len();
    let mut expand: Vec<bool> = Vec::new();
    let mut notices: Vec<String> = Vec::new();
    for s in &t.sections {
        if !s.per_paragraph || paragraphs == 0 {
            expand.push(false);
            continue;
        }
        let extra = paragraphs - 1;
        if total + extra <= MAX_BLOCKS {
            total += extra;
            expand.push(true);
        } else {
            expand.push(false);
            notices.push(format!(
                "「{}」在版型裡是每段各做一次，但這篇教材有 {paragraphs} 段，全部展開會超過 {MAX_BLOCKS} 個區塊，所以這一區改成對全文做一次。",
                clip_chars(&s.title_pattern, 60)
            ));
        }
    }
    let mut targets = Vec::new();
    for (i, s) in t.sections.iter().enumerate() {
        if expand[i] {
            targets.extend((1..=paragraphs).map(|p| Target {
                section: i,
                paragraph: Some(p),
                collapsed: false,
            }));
        } else {
            targets.push(Target {
                section: i,
                paragraph: None,
                collapsed: s.per_paragraph,
            });
        }
    }
    (targets, notices)
}

/// The worksheet's own title line (「[單元名稱] Vocabulary Worksheet」) sometimes comes back as the
/// first section, although the prompt says it is not one; generating it gives a block like
/// 「write your name here」. A first section that looks like a worksheet title is dropped (when
/// others remain) and the ids are renumbered.
pub(super) fn drop_header_section(mut sections: Vec<WsTemplateSection>) -> Vec<WsTemplateSection> {
    static HEADER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)(worksheet|handout|學習單|講義|提問單)\s*$").expect("valid regex")
    });
    static ACTIVITY: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\b(task|part|step|activity|exercise)\b|任務|活動|練習")
            .expect("valid regex")
    });
    let looks_like_header = sections.first().is_some_and(|s| {
        let t = s.title_pattern.trim();
        HEADER.is_match(t) && !ACTIVITY.is_match(t)
    });
    if looks_like_header && sections.len() > 1 {
        sections.remove(0);
        for (i, s) in sections.iter_mut().enumerate() {
            s.id = format!("s{}", i + 1);
        }
    }
    sections
}

/// A block title for a paragraph, always in one form: 「Paragraph n: …」 (「第 n 段：…」 for a
/// Chinese template). The model numbers paragraphs in many ways (`[n]`, `[2]`, `2 `, `Para 2`,
/// `Paragraph 2`, `第 2 段`), so any leading number or paragraph label is removed before the
/// canonical prefix is added.
pub fn title_for(title: &str, paragraph: Option<usize>, instruction_language: &str) -> String {
    let title = title.trim();
    let Some(n) = paragraph else {
        return title.to_string();
    };
    static LEADING: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)^\s*(?:(?:paragraphs?|para\.?|p\.?)\s*(?:\[\s*(?:n|\d+)\s*\]|\d+)|第\s*(?:\[\s*(?:n|\d+)\s*\]|\d+)\s*段|\[\s*(?:n|\d+)\s*\]|\(\s*\d+\s*\)|\d+)\s*[:：.\-–)]?\s*",
        )
        .expect("valid regex")
    });
    let mut rest = title.to_string();
    // Strip repeated labels such as "[2] Paragraph 2:".
    for _ in 0..3 {
        let stripped = LEADING.replace(&rest, "").to_string();
        if stripped == rest {
            break;
        }
        rest = stripped;
    }
    static TRAILING: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)\s*[(（]\s*(?:(?:paragraphs?|para\.?|p\.?)\s*(?:\[\s*(?:n|\d+)\s*\]|\d+)|第\s*(?:\[\s*(?:n|\d+)\s*\]|\d+)\s*段)\s*[)）]\s*$",
        )
        .expect("valid regex")
    });
    let rest = TRAILING.replace(&rest, "").to_string();
    let rest = rest.replace("[n]", &n.to_string());
    let rest = rest.trim_matches(|c: char| c.is_whitespace() || ":：-–.".contains(c));
    let prefix = if instruction_language == "中文" {
        format!("第 {n} 段")
    } else {
        format!("Paragraph {n}")
    };
    if rest.is_empty() {
        prefix
    } else if instruction_language == "中文" {
        format!("{prefix}：{rest}")
    } else {
        format!("{prefix}: {rest}")
    }
}
