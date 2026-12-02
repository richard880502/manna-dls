//! Keyword search shared by every list with a search box (docs/SEARCH.md). One set of rules,
//! so a teacher's words find the same things in the library, the community and the knowledge
//! base, and the server and the browser agree on what matched (`web/src/lib/search.ts`).
//!
//! * **Terms**: the text is split at spaces (half- or full-width) and 、，,；; into at most
//!   [`MAX_TERMS`] distinct terms, lowercased. A row matches when **every** term occurs in at
//!   least one of the searched fields; different terms may occur in different fields.
//! * **How a term occurs**: an ASCII term with a letter (`ai`, `climate`, `e-mail`) is an
//!   English word and must stand as a whole word, optionally followed by `s` or `es` (`ai`
//!   finds 「AI」 and 「AI-powered」 but not 「daily」). Every other term — Chinese, numbers,
//!   codes, mixed — occurs anywhere as a substring (`115` finds 「115學測」).
//! * **Relevance**: each field has a weight; a term scores the weight of the heaviest field it
//!   occurs in, and a row's score is the sum over the terms. Lists order by it (then their own
//!   order) while a search is active.
//! * **Why it matched**: [`Query::hits`] tells which short fields a term occurs in, and when
//!   they do not hold every term, [`Query::push_snippet`] cuts the passage of the full text
//!   around the first missing one, so a card can say why it is there.
//! * **Semantic ranking**: lists that also have embeddings merge the keyword ranking with a
//!   vector ranking by [`fuse`] (docs/SEARCH.md「語意搜尋」).

use std::collections::HashMap;
use std::hash::Hash;

use serde::Serialize;
use sqlx::{Postgres, QueryBuilder};

/// A longer search text is cut here.
pub const MAX_QUERY_CHARS: usize = 200;
/// Terms after this many are ignored.
pub const MAX_TERMS: usize = 8;
/// Characters of a snippet before the hit.
pub const SNIPPET_BEFORE: i32 = 30;
/// Characters of a snippet in all.
pub const SNIPPET_CHARS: i32 = 110;

/// Characters that separate terms besides whitespace.
const SEPARATORS: [char; 6] = ['、', '，', ',', '；', ';', '。'];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Term {
    /// An English word, matched as a whole word (plural `s`/`es` allowed).
    Word(String),
    /// Anything else, matched as a substring.
    Text(String),
}

impl Term {
    fn new(lowered: String) -> Self {
        if lowered.is_ascii() && lowered.chars().any(|c| c.is_ascii_alphabetic()) {
            Self::Word(lowered)
        } else {
            Self::Text(lowered)
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Word(s) | Self::Text(s) => s,
        }
    }

    /// The Postgres regular expression of a word: not preceded or followed by an ASCII letter
    /// or digit (so a Chinese character next to it is a boundary).
    pub fn word_pattern(word: &str) -> String {
        let mut out = String::from("(?<![a-z0-9])");
        for c in word.chars() {
            if "\\.^$|?*+()[]{}".contains(c) {
                out.push('\\');
            }
            out.push(c);
        }
        out.push_str("(?:e?s)?(?![a-z0-9])");
        out
    }

    /// Whether the term occurs in `text` (any case).
    pub fn occurs_in(&self, text: &str) -> bool {
        let hay = text.to_lowercase();
        match self {
            Self::Text(t) => hay.contains(t.as_str()),
            Self::Word(w) => word_at(&hay, w).is_some(),
        }
    }

    /// ` <condition>` that the term occurs in the text expression `expr`.
    fn push_in_text(&self, qb: &mut QueryBuilder<'_, Postgres>, expr: &str) {
        match self {
            Self::Text(t) => {
                qb.push(format!("strpos(lower({expr}), "));
                qb.push_bind(t.clone());
                qb.push(") > 0");
            }
            Self::Word(w) => {
                qb.push(format!("lower({expr}) ~ "));
                qb.push_bind(Self::word_pattern(w));
            }
        }
    }

    /// ` <condition>` that the term occurs in the field.
    fn push_in(&self, qb: &mut QueryBuilder<'_, Postgres>, field: &Field) {
        match field.kind {
            FieldKind::Text => self.push_in_text(qb, field.expr),
            FieldKind::Tags => {
                qb.push(format!(
                    "EXISTS (SELECT 1 FROM unnest({}) AS search_tag WHERE ",
                    field.expr
                ));
                self.push_in_text(qb, "search_tag");
                qb.push(")");
            }
        }
    }

    /// The 1-based character position of the first occurrence in `expr` (0 when none).
    fn push_position(&self, qb: &mut QueryBuilder<'_, Postgres>, expr: &str) {
        match self {
            Self::Text(t) => {
                qb.push(format!("strpos(lower({expr}), "));
                qb.push_bind(t.clone());
                qb.push(")");
            }
            Self::Word(w) => {
                qb.push(format!("regexp_instr(lower({expr}), "));
                qb.push_bind(Self::word_pattern(w));
                qb.push(")");
            }
        }
    }
}

/// The byte offset of `word` standing as a whole word in the lowercased `hay`.
fn word_at(hay: &str, word: &str) -> Option<usize> {
    let alnum = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    let mut from = 0;
    while let Some(found) = hay[from..].find(word) {
        let start = from + found;
        let mut end = start + word.len();
        let rest = &hay[end..];
        if rest.starts_with("es") && !alnum(rest[2..].chars().next()) {
            end += 2;
        } else if rest.starts_with('s') && !alnum(rest[1..].chars().next()) {
            end += 1;
        }
        if !alnum(hay[..start].chars().next_back()) && !alnum(hay[end..].chars().next()) {
            return Some(start);
        }
        from = start + word.len();
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// A text expression.
    Text,
    /// A `TEXT[]` expression: the term occurs in one of its elements.
    Tags,
}

/// A searched field: an SQL expression over the list's rows, how much a hit in it weighs, and
/// the name a card gives it when saying why it matched.
#[derive(Debug, Clone, Copy)]
pub struct Field<'a> {
    pub name: &'static str,
    pub expr: &'a str,
    pub kind: FieldKind,
    pub weight: i32,
}

impl<'a> Field<'a> {
    pub const fn text(name: &'static str, expr: &'a str, weight: i32) -> Self {
        Self {
            name,
            expr,
            kind: FieldKind::Text,
            weight,
        }
    }

    pub const fn tags(name: &'static str, expr: &'a str, weight: i32) -> Self {
        Self {
            name,
            expr,
            kind: FieldKind::Tags,
            weight,
        }
    }
}

/// Field weights every list uses, so 「標題中了」 means the same everywhere.
pub mod weight {
    /// An exact identifier (a curriculum code, a case code).
    pub const CODE: i32 = 8;
    pub const TITLE: i32 = 5;
    /// Category, tags, kind: what the row is filed under.
    pub const LABEL: i32 = 3;
    /// A short description (a summary, a source note).
    pub const SUMMARY: i32 = 2;
    /// The full text.
    pub const BODY: i32 = 1;
}

/// Why a row is in the results: the fields a term occurs in, and the passage of the full text
/// around the first hit. Cards carry it as `match` while a search is active.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Match {
    /// Field names (as the list declares them), in the order the list gives them.
    pub fields: Vec<&'static str>,
    /// From [`Query::push_snippet`] through [`tidy_snippet`]; `None` when the full text has
    /// no hit (or the list has no full text).
    pub snippet: Option<String>,
}

/// The parsed search text of a list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    terms: Vec<Term>,
}

impl Query {
    pub fn parse(raw: &str) -> Self {
        let raw: String = raw.chars().take(MAX_QUERY_CHARS).collect();
        let mut terms: Vec<Term> = Vec::new();
        for part in raw.split(|c: char| c.is_whitespace() || SEPARATORS.contains(&c)) {
            if part.is_empty() || terms.len() == MAX_TERMS {
                continue;
            }
            let term = Term::new(part.to_lowercase());
            if !terms.contains(&term) {
                terms.push(term);
            }
        }
        Self { terms }
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    pub fn terms(&self) -> &[Term] {
        &self.terms
    }

    /// Whether any term occurs in `text` (for saying which short fields matched).
    pub fn hits(&self, text: &str) -> bool {
        self.terms.iter().any(|t| t.occurs_in(text))
    }

    /// Whether any term occurs in one of `tags`.
    pub fn hits_any(&self, tags: &[String]) -> bool {
        tags.iter().any(|t| self.hits(t))
    }

    /// Whether every term occurs in one of `texts` (the browser's rule for lists it filters
    /// itself; here for tests and small in-memory lists).
    pub fn matches(&self, texts: &[&str]) -> bool {
        self.terms
            .iter()
            .all(|t| texts.iter().any(|text| t.occurs_in(text)))
    }

    /// The card's `match`: which of the short `texts` and `tag_lists` a term occurs in, then
    /// `body` (the full-text field's name and its raw snippet) when the snippet is not empty.
    /// `None` for an empty query.
    pub fn explain(
        &self,
        texts: &[(&'static str, &str)],
        tag_lists: &[(&'static str, &[String])],
        body: Option<(&'static str, Option<String>)>,
    ) -> Option<Match> {
        if self.is_empty() {
            return None;
        }
        let mut fields: Vec<&'static str> = texts
            .iter()
            .filter(|(_, text)| self.hits(text))
            .map(|(name, _)| *name)
            .collect();
        fields.extend(
            tag_lists
                .iter()
                .filter(|(_, tags)| self.hits_any(tags))
                .map(|(name, _)| *name),
        );
        let snippet = body.and_then(|(name, raw)| {
            let snippet = tidy_snippet(raw);
            if snippet.is_some() {
                fields.push(name);
            }
            snippet
        });
        Some(Match { fields, snippet })
    }

    /// ` AND (...)`: every term occurs in one of the `fields`. Nothing for an empty query.
    pub fn push_filter(&self, qb: &mut QueryBuilder<'_, Postgres>, fields: &[Field]) {
        if self.is_empty() || fields.is_empty() {
            return;
        }
        qb.push(" AND (");
        for (i, term) in self.terms.iter().enumerate() {
            if i > 0 {
                qb.push(" AND ");
            }
            qb.push("(");
            for (j, field) in fields.iter().enumerate() {
                if j > 0 {
                    qb.push(" OR ");
                }
                term.push_in(qb, field);
            }
            qb.push(")");
        }
        qb.push(")");
    }

    /// An integer expression: the row's relevance (0 for an empty query, written `0::int` so
    /// that `ORDER BY` does not read it as a column position).
    pub fn push_score(&self, qb: &mut QueryBuilder<'_, Postgres>, fields: &[Field]) {
        if self.is_empty() || fields.is_empty() {
            qb.push("0::int");
            return;
        }
        let mut by_weight: Vec<&Field> = fields.iter().collect();
        by_weight.sort_by_key(|f| -f.weight);
        qb.push("(");
        for (i, term) in self.terms.iter().enumerate() {
            if i > 0 {
                qb.push(" + ");
            }
            qb.push("CASE");
            for field in &by_weight {
                qb.push(" WHEN ");
                term.push_in(qb, field);
                qb.push(format!(" THEN {}", field.weight));
            }
            qb.push(" ELSE 0 END");
        }
        qb.push(")");
    }

    /// A text expression: the passage of the full-text field `body` (one of `fields`, by name)
    /// around the first term that none of the other fields contains, with 「…」 where it is cut.
    /// NULL when the other fields already contain every term (the title or the tags say why
    /// the row is there; a passage would only repeat it), when the body has none of the
    /// missing terms, or when the query is empty. Pass it through [`tidy_snippet`].
    pub fn push_snippet(&self, qb: &mut QueryBuilder<'_, Postgres>, fields: &[Field], body: &str) {
        let Some(expr) = fields.iter().find(|f| f.name == body).map(|f| f.expr) else {
            qb.push("NULL::text");
            return;
        };
        if self.is_empty() {
            qb.push("NULL::text");
            return;
        }
        let others: Vec<&Field> = fields.iter().filter(|f| f.name != body).collect();
        qb.push(format!(
            "(SELECT CASE WHEN hit.at IS NULL THEN NULL ELSE \
             (CASE WHEN hit.at > {before} + 1 THEN '…' ELSE '' END) || \
             substr({expr}, greatest(hit.at - {before}, 1), {chars}) || \
             (CASE WHEN greatest(hit.at - {before}, 1) + {chars} <= length({expr}) THEN '…' ELSE '' END) \
             END FROM (SELECT COALESCE(",
            before = SNIPPET_BEFORE,
            chars = SNIPPET_CHARS,
        ));
        for (i, term) in self.terms.iter().enumerate() {
            if i > 0 {
                qb.push(", ");
            }
            qb.push("CASE WHEN NOT (false");
            for field in &others {
                qb.push(" OR ");
                term.push_in(qb, field);
            }
            qb.push(") THEN NULLIF(");
            term.push_position(qb, expr);
            qb.push(", 0) END");
        }
        qb.push(") AS at) AS hit)");
    }
}

/// A snippet from [`Query::push_snippet`] with its whitespace collapsed; `None` stays `None`.
pub fn tidy_snippet(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
}

// ---------------------------------------------------------------- fusing two rankings

/// Reciprocal-rank-fusion constant (the usual 60).
pub const RRF_K: f64 = 60.0;
/// Weights of the two rankings in [`fuse`]. Tuned in docs/RETRIEVAL_EVAL.md: other settings
/// were within noise of these.
pub const KEYWORD_WEIGHT: f64 = 1.0;
pub const VECTOR_WEIGHT: f64 = 1.0;

/// One fused candidate. Ranks start at 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Fused<K> {
    pub key: K,
    pub keyword_rank: Option<usize>,
    pub keyword_score: usize,
    pub vector_rank: Option<usize>,
    pub similarity: Option<f32>,
    pub fused: f64,
}

/// Weighted reciprocal rank fusion of a keyword ranking and a vector ranking, both best first.
///
/// `fused = KEYWORD_WEIGHT · (score / best score) / (RRF_K + keyword rank)
///        + VECTOR_WEIGHT / (RRF_K + vector rank)`
///
/// * Keyword ranks are competition ranks: rows with the same keyword score share the rank of
///   the first of them, so the order the keyword list happens to give them carries no weight.
/// * The keyword term is scaled by the row's score relative to the best keyword score: a row
///   sharing one word with the query must not count like the row matching ten.
/// * Ties in the fused score: higher similarity first, then the smaller key.
pub fn fuse<K: Clone + Eq + Hash + Ord>(
    keyword: &[(K, usize)],
    vector: &[(K, f32)],
) -> Vec<Fused<K>> {
    let mut by_key: HashMap<&K, Fused<K>> = HashMap::new();
    let blank = |key: &K| Fused {
        key: key.clone(),
        keyword_rank: None,
        keyword_score: 0,
        vector_rank: None,
        similarity: None,
        fused: 0.0,
    };
    let best = keyword.first().map_or(1, |(_, s)| (*s).max(1)) as f64;
    let (mut rank, mut prev) = (0usize, None);
    for (i, (key, score)) in keyword.iter().enumerate() {
        if prev != Some(*score) {
            rank = i + 1;
            prev = Some(*score);
        }
        let c = by_key.entry(key).or_insert_with(|| blank(key));
        c.keyword_rank = Some(rank);
        c.keyword_score = *score;
        c.fused += KEYWORD_WEIGHT * (*score as f64 / best) / (RRF_K + rank as f64);
    }
    for (i, (key, similarity)) in vector.iter().enumerate() {
        let c = by_key.entry(key).or_insert_with(|| blank(key));
        c.vector_rank = Some(i + 1);
        c.similarity = Some(*similarity);
        c.fused += VECTOR_WEIGHT / (RRF_K + (i + 1) as f64);
    }
    let mut out: Vec<Fused<K>> = by_key.into_values().collect();
    out.sort_by(|a, b| {
        b.fused
            .total_cmp(&a.fused)
            .then_with(|| {
                b.similarity
                    .unwrap_or(f32::MIN)
                    .total_cmp(&a.similarity.unwrap_or(f32::MIN))
            })
            .then_with(|| a.key.cmp(&b.key))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(raw: &str) -> Vec<Term> {
        Query::parse(raw).terms().to_vec()
    }

    #[test]
    fn splits_at_spaces_and_chinese_separators_lowercased_without_repeats() {
        assert_eq!(
            terms(" 115　試題、AI,ai；參考答案 "),
            vec![
                Term::Text("115".into()),
                Term::Text("試題".into()),
                Term::Word("ai".into()),
                Term::Text("參考答案".into()),
            ]
        );
        assert!(Query::parse("  、 ").is_empty());
        assert_eq!(terms("a b c d e f g h i j").len(), MAX_TERMS);
        assert_eq!(
            terms("115學測 e-mail"),
            vec![Term::Text("115學測".into()), Term::Word("e-mail".into()),]
        );
    }

    #[test]
    fn an_english_word_stands_alone_and_may_be_plural() {
        let ai = Term::Word("ai".into());
        assert!(ai.occurs_in("AI tools"));
        assert!(ai.occurs_in("AI-powered"));
        assert!(ai.occurs_in("AI科技"));
        assert!(ai.occurs_in("生成式ai"));
        assert!(ai.occurs_in("many AIs"));
        assert!(!ai.occurs_in("daily railroad remain"));
        assert!(!ai.occurs_in("aid"));
        let class = Term::Word("class".into());
        assert!(class.occurs_in("two classes"));
        assert!(!class.occurs_in("classroom"));
        // A later occurrence counts when the first is inside a word.
        assert!(ai.occurs_in("said: ai"));
    }

    #[test]
    fn other_terms_are_substrings() {
        assert!(Term::Text("115".into()).occurs_in("115學測英文_試題"));
        assert!(Term::Text("課綱".into()).occurs_in("十二年國教課綱"));
        assert!(!Term::Text("課綱".into()).occurs_in("課程綱要"));
    }

    #[test]
    fn every_term_must_occur_somewhere() {
        let q = Query::parse("115 試題");
        assert!(q.matches(&["115學測英文_試題"]));
        assert!(q.matches(&["學測英文", "115、試題"]));
        assert!(!q.matches(&["115學測英文_答案"]));
        assert!(Query::default().matches(&["anything"]));
    }

    #[test]
    fn the_word_pattern_escapes_regex_characters() {
        assert_eq!(
            Term::word_pattern("c++"),
            "(?<![a-z0-9])c\\+\\+(?:e?s)?(?![a-z0-9])"
        );
    }

    #[test]
    fn the_sql_binds_every_term() {
        let q = Query::parse("ai 課綱");
        let fields = [
            Field::text("title", "m.title", weight::TITLE),
            Field::tags("tags", "m.tags", weight::LABEL),
        ];
        let mut qb = QueryBuilder::<Postgres>::new("SELECT 1 FROM m WHERE true");
        q.push_filter(&mut qb, &fields);
        assert_eq!(
            qb.sql(),
            "SELECT 1 FROM m WHERE true AND ((lower(m.title) ~ $1 OR EXISTS (SELECT 1 FROM \
             unnest(m.tags) AS search_tag WHERE lower(search_tag) ~ $2)) AND (strpos(lower(m.title), \
             $3) > 0 OR EXISTS (SELECT 1 FROM unnest(m.tags) AS search_tag WHERE \
             strpos(lower(search_tag), $4) > 0)))"
        );
        let mut qb = QueryBuilder::<Postgres>::new("SELECT ");
        q.push_score(&mut qb, &fields);
        assert!(qb
            .sql()
            .starts_with("SELECT (CASE WHEN lower(m.title) ~ $1 THEN 5 WHEN EXISTS"));
        let mut qb = QueryBuilder::<Postgres>::new("SELECT ");
        Query::default().push_score(&mut qb, &fields);
        assert_eq!(qb.sql(), "SELECT 0::int");
    }

    #[test]
    fn explain_names_the_fields_that_matched() {
        let q = Query::parse("115 climate");
        let tags = vec!["115".to_string(), "試題".to_string()];
        let m = q
            .explain(
                &[("title", "115學測英文_試題"), ("category", "學測英文")],
                &[("tags", &tags)],
                Some(("text", Some("…the  climate change…".into()))),
            )
            .unwrap();
        assert_eq!(m.fields, vec!["title", "tags", "text"]);
        assert_eq!(m.snippet.as_deref(), Some("…the climate change…"));
        let m = q
            .explain(&[("title", "x")], &[], Some(("text", None)))
            .unwrap();
        assert!(m.fields.is_empty() && m.snippet.is_none());
        assert_eq!(Query::default().explain(&[("title", "x")], &[], None), None);
    }

    #[test]
    fn a_snippet_is_only_cut_for_terms_the_other_fields_lack() {
        let fields = [
            Field::text("title", "m.title", weight::TITLE),
            Field::text("text", "m.text", weight::BODY),
        ];
        let mut qb = QueryBuilder::<Postgres>::new("SELECT ");
        Query::parse("課綱").push_snippet(&mut qb, &fields, "text");
        let sql = qb.sql();
        assert!(sql.contains(
            "COALESCE(CASE WHEN NOT (false OR strpos(lower(m.title), $1) > 0) THEN \
             NULLIF(strpos(lower(m.text), $2), 0) END)"
        ));
        let mut qb = QueryBuilder::<Postgres>::new("SELECT ");
        Query::parse("課綱").push_snippet(&mut qb, &fields, "missing");
        assert_eq!(qb.sql(), "SELECT NULL::text");
    }

    #[test]
    fn snippets_collapse_whitespace() {
        assert_eq!(
            tidy_snippet(Some("…the  climate\n change …".into())).as_deref(),
            Some("…the climate change …")
        );
        assert_eq!(tidy_snippet(Some(" \n".into())), None);
        assert_eq!(tidy_snippet(None), None);
    }

    #[test]
    fn fusion_works_over_any_key_and_breaks_ties_by_similarity_then_key() {
        // 7 leads the keyword list, 9 the vector list; each is absent from the other, so
        // they tie on the fused score and the one with a similarity goes first.
        let f = fuse(&[(7i64, 3), (8, 1)], &[(9i64, 0.9), (8, 0.8)]);
        let keys: Vec<i64> = f.iter().map(|c| c.key).collect();
        assert_eq!(keys, vec![8, 9, 7]);
        assert_eq!((f[0].keyword_rank, f[0].vector_rank), (Some(2), Some(2)));
        assert!(fuse::<i64>(&[], &[]).is_empty());
    }
}
