//! One block of a pasted draft often holds several parts (it is cut only at empty lines). Each
//! part becomes a worksheet block of its own, so no part is swallowed by the question before
//! it.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;

use super::{asks, from_text, is_room, letters, numbered, question_starts, regex, FromText};
use crate::worksheet::task_marks::written_marker;
use crate::worksheet::{Block, Item, Level, Origin, MAX_BLOCKS};

/// Markers that number the steps inside a task, not parts.
static STEP_MARK: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)^(?:step|stage|round|station)\b"));

fn opens_part(line: &str) -> bool {
    let line = line.trim();
    written_marker(line) && !STEP_MARK.is_match(line) && !line.contains(['|', '｜'])
}

/// Where the numbering of `lines` starts again at 1: the line the new part begins with, which
/// is its heading when the line before the 「1.」 can be one.
fn restart(lines: &[&str]) -> Option<usize> {
    let &(first, number) = question_starts(lines).first()?;
    let at = (first + 1..lines.len()).find(|&i| {
        !is_room(lines[i])
            && numbered(lines[i])
                .is_some_and(|n| n.style == number.style && n.n == 1 && !n.rest.is_empty())
    })?;
    let before = lines[at - 1].trim();
    let heading = at - 1 > first
        && numbered(before).is_none()
        && !is_room(before)
        && !before.ends_with(['?', '？'])
        && letters(before).first().is_none_or(|l| l.start > 0);
    Some(if heading { at - 1 } else { at })
}

/// The lines of a task cut into its parts.
fn cut<'a, 'b>(lines: &'b [&'a str]) -> Vec<&'b [&'a str]> {
    let mut sections = Vec::new();
    let mut from = 0;
    for i in 1..lines.len() {
        // A heading stays with what follows it.
        let headings_only = || {
            lines[from..i]
                .iter()
                .all(|l| l.trim().is_empty() || opens_part(l) && !asks(l))
        };
        if opens_part(lines[i]) && !headings_only() {
            sections.push(&lines[from..i]);
            from = i;
        }
    }
    sections.push(&lines[from..]);
    let mut parts = Vec::new();
    for mut section in sections {
        while let Some(at) = restart(section) {
            parts.push(&section[..at]);
            section = &section[at..];
        }
        parts.push(section);
    }
    parts
}

fn set(block: &mut Block, found: FromText, levels: &[Level]) {
    block.instructions = found.instructions;
    block.items = found
        .questions
        .into_iter()
        .enumerate()
        .map(|(k, q)| Item {
            id: format!("{}-q{}", block.id, k + 1),
            answer_format: Some(q.format.into()),
            prompt: q.prompt,
            options: q.options,
            levels: levels.to_vec(),
            origin: Origin::Teacher,
            ..Item::default()
        })
        .collect();
}

/// The blocks with the questions written in the teacher's instructions turned into items shown
/// in `levels`, and a block of several parts cut into one block per part: the first keeps the
/// block's id (`b1`), the next ones are `b1-2`, `b1-3` …. The ids depend only on the blocks,
/// and neither the generator (`-i<n>`) nor the editor makes question ids of this shape
/// (`-q<n>`). A block that would take the worksheet past [`MAX_BLOCKS`] stays as it is.
pub fn split(blocks: Vec<Block>, levels: &[Level]) -> Vec<Block> {
    let mut ids: HashSet<String> = blocks.iter().map(|b| b.id.clone()).collect();
    let mut total = blocks.len();
    let mut out = Vec::new();
    for mut block in blocks {
        if block.origin != Origin::Teacher {
            out.push(block);
            continue;
        }
        let text = block.instructions.clone();
        let parts = cut(&text.lines().collect::<Vec<_>>())
            .into_iter()
            .map(|part| part.join("\n"))
            .collect::<Vec<_>>();
        let found: Vec<FromText> = parts.iter().map(|p| from_text(p)).collect();
        let more = parts.len() - 1;
        // Without a question there is nothing to cut for, and a block left whole must not
        // have one part swallowed by the question of another.
        if found.iter().all(|f| f.questions.is_empty()) || total + more > MAX_BLOCKS {
            out.push(block);
            continue;
        }
        total += more;
        let mut found = found.into_iter();
        if let Some(first) = found.next() {
            set(&mut block, first, levels);
        }
        let mut n = 1;
        let mut rest = Vec::new();
        for part in found {
            let id = loop {
                n += 1;
                let id = format!("{}-{n}", block.id);
                if ids.insert(id.clone()) {
                    break id;
                }
            };
            let mut next = Block {
                id,
                enabled: block.enabled,
                origin: Origin::Teacher,
                ..Block::default()
            };
            set(&mut next, part, levels);
            rest.push(next);
        }
        out.push(block);
        out.extend(rest);
    }
    out
}
