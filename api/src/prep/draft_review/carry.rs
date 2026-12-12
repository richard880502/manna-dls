//! A check reads one version of the draft; once the teacher edits, the page shows a later
//! version. This moves the check's positions (block letters, lines) onto the version on screen
//! when the response is built. Nothing stored is rewritten.

use super::check::{DraftBlock, Evidence, FixAt, Judgement};
use crate::text::clip_chars;
use crate::worksheet::assemble::letter;

/// Where each block of the first version is in the last one. `versions` are consecutive, the
/// version the check read first and the one on screen last. A step follows the `from` the block
/// was saved with; a block with no trace (removed, or saved before `from` existed) is looked for
/// by identical text in the next version, and is gone when there is none.
fn trace(versions: &[Vec<DraftBlock>]) -> Vec<Option<usize>> {
    (0..versions[0].len())
        .map(|start| {
            let mut at = start;
            for pair in versions.windows(2) {
                let (previous, next) = (&pair[0], &pair[1]);
                at = next
                    .iter()
                    .position(|b| b.from == Some(at))
                    .or_else(|| next.iter().position(|b| b.text == previous[at].text))?;
            }
            Some(at)
        })
        .collect()
}

/// The 1-based line of `block` that reads `quote` the way a check quotes it (trimmed, clipped),
/// preferring `line` itself.
fn find_line(block: &DraftBlock, line: usize, quote: &str) -> Option<usize> {
    let lines: Vec<String> = block
        .text
        .lines()
        .map(|l| clip_chars(l.trim(), 180))
        .collect();
    let at = line
        .checked_sub(1)
        .filter(|i| lines.get(*i).is_some_and(|l| l == quote));
    at.or_else(|| lines.iter().position(|l| l == quote))
        .map(|i| i + 1)
}

fn carry_evidence(evidence: Evidence, to: Option<usize>, shown: &[DraftBlock]) -> Evidence {
    let Some(block) = to.and_then(|j| shown.get(j).map(|b| (j, b))) else {
        return Evidence {
            changed: Some(false),
            gone: Some(true),
            ..evidence
        };
    };
    let (index, block) = block;
    let found = find_line(block, evidence.line, &evidence.quote);
    Evidence {
        block: letter(index),
        line: found.unwrap_or(evidence.line),
        page: block.page,
        changed: Some(found.is_none()),
        gone: None,
        ..evidence
    }
}

/// `items` of a check of `versions[0]`, with every position pointing into the last version.
/// Evidence is marked `changed` (its line was edited) or `gone` (its block was removed); a
/// suggested place in a removed block is dropped.
pub(crate) fn carry(items: Vec<Judgement>, versions: &[Vec<DraftBlock>]) -> Vec<Judgement> {
    let traced = trace(versions);
    let shown = &versions[versions.len() - 1];
    let target = |block: &str| {
        (0..versions[0].len())
            .find(|i| letter(*i) == block)
            .and_then(|i| traced[i])
    };
    items
        .into_iter()
        .map(|item| Judgement {
            evidence: item
                .evidence
                .into_iter()
                .map(|e| {
                    let to = target(&e.block);
                    carry_evidence(e, to, shown)
                })
                .collect(),
            fix_at: item.fix_at.and_then(|fix| {
                target(&fix.block).map(|j| FixAt {
                    block: letter(j),
                    place: fix.place,
                })
            }),
            ..item
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prep::draft_review::check::Place;

    fn block(text: &str, from: Option<usize>) -> DraftBlock {
        DraftBlock {
            text: text.into(),
            page: None,
            from,
        }
    }

    fn evidence(block: &str, line: usize, quote: &str) -> Evidence {
        Evidence {
            block: block.into(),
            line,
            page: None,
            quote: quote.into(),
            changed: None,
            gone: None,
        }
    }

    #[test]
    fn positions_follow_the_blocks_through_two_versions() {
        let v1 = vec![
            block("one\nlines", None),
            block("two", None),
            block("three", None),
        ];
        // Insert a new block first, edit "two", drop "three".
        let v2 = vec![
            block("new", None),
            block("one\nlines", Some(0)),
            block("two!", Some(1)),
        ];
        // Remove the new block again.
        let v3 = vec![block("one\nlines", Some(1)), block("two!", Some(2))];
        let traced = trace(&[v1, v2, v3]);
        assert_eq!(traced, [Some(0), Some(1), None]);
    }

    #[test]
    fn a_block_without_a_trace_is_found_by_identical_text() {
        let v1 = vec![block("a", None), block("b", None)];
        let v2 = vec![block("b", None), block("a", None)];
        assert_eq!(trace(&[v1, v2]), [Some(1), Some(0)]);
    }

    #[test]
    fn evidence_is_moved_flagged_or_dropped() {
        let v1 = vec![block("keep\nsecond line", None), block("gone", None)];
        let v2 = vec![
            block("added", None),
            block("second line\nkeep changed", Some(0)),
        ];
        let item = Judgement {
            id: "1-2".into(),
            rating: crate::prep::selfcheck::Rating::Partial,
            evidence: vec![
                evidence("A", 2, "second line"),
                evidence("A", 1, "keep"),
                evidence("B", 1, "gone"),
            ],
            gap: String::new(),
            fix_at: Some(FixAt {
                block: "B".into(),
                place: Place::In,
            }),
        };
        let carried = carry(vec![item], &[v1, v2]);
        let e = &carried[0].evidence;
        assert_eq!(
            (e[0].block.as_str(), e[0].line, e[0].changed, e[0].gone),
            ("B", 1, Some(false), None)
        );
        assert_eq!(
            (e[1].block.as_str(), e[1].line, e[1].changed),
            ("B", 1, Some(true))
        );
        assert_eq!((e[2].gone, e[2].changed), (Some(true), Some(false)));
        assert!(carried[0].fix_at.is_none());
    }
}
