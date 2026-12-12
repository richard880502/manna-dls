use super::{Block, Serialize};

// ---------------------------------------------------------------- what changed (for the preview)

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemChange {
    pub id: String,
    /// `kept` | `modified` | `new` | `removed` (a removed one is in `before`)
    pub change: &'static str,
}

/// A scaffold, a row of the word table or a Glossary entry the revision changes (the ones it
/// keeps are not listed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtraChange {
    /// `scaffold` | `word` | `gloss`
    pub group: &'static str,
    /// The scaffold's id; the word of a row or an entry (a word is listed once).
    pub id: String,
    /// What the teacher knows it by: the scaffold's kind, or the word.
    pub label: String,
    /// `modified` | `new` | `removed`
    pub change: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Changes {
    pub title: bool,
    pub instructions: bool,
    /// In the order of the revised block, removed questions where they were.
    pub items: Vec<ItemChange>,
    /// The scaffolds, the word table and the Glossary: what is changed, added or removed.
    #[serde(default)]
    pub extras: Vec<ExtraChange>,
}

/// What differs between two lists of things with a key: changed and removed ones (in the old
/// order), then new ones (in the new order).
fn diff_by<T: PartialEq>(
    before: &[T],
    after: &[T],
    key: impl Fn(&T) -> String,
    group: &'static str,
    label: impl Fn(&T) -> String,
) -> Vec<ExtraChange> {
    let mut out = Vec::new();
    for b in before {
        let k = key(b);
        let change = match after.iter().find(|a| key(a) == k) {
            None => "removed",
            Some(a) if a != b => "modified",
            Some(_) => continue,
        };
        out.push(ExtraChange {
            group,
            id: k,
            label: label(b),
            change,
        });
    }
    for a in after {
        let k = key(a);
        if !before.iter().any(|b| key(b) == k) {
            out.push(ExtraChange {
                group,
                id: k,
                label: label(a),
                change: "new",
            });
        }
    }
    out
}

fn extra_changes(before: &Block, after: &Block) -> Vec<ExtraChange> {
    let mut out = diff_by(
        &before.scaffolds,
        &after.scaffolds,
        |s| s.id.clone(),
        "scaffold",
        |s| s.kind.clone(),
    );
    out.extend(diff_by(
        &before.vocabulary,
        &after.vocabulary,
        |v| v.word.trim().to_lowercase(),
        "word",
        |v| v.word.clone(),
    ));
    out.extend(diff_by(
        &before.glosses,
        &after.glosses,
        |g| g.word.trim().to_lowercase(),
        "gloss",
        |g| g.word.clone(),
    ));
    out
}

pub fn changes(before: &Block, after: &Block) -> Changes {
    let pos = |id: &str| before.items.iter().position(|i| i.id == id);
    let mut items: Vec<ItemChange> = after
        .items
        .iter()
        .map(|i| ItemChange {
            id: i.id.clone(),
            change: match before.items.iter().find(|b| b.id == i.id) {
                None => "new",
                Some(b) if b == i => "kept",
                Some(_) => "modified",
            },
        })
        .collect();
    for (r, b) in before.items.iter().enumerate() {
        if after.items.iter().any(|i| i.id == b.id) {
            continue;
        }
        // After the last question that came before it, and the new ones that follow that one.
        let mut at = items
            .iter()
            .rposition(|c| pos(&c.id).is_some_and(|p| p < r))
            .map_or(0, |p| p + 1);
        while items.get(at).is_some_and(|c| c.change == "new") {
            at += 1;
        }
        items.insert(
            at,
            ItemChange {
                id: b.id.clone(),
                change: "removed",
            },
        );
    }
    Changes {
        title: before.title != after.title,
        instructions: before.instructions != after.instructions,
        items,
        extras: extra_changes(before, after),
    }
}
