//! The bundled corpora: Tatoeba (短句), GUM, Global Voices and VOA Learning English (文章) and
//! Gutenberg (文學), read once into memory with an index of their words. The file is made by
//! `research/example-corpora/build.py`, which says its lines.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::LazyLock;

pub(super) mod phrases;

use super::lookup::Lookup;
use super::query::{self, Match, Query};
use super::{Hit, Shelf, ShelfHits, MOST_HITS};
use crate::vocabulary::{self, Lexicon};
use crate::worksheet::checks::sheet_text::tokens;
use crate::worksheet::{Credit, ExampleKind, RealExample, RealSource};

static DATA: &[u8] = include_bytes!("../../../data/example_sentences.tsv.gz");

static CORPUS: LazyLock<Corpus> = LazyLock::new(|| {
    let mut data = String::new();
    flate2::read::GzDecoder::new(DATA)
        .read_to_string(&mut data)
        .expect("the bundled example sentences are valid gzip");
    Corpus::parse(&data)
});

const TATOEBA_LICENCE: &str = "CC BY 2.0 FR";
const PUBLIC_DOMAIN: &str = "Public domain";
/// The corpora's shelves, in the order they are listed.
const SHELVES: [Shelf; 3] = [Shelf::Daily, Shelf::Articles, Shelf::Stories];

/// A piece of [`Corpus::text`].
#[derive(Clone, Copy)]
struct Span {
    from: u32,
    to: u32,
}

#[derive(Clone, Copy)]
enum Origin {
    Tatoeba {
        id: u32,
        author: u32,
    },
    /// A line of a document of the other datasets; `line`: its place in it, from 0.
    Document {
        document: u32,
        line: u32,
    },
}

impl Origin {
    /// What sentences of one kind are sorted and looked up by.
    fn place(self) -> (u32, u32) {
        match self {
            Origin::Tatoeba { id, .. } => (id, 0),
            Origin::Document { document, line } => (document, line),
        }
    }
}

/// A sentence that can be found. Its number is its place in [`Corpus::sentences`].
struct Sentence {
    text: Span,
    /// 0 is the best example.
    rank: u8,
    origin: Origin,
}

struct Document {
    source: RealSource,
    name: String,
    title: String,
    author: String,
    url: String,
    licence: String,
    /// Every line in reading order, `None` one whose text was left out.
    lines: Vec<Option<Span>>,
}

struct Corpus {
    /// Every sentence's text, one after another.
    text: String,
    /// Tatoeba's by their id, then the documents' examples in the file's order.
    sentences: Vec<Sentence>,
    /// How many of them are Tatoeba's.
    tatoeba: usize,
    authors: Vec<String>,
    documents: Vec<Document>,
    /// `<source>:<name>`, as a key starts → the document.
    named: HashMap<String, u32>,
    /// word → the sentences that have it, in order.
    index: HashMap<Box<str>, Vec<u32>>,
    /// The words of `index`.
    vocabulary: Lookup,
}

fn site_of(url: &str) -> String {
    let host = url.split("://").last().unwrap_or(url);
    let host = host.split('/').next().unwrap_or(host);
    let host = host.strip_prefix("www.").unwrap_or(host);
    match host {
        "en.wikinews.org" => "Wikinews",
        "globalvoices.org" => "Global Voices",
        "learningenglish.voanews.com" => "VOA Learning English",
        "openstax.org" => "OpenStax",
        other => other,
    }
    .to_string()
}

fn licence_url(licence: &str) -> Option<&'static str> {
    match licence {
        TATOEBA_LICENCE => Some("https://creativecommons.org/licenses/by/2.0/fr/"),
        "CC BY 2.5" => Some("https://creativecommons.org/licenses/by/2.5/"),
        "CC BY 3.0" => Some("https://creativecommons.org/licenses/by/3.0/"),
        "CC BY 4.0" => Some("https://creativecommons.org/licenses/by/4.0/"),
        _ => None,
    }
}

/// More than two authors are the first 「et al.」.
fn short_authors(authors: &str) -> String {
    let names: Vec<&str> = authors
        .split(',')
        .flat_map(|part| part.split(" and "))
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    match names.first() {
        Some(first) if names.len() > 2 => format!("{first} et al."),
        _ => authors.to_string(),
    }
}

impl Document {
    /// What the keys of its sentences start with.
    fn key(&self) -> String {
        format!("{}:{}", self.source.name(), self.name)
    }

    /// 「Author, “Title”, Site, CC BY 4.0」.
    fn label(&self) -> String {
        let site = site_of(&self.url);
        let author = (self.author != site).then(|| short_authors(&self.author));
        // Global Voices and VOA ask for a link to the post.
        let site = match self.source {
            RealSource::GlobalVoices => format!("{site} (globalvoices.org/?p={})", self.name),
            RealSource::Voa => format!("{site} (learningenglish.voanews.com/a/{}.html)", self.name),
            _ => site,
        };
        let licence = if self.licence == PUBLIC_DOMAIN {
            "public domain"
        } else {
            &self.licence
        };
        author
            .into_iter()
            .chain([format!("“{}”", self.title), site, licence.to_string()])
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl Corpus {
    /// Panics on a line the build script would not write.
    fn parse(data: &str) -> Self {
        let mut text = String::with_capacity(data.len());
        let mut keep = |sentence: &str| {
            let from = text.len() as u32;
            text.push_str(sentence);
            Span {
                from,
                to: text.len() as u32,
            }
        };
        let mut authors: Vec<String> = Vec::new();
        let mut author_ids: HashMap<&str, u32> = HashMap::new();
        let mut documents: Vec<Document> = Vec::new();
        let mut short: Vec<Sentence> = Vec::new();
        let mut long: Vec<Sentence> = Vec::new();
        let rank = |r: &str| r.parse::<u8>().expect("a rank is a small number");
        for line in data.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields[..] {
                ["T", id, author, r, sentence] => {
                    let author = *author_ids.entry(author).or_insert_with(|| {
                        authors.push(author.to_string());
                        (authors.len() - 1) as u32
                    });
                    short.push(Sentence {
                        text: keep(sentence),
                        rank: rank(r),
                        origin: Origin::Tatoeba {
                            id: id.parse().expect("a Tatoeba id is a number"),
                            author,
                        },
                    });
                }
                ["G", source, name, title, author, url, licence] => documents.push(Document {
                    source: RealSource::named(source).expect("a dataset's name"),
                    name: name.to_string(),
                    title: title.to_string(),
                    author: author.to_string(),
                    url: url.to_string(),
                    licence: licence.to_string(),
                    lines: Vec::new(),
                }),
                _ => {
                    let document = documents.len() as u32 - 1;
                    let lines = &mut documents.last_mut().expect("after its document").lines;
                    let at = lines.len() as u32;
                    lines.push(match fields[..] {
                        ["S", r, sentence] => {
                            let span = keep(sentence);
                            long.push(Sentence {
                                text: span,
                                rank: rank(r),
                                origin: Origin::Document { document, line: at },
                            });
                            Some(span)
                        }
                        ["C", sentence] => Some(keep(sentence)),
                        ["X"] => None,
                        _ => panic!("not a line of the example sentences: {line}"),
                    });
                }
            }
        }
        short.sort_by_key(|s| s.origin.place());
        let tatoeba = short.len();
        let mut sentences = short;
        sentences.append(&mut long);
        text.shrink_to_fit();

        let mut index: HashMap<Box<str>, Vec<u32>> = HashMap::new();
        for (n, s) in sentences.iter().enumerate() {
            for word in query::words(&text[s.text.from as usize..s.text.to as usize]) {
                match index.get_mut(word.as_str()) {
                    Some(list) => list.push(n as u32),
                    None => {
                        index.insert(word.into_boxed_str(), vec![n as u32]);
                    }
                }
            }
        }
        index.values_mut().for_each(Vec::shrink_to_fit);
        let vocabulary = Lookup::new(index.keys().cloned());
        let named = (0..).zip(&documents).map(|(n, d)| (d.key(), n)).collect();
        Corpus {
            text,
            sentences,
            tatoeba,
            authors,
            documents,
            named,
            index,
            vocabulary,
        }
    }

    fn str(&self, span: Span) -> &str {
        &self.text[span.from as usize..span.to as usize]
    }

    fn source(&self, n: u32) -> RealSource {
        match self.sentences[n as usize].origin {
            Origin::Tatoeba { .. } => RealSource::Tatoeba,
            Origin::Document { document, .. } => self.documents[document as usize].source,
        }
    }

    fn key(&self, n: u32) -> String {
        match self.sentences[n as usize].origin {
            Origin::Tatoeba { id, .. } => format!("tatoeba:{id}"),
            Origin::Document { document, line } => {
                format!("{}:{}", self.documents[document as usize].key(), line + 1)
            }
        }
    }

    /// The sentence named `key`.
    fn find_key(&self, key: &str) -> Option<u32> {
        let (tatoeba, of_documents) = self.sentences.split_at(self.tatoeba);
        let (list, first, place) = if let Some(id) = key.strip_prefix("tatoeba:") {
            (tatoeba, 0, (id.parse().ok()?, 0))
        } else {
            let (document, line) = key.rsplit_once(':')?;
            let line = line.parse::<u32>().ok()?.checked_sub(1)?;
            (
                of_documents,
                self.tatoeba,
                (*self.named.get(document)?, line),
            )
        };
        let at = list
            .binary_search_by_key(&place, |s| s.origin.place())
            .ok()?;
        let n = (first + at) as u32;
        // 「tatoeba:007」 names nothing: a key is stored as it was given.
        (self.key(n) == key).then_some(n)
    }

    fn label(&self, n: u32) -> String {
        match self.sentences[n as usize].origin {
            Origin::Tatoeba { id, author } => format!(
                "{}, Tatoeba #{id}, {TATOEBA_LICENCE}",
                self.authors[author as usize]
            ),
            Origin::Document { document, .. } => self.documents[document as usize].label(),
        }
    }

    fn credit(&self, n: u32) -> Credit {
        let (site, title, author, url, licence) = match self.sentences[n as usize].origin {
            Origin::Tatoeba { id, author } => (
                "Tatoeba".to_string(),
                None,
                self.authors[author as usize].clone(),
                format!("https://tatoeba.org/en/sentences/show/{id}"),
                TATOEBA_LICENCE.to_string(),
            ),
            Origin::Document { document, .. } => {
                let d = &self.documents[document as usize];
                (
                    site_of(&d.url),
                    Some(d.title.clone()),
                    d.author.clone(),
                    d.url.clone(),
                    d.licence.clone(),
                )
            }
        };
        Credit {
            site,
            title,
            author,
            url,
            licence_url: licence_url(&licence).map(str::to_string),
            // VOA's text is in the public domain, but its site asks for credit.
            attribution: licence != PUBLIC_DOMAIN || self.source(n) == RealSource::Voa,
            licence,
        }
    }

    /// The sentences before and after one of a document, as far as their text is there.
    fn around(&self, n: u32) -> (Option<String>, Option<String>) {
        let Origin::Document { document, line } = self.sentences[n as usize].origin else {
            return (None, None);
        };
        let lines = &self.documents[document as usize].lines;
        let at = |i: Option<usize>| {
            i.and_then(|i| *lines.get(i)?)
                .map(|span| self.str(span).to_string())
        };
        let line = line as usize;
        (at(line.checked_sub(1)), at(line.checked_add(1)))
    }

    /// The sentences that have a word of every set of `wanted`, in order.
    fn candidates(&self, wanted: &[Vec<String>]) -> Vec<u32> {
        let mut sets: Vec<Vec<u32>> = wanted
            .iter()
            .map(|set| {
                let mut ids: Vec<u32> = set
                    .iter()
                    .filter_map(|w| self.index.get(w.as_str()))
                    .flatten()
                    .copied()
                    .collect();
                ids.sort_unstable();
                ids.dedup();
                ids
            })
            .collect();
        sets.sort_by_key(Vec::len);
        let mut sets = sets.into_iter();
        let mut out = sets.next().unwrap_or_default();
        for set in sets {
            out.retain(|n| set.binary_search(n).is_ok());
        }
        out
    }

    fn hit(&self, n: u32, found: Match, lex: Option<&Lexicon>) -> Hit {
        let text = self.str(self.sentences[n as usize].text);
        let (before, after) = self.around(n);
        Hit {
            source: self.source(n),
            material_id: 0,
            key: self.key(n),
            text: text.to_string(),
            parts: query::parts(text, &found.ranges),
            kind: ExampleKind::Sentence,
            blank: false,
            label: self.label(n),
            no: String::new(),
            credit: Some(self.credit(n)),
            level: lex.and_then(|lex| level(text, lex)),
            before,
            after,
        }
    }

    /// The corpora's shelves for one query: the word itself before its family, then the better
    /// examples. Among equals the documents take turns, so that no book or site fills a shelf;
    /// then in the file's order. Each text once.
    fn search(
        &self,
        query: &Query,
        lex: Option<&Lexicon>,
        hidden: &HashSet<String>,
    ) -> Vec<ShelfHits> {
        let hidden: HashSet<u32> = hidden.iter().filter_map(|k| self.find_key(k)).collect();
        let mut turns: HashMap<(bool, u8, u32), u32> = HashMap::new();
        let mut found: Vec<_> = self
            .candidates(&query.wanted(&self.vocabulary))
            .into_iter()
            .filter(|n| !hidden.contains(n))
            .filter_map(|n| {
                let s = &self.sentences[n as usize];
                let m = query.find(self.str(s.text))?;
                let turn = match s.origin {
                    Origin::Tatoeba { .. } => 0,
                    Origin::Document { document, .. } => {
                        let turn = turns.entry((m.family, s.rank, document)).or_default();
                        *turn += 1;
                        *turn
                    }
                };
                Some(((m.family, s.rank, turn, s.origin.place().1, n), m))
            })
            .collect();
        found.sort_unstable_by_key(|(order, _)| *order);
        let mut shelves: Vec<ShelfHits> = SHELVES
            .into_iter()
            .map(|shelf| ShelfHits {
                shelf,
                message: None,
                more: 0,
                hits: Vec::new(),
            })
            .collect();
        let mut seen = HashSet::new();
        for ((.., n), m) in found {
            let shelf = Shelf::of(self.source(n));
            let letters = query::letters(self.str(self.sentences[n as usize].text));
            if !seen.insert((shelf as u8, letters)) {
                continue;
            }
            let Some(listed) = shelves.iter_mut().find(|s| s.shelf == shelf) else {
                continue;
            };
            if listed.hits.len() < MOST_HITS {
                listed.hits.push(self.hit(n, m, lex));
            } else {
                listed.more += 1;
            }
        }
        shelves
    }

    /// The pick with its source, when the sentence it names has this text for its word or the
    /// pattern and is not hidden.
    fn found(
        &self,
        pick: &RealExample,
        pattern: Option<&str>,
        lex: Option<&Lexicon>,
        hidden: &HashSet<String>,
    ) -> Option<RealExample> {
        let n = self.find_key(&pick.key)?;
        let text = self.str(self.sentences[n as usize].text);
        if self.source(n) != pick.source || text != pick.text || hidden.contains(&pick.key) {
            return None;
        }
        Query::of_pick(pick.word.as_deref(), pattern, lex)?.find(text)?;
        Some(RealExample {
            source: pick.source,
            key: pick.key.clone(),
            text: text.to_string(),
            label: self.label(n),
            credit: Some(self.credit(n)),
            word: pick.word.clone(),
            note: pick.note,
            ..RealExample::default()
        })
    }
}

/// The highest 大考中心 level of the words of `text`; `None` when none of them is listed.
fn level(text: &str, lex: &Lexicon) -> Option<u8> {
    tokens(text)
        .iter()
        .filter_map(|(_, _, word)| vocabulary::lookup(lex, word))
        .map(|hit| hit.level)
        .max()
}

/// The corpora's shelves of each query.
pub(super) fn search(
    queries: &[Query],
    lex: Option<&Lexicon>,
    hidden: &HashSet<String>,
) -> Vec<Vec<ShelfHits>> {
    queries
        .iter()
        .map(|query| CORPUS.search(query, lex, hidden))
        .collect()
}

pub(super) fn found(
    pick: &RealExample,
    pattern: Option<&str>,
    lex: Option<&Lexicon>,
    hidden: &HashSet<String>,
) -> Option<RealExample> {
    CORPUS.found(pick, pattern, lex, hidden)
}

/// The text of the sentence named `key`.
pub(super) fn text_of(key: &str) -> Option<String> {
    let n = CORPUS.find_key(key)?;
    Some(CORPUS.str(CORPUS.sentences[n as usize].text).to_string())
}

/// The dataset a sentence's key names.
pub(super) fn source_of(key: &str) -> RealSource {
    let name = key.split_once(':').map_or(key, |(name, _)| name);
    // Only keys that named a sentence are stored.
    RealSource::named(name).unwrap_or(RealSource::Tatoeba)
}

pub(super) fn warm_up() {
    LazyLock::force(&CORPUS);
}

#[cfg(test)]
mod tests;
