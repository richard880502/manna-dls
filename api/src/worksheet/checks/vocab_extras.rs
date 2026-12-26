//! 加選活動 of a 單字學習單 (#687): the rules for sorting the words, the mind map and the concept
//! map. `vocab_sheet::evaluate_extras` calls them for the activities chosen.

use serde::Deserialize;
use serde_json::{json, Value};

use super::sheet_text::{english, find_form, flat, has_any_form, same_word, tokens};
use super::vocab_sheet::Branch;
use crate::ai::schema::{b, enum_of, nullable, obj, s_max};

const NAME_CHARS: usize = 40;
const MIN_RELATIONS: usize = 3;
const MAX_RELATIONS: usize = 6;
const SIDE_CHARS: usize = 60;
/// Most words of a whole relation read as a sentence.
const RELATION_WORDS: usize = 12;

/// Linking phrases students know. The model may use another of up to three words; the sheet
/// fills its phrase box from these.
pub const LINKS: [&str; 12] = [
    "causes",
    "leads to",
    "needs",
    "is part of",
    "is a kind of",
    "is an example of",
    "is the opposite of",
    "helps",
    "comes from",
    "depends on",
    "is used for",
    "protects",
];

// ---------------------------------------------------------------- 分類

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawSorted {
    pub word: String,
    pub group: String,
    pub reason: String,
    pub other_group: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawSorting {
    pub groups: Vec<String>,
    pub words: Vec<RawSorted>,
}

/// One word and where it goes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sorted {
    pub word: String,
    /// The place of its group in [`Sorting::groups`].
    pub group: usize,
    /// Another group it can also go into with good reason.
    pub also: Option<usize>,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sorting {
    pub groups: Vec<String>,
    pub words: Vec<Sorted>,
}

/// What a group name says nothing with: a catch-all, or the part of speech of its words.
const EMPTY_NAMES: [&str; 31] = [
    "thing",
    "stuff",
    "other",
    "else",
    "more",
    "rest",
    "word",
    "vocabulary",
    "term",
    "phrase",
    "item",
    "object",
    "idea",
    "concept",
    "topic",
    "group",
    "category",
    "type",
    "kind",
    "general",
    "various",
    "different",
    "miscellaneous",
    "abstract",
    "noun",
    "verb",
    "adjective",
    "adverb",
    "action",
    "describing",
    "quality",
];
/// Words that do not make such a name any clearer (「Things people do」).
const FILLERS: [&str; 30] = [
    "a", "an", "the", "of", "in", "to", "for", "and", "or", "that", "which", "with", "about", "is",
    "are", "be", "can", "do", "have", "use", "make", "we", "you", "they", "i", "our", "your",
    "people", "someone", "some",
];

/// Whether a group name is too general to sort by.
pub fn vague_name(name: &str) -> bool {
    let words = tokens(name);
    let mut told: Vec<&str> = words.iter().map(|(_, _, w)| w.as_str()).collect();
    told.retain(|w| !FILLERS.contains(w));
    !told.is_empty()
        && told
            .iter()
            .all(|w| EMPTY_NAMES.iter().any(|e| same_word(w, e)))
}

pub(super) fn sorting_schema(words: &[&str]) -> Value {
    let entry = obj(vec![
        ("word", enum_of(words)),
        ("group", s_max(NAME_CHARS)),
        ("reason", s_max(120)),
        ("other_group", nullable(s_max(NAME_CHARS))),
    ]);
    obj(vec![
        (
            "groups",
            json!({ "type": "array", "items": s_max(NAME_CHARS), "minItems": 2, "maxItems": 4 }),
        ),
        (
            "words",
            json!({ "type": "array", "items": entry, "minItems": words.len(), "maxItems": words.len() }),
        ),
    ])
}

/// Every word in exactly one of 2 to 4 groups; `None` when that is not what was written.
pub(super) fn check_sorting(
    raw: &RawSorting,
    words: &[String],
    problems: &mut Vec<String>,
) -> Option<Sorting> {
    let mut out = Sorting::default();
    for name in &raw.groups {
        if let Some(name) = english(name, 5).filter(|n| n.chars().count() <= NAME_CHARS) {
            if !out.groups.iter().any(|g| flat(g) == flat(&name)) {
                out.groups.push(name);
            }
        }
    }
    let place = |name: &str| out.groups.iter().position(|g| flat(g) == flat(name));
    for word in words {
        let mut entries = raw
            .words
            .iter()
            .filter(|s| s.word.eq_ignore_ascii_case(word));
        let (Some(s), None) = (entries.next(), entries.next()) else {
            continue;
        };
        let Some(group) = place(&s.group) else {
            continue;
        };
        out.words.push(Sorted {
            word: word.clone(),
            group,
            also: s
                .other_group
                .as_deref()
                .and_then(place)
                .filter(|g| *g != group),
            reason: english(&s.reason, 20).unwrap_or_default(),
        });
    }
    let used = |g: usize| out.words.iter().any(|s| s.group == g);
    if !(2..=4).contains(&raw.groups.len())
        || out.groups.len() != raw.groups.len()
        || out.words.len() != words.len()
        || (words.len() >= out.groups.len() && !(0..out.groups.len()).all(used))
    {
        problems.push(
            "sorting 要有 2 到 4 個不同的英文類別名稱（groups），words 裡每個字剛好一筆，group 照抄其中一個類別，每一類至少一個字。"
                .to_string(),
        );
        return None;
    }
    for name in out.groups.iter().filter(|g| vague_name(g)) {
        problems.push(format!(
            "sorting 的類別「{name}」太籠統，學生看不出哪些字該放進去；請換成說得出意思或主題的名稱，不要用 Things、Other、Words 或詞性。"
        ));
    }
    let both = out.words.iter().filter(|s| s.also.is_some()).count();
    if both * 2 > words.len() {
        problems.push(
            "sorting 有一半以上的字放進兩類都說得通，類別分得不夠清楚；請換一組每個字只屬於一類的類別。"
                .to_string(),
        );
    }
    Some(out)
}

// ---------------------------------------------------------------- 心智圖

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawBranch {
    pub label: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawMindMap {
    pub branches: Vec<RawBranch>,
}

/// What both maps are asked first: whether the words have a topic in common, and which.
pub(super) fn topic_schema() -> [(&'static str, Value); 2] {
    [("shares_topic", b()), ("topic", s_max(60))]
}

/// `branches` may be empty: words without a common topic have none.
pub(super) fn mind_map_schema() -> Value {
    let branch = obj(vec![
        ("label", s_max(NAME_CHARS)),
        (
            "items",
            json!({ "type": "array", "items": s_max(60), "minItems": 1, "maxItems": 3 }),
        ),
    ]);
    obj(vec![(
        "branches",
        json!({ "type": "array", "items": branch, "maxItems": 5 }),
    )])
}

pub(super) fn check_mind_map(
    raw: &RawMindMap,
    topic: &str,
    problems: &mut Vec<String>,
) -> Option<(String, Vec<Branch>)> {
    let branches: Vec<Branch> = raw
        .branches
        .iter()
        .filter_map(|b| {
            let label = english(&b.label, 5)?;
            let items: Vec<String> = b
                .items
                .iter()
                .filter_map(|i| english(i, 8))
                .take(3)
                .collect();
            (!items.is_empty()).then_some((label, items))
        })
        .take(5)
        .collect();
    match english(topic, 8) {
        Some(center) if branches.len() >= 3 => Some((center, branches)),
        _ => {
            problems.push(
                "mind_map 要有英文的 topic（中心詞）和 3 到 5 個分支，每個分支 1 到 3 個字或短語。"
                    .to_string(),
            );
            None
        }
    }
}

// ---------------------------------------------------------------- 概念圖

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawRelation {
    pub from: String,
    pub link: String,
    pub to: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawRelations {
    pub relations: Vec<RawRelation>,
}

/// 「retirement needs financial planning」
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Relation {
    pub from: String,
    pub link: String,
    pub to: String,
}

impl Relation {
    /// The relation as students read it aloud.
    pub fn sentence(&self) -> String {
        let line = format!("{} {} {}.", self.from, self.link, self.to);
        let mut rest = line.chars();
        let first = rest.next().map(|c| c.to_ascii_uppercase());
        first.into_iter().chain(rest).collect()
    }
}

/// The relations of the concept map, those from the same idea together.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RelationMap {
    pub topic: String,
    pub relations: Vec<Relation>,
}

/// `relations` may be empty, as the branches of a mind map.
pub(super) fn relation_schema() -> Value {
    let relation = obj(vec![
        ("from", s_max(NAME_CHARS)),
        ("link", s_max(NAME_CHARS)),
        ("to", s_max(SIDE_CHARS)),
    ]);
    obj(vec![(
        "relations",
        json!({ "type": "array", "items": relation, "maxItems": MAX_RELATIONS }),
    )])
}

/// Whether `side` is one of the words taught, in any form, with or without an article.
fn taught_word<'a>(side: &str, words: &'a [String]) -> Option<&'a String> {
    let bare = tokens(side);
    let from = usize::from(
        bare.first()
            .is_some_and(|(_, _, t)| matches!(t.as_str(), "a" | "an" | "the")),
    );
    words
        .iter()
        .find(|w| find_form(side, w).is_some() && bare.len() - from == w.split_whitespace().count())
}

/// The relation, or what is wrong with it.
fn check_relation(raw: &RawRelation, words: &[String]) -> Result<Relation, &'static str> {
    let end = |s: String| s.trim_end_matches(['.', ',', ';', '!', '?']).to_string();
    let side = |s: &str, most: usize| english(s, most).map(end).filter(|s| !s.is_empty());
    let (Some(from), Some(to)) = (side(&raw.from, 4), side(&raw.to, 6)) else {
        return Err("from 最多 4 個英文字，to 最多 6 個英文字");
    };
    let link = side(&raw.link, 4)
        .map(|l| l.to_lowercase())
        .filter(|l| LINKS.contains(&l.as_str()) || l.split_whitespace().count() <= 3)
        .ok_or("link 要是 1 到 3 個英文字的連接詞，例如 causes、leads to、is part of")?;
    let (left, right) = (taught_word(&from, words), taught_word(&to, words));
    if left.is_none() && right.is_none() {
        return Err("from 或 to 要有一邊就是要教的字");
    }
    if left.is_some() && left == right || flat(&from) == flat(&to) {
        return Err("from 和 to 不可以是同一個字");
    }
    if has_any_form(&link, words) {
        return Err("link 不可以用要教的字");
    }
    // A second taught word in a box would give its place on the map away.
    let taught_in = |s: &str| words.iter().filter(|w| find_form(s, w).is_some()).count();
    if taught_in(&from) > 1 || taught_in(&to) > 1 {
        return Err("一個框裡最多一個要教的字");
    }
    let relation = Relation { from, link, to };
    if relation.sentence().split_whitespace().count() > RELATION_WORDS {
        return Err("from、link、to 連起來要是一句短句，最多 12 個字");
    }
    Ok(relation)
}

/// Three to six good relations; the ones that break a rule are left out, and only said when
/// too few are left.
pub(super) fn check_relations(
    raw: &RawRelations,
    topic: &str,
    words: &[String],
    problems: &mut Vec<String>,
) -> Option<RelationMap> {
    let mut good: Vec<Relation> = Vec::new();
    let mut wrong: Vec<String> = Vec::new();
    for r in &raw.relations {
        match check_relation(r, words) {
            Ok(new) => {
                let pair = |r: &Relation| (flat(&r.from), flat(&r.to));
                let (from, to) = pair(&new);
                let told = good
                    .iter()
                    .map(pair)
                    .any(|(f, t)| (f == from && t == to) || (f == to && t == from));
                if told {
                    wrong.push(format!("「{}」和另一條連的是同樣兩個字", new.sentence()));
                } else {
                    good.push(new);
                }
            }
            Err(why) => wrong.push(format!("「{} {} {}」：{why}", r.from, r.link, r.to)),
        }
    }
    good.truncate(MAX_RELATIONS);
    if good.len() < MIN_RELATIONS {
        wrong.dedup();
        problems.push(format!(
            "concept_map 要有 {MIN_RELATIONS} 到 {MAX_RELATIONS} 條可以用的關係，現在只有 {} 條。{}",
            good.len(),
            wrong.join("；")
        ));
        return None;
    }
    // Relations from the same idea share its box, so they follow each other.
    let mut relations: Vec<Relation> = Vec::new();
    for r in &good {
        if relations.iter().any(|k| flat(&k.from) == flat(&r.from)) {
            continue;
        }
        relations.extend(
            good.iter()
                .filter(|o| flat(&o.from) == flat(&r.from))
                .cloned(),
        );
    }
    Some(RelationMap {
        topic: english(topic, 8).unwrap_or_default(),
        relations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn a_name_that_says_nothing_is_vague() {
        for name in [
            "Things",
            "Other",
            "Other words",
            "Things people do",
            "Action words",
            "Nouns",
            "Verbs",
            "Describing words",
            "Ideas and concepts",
        ] {
            assert!(vague_name(name), "{name}");
        }
        for name in [
            "People",
            "Money",
            "Things at home",
            "Good for the body",
            "Bad",
            "Ways to save water",
            "Feelings",
        ] {
            assert!(!vague_name(name), "{name}");
        }
    }

    fn sorting(groups: &[&str], words: &[(&str, &str, Option<&str>)]) -> RawSorting {
        RawSorting {
            groups: list(groups),
            words: words
                .iter()
                .map(|(word, group, other)| RawSorted {
                    word: word.to_string(),
                    group: group.to_string(),
                    reason: "It costs a lot.".into(),
                    other_group: other.map(str::to_string),
                })
                .collect(),
        }
    }

    #[test]
    fn a_word_that_fits_two_groups_keeps_both() {
        let words = list(&["pension", "nurse", "clinic"]);
        let raw = sorting(
            &["Money", "Health"],
            &[
                ("pension", "Money", None),
                ("nurse", "health", Some("Money")),
                ("clinic", "Health", Some("Health")),
            ],
        );
        let mut problems = Vec::new();
        let got = check_sorting(&raw, &words, &mut problems).unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        let places: Vec<_> = got.words.iter().map(|s| (s.group, s.also)).collect();
        assert_eq!(places, [(0, None), (1, Some(0)), (1, None)]);
        assert_eq!(got.words[0].reason, "It costs a lot.");
    }

    #[test]
    fn vague_or_unclear_groups_are_asked_again_but_still_usable() {
        let words = list(&["pension", "nurse"]);
        let mut problems = Vec::new();
        let raw = sorting(
            &["Things", "Health"],
            &[
                ("pension", "Things", Some("Health")),
                ("nurse", "Health", Some("Things")),
            ],
        );
        assert!(check_sorting(&raw, &words, &mut problems).is_some());
        assert_eq!(problems.len(), 2, "{problems:?}");
        // A word missing, twice or in no group, or an empty group: nothing to use.
        for raw in [
            sorting(&["Money", "Health"], &[("pension", "Money", None)]),
            sorting(
                &["Money", "Health"],
                &[("pension", "Money", None), ("nurse", "People", None)],
            ),
            sorting(
                &["Money", "Health"],
                &[("pension", "Money", None), ("nurse", "Money", None)],
            ),
            sorting(
                &["Money", "Health"],
                &[
                    ("pension", "Money", None),
                    ("nurse", "Health", None),
                    ("nurse", "Money", None),
                ],
            ),
        ] {
            assert_eq!(check_sorting(&raw, &words, &mut Vec::new()), None);
        }
    }

    fn relations(list: &[(&str, &str, &str)]) -> RawRelations {
        RawRelations {
            relations: list
                .iter()
                .map(|(from, link, to)| RawRelation {
                    from: from.to_string(),
                    link: link.to_string(),
                    to: to.to_string(),
                })
                .collect(),
        }
    }

    #[test]
    fn relations_from_one_word_stand_together() {
        let words = list(&["retirement", "pension", "stress"]);
        let raw = relations(&[
            ("retirement", "needs", "financial planning."),
            ("a pension", "is part of", "retirement"),
            ("Retirement", "Leads to", "more free time"),
            ("retirement", "is", "a pension"),
        ]);
        let mut problems = Vec::new();
        let map = check_relations(&raw, "Life after work", &words, &mut problems).unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(map.topic, "Life after work");
        let told: Vec<String> = map.relations.iter().map(Relation::sentence).collect();
        // The last one joins the same two words as the second.
        assert_eq!(
            told,
            [
                "Retirement needs financial planning.",
                "Retirement leads to more free time.",
                "A pension is part of retirement.",
            ]
        );
    }

    #[test]
    fn relations_that_break_a_rule_do_not_count() {
        let words = list(&["retirement", "pension", "give up"]);
        for bad in [
            ("old people", "need", "help"),
            ("retirement", "is something that needs", "a plan"),
            ("retirement", "is", "retirement"),
            ("retirement", "needs", "退休金"),
            ("retirement", "pensions", "old people"),
            ("retirement", "is like", "to give up a pension"),
            ("retirement", "", "a plan"),
        ] {
            let mut problems = Vec::new();
            let raw = relations(&[
                bad,
                ("pension", "comes from", "a job"),
                ("give up", "is the opposite of", "keep trying"),
            ]);
            assert_eq!(check_relations(&raw, "", &words, &mut problems), None);
            assert_eq!(problems.len(), 1, "{bad:?}");
            assert!(problems[0].contains("只有 2 條"), "{problems:?}");
        }
    }
}
