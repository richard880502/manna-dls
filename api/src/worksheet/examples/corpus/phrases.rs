//! The phrases a word is often used in (#687), found by counting in the bundled corpora. No
//! model is asked, so a phrase is never made up.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::{Corpus, Origin};
use crate::vocabulary::{inflection_candidates, irregular_verb_bases, lookup, Lexicon};
use crate::word_family::NOT_INFLECTED;
use crate::worksheet::checks::phrases::{part, AlsoFits, Pair, Part};
use crate::worksheet::checks::sheet_text::tokens;
use crate::worksheet::checks::vocab_sheet::BLANK;
use crate::worksheet::{ExampleKind, RealExample};

/// A phrase in the form a student can use again, with a sentence that has it.
#[derive(Debug, Clone, PartialEq)]
pub struct CommonPhrase {
    pub form: String,
    pub example: RealExample,
}

/// Different texts that must have a phrase: a phrase of one text may be only that text's.
const MIN_TEXTS: usize = 3;
/// Words a phrase has beside the word taught.
const MOST_BESIDE: usize = 3;
/// Sentences looked at for one word: enough to rank the phrases of the commonest ones.
const MOST_SENTENCES: usize = 4000;
/// Without the word list: a partner in fewer sentences than this is a rare word.
const COMMON: usize = 20;
/// How much of a phrase's uses a longer one must have to take its place (「devote oneself」 is
/// mostly 「devote oneself to」).
const LONGER_PERCENT: usize = 50;
/// An unusual partner counts for no more than this: past it, rare is not better.
const MOST_TIED: f64 = 3.0;
/// A phrase with another form of the word is worth less than one with the word as taught.
const OTHER_FORM: f64 = 0.7;
/// A longer example is taken only when there is no shorter one.
const EXAMPLE_WORDS: usize = 20;

const BE: [&str; 16] = [
    "be", "am", "is", "are", "was", "were", "been", "being", "i'm", "you're", "he's", "she's",
    "it's", "we're", "they're", "that's",
];
/// Partners that make no phrase worth learning: they go with any word.
const VAGUE: [&str; 18] = [
    "boy", "come", "do", "girl", "go", "guy", "help", "man", "men", "people", "person", "police",
    "try", "want", "went", "woman", "women", "says",
];

/// The word taught in the strings below, whose other words are places in [`Words::list`].
const TAUGHT: u32 = u32::MAX;

struct Word {
    /// As written, or 「one's」 for his and 「oneself」 for himself.
    text: String,
    part: Part,
    /// What its uses are counted under: itself, or the word it is a form of.
    base: u32,
    /// In how many sentences the base stands.
    sentences: usize,
    /// May stand in a phrase.
    known: bool,
    /// A past or -ing form of another word.
    bent: bool,
}

/// The words met so far: each is looked up once.
struct Words<'a> {
    corpus: &'a Corpus,
    lex: Option<&'a Lexicon>,
    list: Vec<Word>,
    places: HashMap<String, u32>,
}

impl Words<'_> {
    fn sentences(&self, word: &str) -> usize {
        self.corpus.index.get(word).map_or(0, Vec::len)
    }

    /// The word `token` is a form of, when the corpora have that one too.
    fn base_of(&self, token: &str) -> Option<String> {
        if NOT_INFLECTED.contains(&token) {
            return None;
        }
        inflection_candidates(token, false)
            .into_iter()
            .filter(|b| b.len() > 1 && b != token && part(b) == Part::Content)
            .max_by_key(|b| self.sentences(b))
            .filter(|b| self.sentences(b) * 4 >= self.sentences(token).max(COMMON))
    }

    fn place(&mut self, token: &str) -> u32 {
        if let Some(&at) = self.places.get(token) {
            return at;
        }
        let part = part(token);
        let base = (part == Part::Content)
            .then(|| self.base_of(token))
            .flatten();
        let bent = base.is_some()
            && (token.ends_with("ed")
                || token.ends_with("ing")
                || !irregular_verb_bases(token).is_empty());
        let counted = base.as_deref().unwrap_or(token);
        let sentences = self.sentences(counted);
        let known = match part {
            Part::Function => false,
            Part::Content => {
                !token.contains(['-', '\''])
                    && !VAGUE.contains(&counted)
                    && match self.lex {
                        Some(lex) => lookup(lex, token).is_some(),
                        None => sentences >= COMMON,
                    }
            }
            _ => true,
        };
        let text = match part {
            Part::Oneself => "oneself",
            Part::Ones => "one's",
            Part::Someone => "someone",
            _ => token,
        };
        let base = match (base, part) {
            (Some(base), _) => Some(self.place(&base)),
            (None, Part::Article) if token != "the" => Some(self.place("the")),
            (None, _) if text != token => Some(self.place(text)),
            _ => None,
        };
        let at = self.list.len() as u32;
        self.list.push(Word {
            text: text.to_string(),
            part,
            base: base.unwrap_or(at),
            sentences,
            known,
            bent,
        });
        self.places.insert(token.to_string(), at);
        at
    }

    fn at(&self, place: u32) -> &Word {
        &self.list[place as usize]
    }

    fn is_content(&self, place: u32) -> bool {
        place != TAUGHT && self.at(place).part == Part::Content
    }
}

/// A sentence with a phrase: how it words it.
struct Use {
    sentence: u32,
    /// The words of the phrase as they stand there.
    words: Vec<u32>,
    /// The word taught, as it stands there.
    taught: String,
    /// It follows a form of 「be」.
    after_be: bool,
    /// The noun the phrase ends with is followed by another (「replace the empty」 cartridge).
    goes_on: bool,
}

#[derive(Default)]
struct Found {
    texts: HashSet<u64>,
    uses: Vec<Use>,
}

struct Ranked {
    /// What it was counted under.
    key: Vec<u32>,
    texts: usize,
    score: f64,
    form: String,
    sentence: u32,
}

/// The one used most often, the first of those in order.
fn commonest<T: Ord>(uses: impl Iterator<Item = T>) -> Option<(T, usize)> {
    let mut counts: BTreeMap<T, usize> = BTreeMap::new();
    for word in uses {
        *counts.entry(word).or_default() += 1;
    }
    counts.into_iter().rev().max_by_key(|(_, count)| *count)
}

/// Whether `inner` stands in `outer`, which is longer.
fn stands_in(inner: &[u32], outer: &[u32]) -> bool {
    inner.len() < outer.len() && outer.windows(inner.len()).any(|w| w == inner)
}

impl Corpus {
    /// The sentences that have every word of `phrase` in some form, but not one hidden; of too
    /// many an even part. With the forms of each word.
    fn sentences_with(&self, phrase: &str, hidden: &HashSet<u32>) -> (Vec<u32>, Vec<Vec<String>>) {
        let forms: Vec<Vec<String>> = tokens(phrase)
            .iter()
            .map(|(_, _, word)| self.vocabulary.word(word, false))
            .collect();
        let all = self.candidates(&forms);
        let step = all.len().div_ceil(MOST_SENTENCES).max(1);
        let some = all.into_iter().step_by(step);
        (some.filter(|n| !hidden.contains(n)).collect(), forms)
    }

    /// Which text a sentence is of: one of Tatoeba's is a text of its own.
    fn text_no(&self, n: u32) -> u64 {
        match self.sentences[n as usize].origin {
            Origin::Tatoeba { .. } => u64::from(n),
            Origin::Document { document, .. } => (1 << 32) | u64::from(document),
        }
    }

    /// The strings around `word` in sentence `n`: up to three words before and after it, as far
    /// as nothing stands between them but a space. A name, a number, a mark or a word that says
    /// nothing ends a string.
    fn collect(
        &self,
        n: u32,
        forms: &[Vec<String>],
        words: &mut Words<'_>,
        found: &mut HashMap<Vec<u32>, Found>,
    ) {
        let text = self.str(self.sentences[n as usize].text);
        let all = tokens(text);
        let joined = |i: usize| &text[all[i].1..all[i + 1].0] == " ";
        let small = |i: usize| !text[all[i].0..].starts_with(char::is_uppercase);
        let size = forms.len();
        for from in 0..(all.len() + 1).saturating_sub(size) {
            let to = from + size - 1;
            let here = (from..=to).zip(forms).all(|(i, forms)| {
                let token = &all[i].2;
                !token.ends_with("'s") && forms.contains(token) && (i == to || joined(i))
            });
            if !here {
                continue;
            }
            let taught = &all[from..=to];
            let taught: Vec<&str> = taught.iter().map(|t| t.2.as_str()).collect();
            let taught = taught.join(" ");
            let mut before: Vec<u32> = Vec::new();
            for i in (0..from).rev().take(MOST_BESIDE) {
                let place = words.place(&all[i].2);
                if !joined(i) || !small(i) || !words.at(place).known {
                    break;
                }
                before.insert(0, place);
            }
            let mut after: Vec<u32> = Vec::new();
            for i in (to + 1..all.len()).take(MOST_BESIDE) {
                let place = words.place(&all[i].2);
                if !joined(i - 1) || !small(i) || !words.at(place).known {
                    break;
                }
                after.push(place);
            }
            let after_be = {
                let is_be = |i: usize| BE.contains(&all[i].2.as_str());
                let adverb = |i: usize| {
                    let token = all[i].2.as_str();
                    token.ends_with("ly")
                        || matches!(token, "very" | "so" | "not" | "too" | "quite")
                };
                from > 0 && is_be(from - 1) || from > 1 && adverb(from - 1) && is_be(from - 2)
            };
            for left in 0..=before.len() {
                for right in 0..=after.len() {
                    if left + right == 0 || left + right > MOST_BESIDE {
                        continue;
                    }
                    let (l, r) = (&before[before.len() - left..], &after[..right]);
                    if !words.makes_a_phrase(l, r, forms, &taught) {
                        continue;
                    }
                    let last = to + right;
                    let goes_on = right > 0
                        && words.is_content(r[right - 1])
                        && last + 1 < all.len()
                        && joined(last)
                        && small(last + 1)
                        && {
                            let next = &all[last + 1].2;
                            let place = words.place(next);
                            let noun = words.is_content(place)
                                && !words.at(place).bent
                                && !next.ends_with("ly");
                            next == "and" || noun
                        };
                    let surface: Vec<u32> = l
                        .iter()
                        .copied()
                        .chain([TAUGHT])
                        .chain(r.iter().copied())
                        .collect();
                    let key = surface
                        .iter()
                        .map(|&w| if w == TAUGHT { w } else { words.at(w).base })
                        .collect();
                    let entry = found.entry(key).or_default();
                    entry.texts.insert(self.text_no(n));
                    entry.uses.push(Use {
                        sentence: n,
                        words: surface,
                        taught: taught.clone(),
                        after_be: after_be && left == 0,
                        goes_on,
                    });
                }
            }
        }
    }

    /// The phrases of `word`, the best first.
    fn ranked(&self, word: &str, lex: Option<&Lexicon>, hidden: &HashSet<u32>) -> Vec<Ranked> {
        let word = word.trim().to_lowercase().replace('’', "'");
        let (sentences, forms) = self.sentences_with(&word, hidden);
        let mut words = Words {
            corpus: self,
            lex,
            list: Vec::new(),
            places: HashMap::new(),
        };
        let mut found: HashMap<Vec<u32>, Found> = HashMap::new();
        for &n in &sentences {
            self.collect(n, &forms, &mut words, &mut found);
        }
        let mut out: Vec<Ranked> = found
            .into_iter()
            .filter(|(_, f)| f.texts.len() >= MIN_TEXTS)
            .filter_map(|(key, f)| self.rank(&word, sentences.len(), key, f, &words))
            .collect();
        // A phrase that is mostly part of a longer one gives it its place.
        out.sort_by(|a, b| (a.key.len(), &a.form).cmp(&(b.key.len(), &b.form)));
        let mut parts = HashSet::new();
        for i in 0..out.len() {
            for j in i + 1..out.len() {
                if stands_in(&out[i].key, &out[j].key)
                    && out[j].texts * 100 >= out[i].texts * LONGER_PERCENT
                {
                    parts.insert(i);
                    out[j].score = out[j].score.max(out[i].score);
                }
            }
        }
        let mut place = 0..;
        out.retain(|_| place.next().is_some_and(|i| !parts.contains(&i)));
        out.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.form.cmp(&b.form)));
        out
    }

    /// One string that several texts have as a phrase: how it is worded, how good it is and the
    /// sentence that shows it best. `of`: the sentences that have the word.
    fn rank(
        &self,
        word: &str,
        of: usize,
        key: Vec<u32>,
        found: Found,
        words: &Words<'_>,
    ) -> Option<Ranked> {
        let uses = &found.uses;
        let half = |count: usize| count * 2 >= uses.len();
        if uses.iter().filter(|u| u.goes_on).count() * 2 > uses.len() {
            return None;
        }
        let (common, times) = commonest(uses.iter().map(|u| u.taught.as_str()))?;
        let after_be = |form: &str| {
            let of_form = || uses.iter().filter(|u| u.taught == form);
            let be = of_form().filter(|u| u.after_be).count();
            be > 0 && be * 2 >= of_form().count()
        };
        let as_taught = uses.iter().filter(|u| u.taught == word).count();
        // 「be surrounded by」, though a few write 「surround by」.
        let participle = common != word && half(times) && after_be(common);
        // 「explored the cave」 is 「explore the cave」, but 「damaged by the storm」 stays.
        let has_object = key[0] == TAUGHT
            && key[1] != TAUGHT
            && matches!(
                words.at(key[1]).part,
                Part::Article | Part::Oneself | Part::Ones | Part::Someone
            );
        let taught = if !participle && (as_taught * 10 >= uses.len() || has_object) {
            word
        } else {
            common
        };
        let is_ing = taught.split(' ').next().is_some_and(|w| w.ends_with("ing"));
        let be = key[0] == TAUGHT && !is_ing && after_be(taught);
        let mut worded = Vec::with_capacity(key.len());
        for (i, &base) in key.iter().enumerate() {
            if base == TAUGHT {
                worded.push(TAUGHT);
                continue;
            }
            let (mut place, _) = commonest(uses.iter().map(|u| u.words[i]))?;
            // 「made a decision」 is 「make a decision」.
            if words.at(place).bent {
                let before_noun = key.get(i + 1).is_some_and(|&next| {
                    next != TAUGHT && matches!(words.at(next).part, Part::Article | Part::Ones)
                });
                if before_noun || uses.iter().any(|u| u.words[i] == base) {
                    place = base;
                }
            }
            worded.push(place);
        }
        let partners = |content: bool| {
            key.iter().filter(move |&&w| {
                w != TAUGHT
                    && if content {
                        words.is_content(w)
                    } else {
                        words.at(w).part == Part::Preposition
                    }
            })
        };
        let content = partners(true).next().is_some();
        let texts = found.texts.len();
        let expected =
            |w: &u32| of as f64 * words.at(*w).sentences as f64 / self.sentences.len() as f64;
        let tied = partners(content)
            .map(|w| (texts as f64 / expected(w)).ln())
            .fold(f64::INFINITY, f64::min);
        // Not more often together than any two words are.
        if !tied.is_finite() || tied <= 0.5 {
            return None;
        }
        let weight = if taught == word { 1.0 } else { OTHER_FORM };
        let example = uses.iter().min_by_key(|u| {
            let sentence = &self.sentences[u.sentence as usize];
            let length = self.str(sentence.text).split(' ').count();
            (
                u.words != worded || u.taught != taught,
                length > EXAMPLE_WORDS,
                sentence.rank,
                length,
                u.sentence,
            )
        })?;
        let mut form: Vec<&str> = if be { vec!["be"] } else { Vec::new() };
        form.extend(worded.iter().map(|&w| {
            if w == TAUGHT {
                taught
            } else {
                words.at(w).text.as_str()
            }
        }));
        Some(Ranked {
            form: form.join(" "),
            sentence: example.sentence,
            texts,
            score: texts as f64 * tied.min(MOST_TIED) * weight,
            key,
        })
    }

    fn numbers(&self, hidden: &HashSet<String>) -> HashSet<u32> {
        hidden.iter().filter_map(|k| self.find_key(k)).collect()
    }

    fn phrase(
        &self,
        word: &str,
        lex: Option<&Lexicon>,
        hidden: &HashSet<u32>,
    ) -> Option<CommonPhrase> {
        let best = self.ranked(word, lex, hidden).into_iter().next()?;
        let n = best.sentence;
        Some(CommonPhrase {
            form: best.form,
            example: RealExample {
                source: self.source(n),
                key: self.key(n),
                text: self.str(self.sentences[n as usize].text).to_string(),
                kind: ExampleKind::Sentence,
                label: self.label(n),
                credit: Some(self.credit(n)),
                word: Some(word.to_string()),
                note: true,
                ..RealExample::default()
            },
        })
    }

    /// For each gap of a set, the other words of the set that the corpora have there, by their
    /// place in it.
    fn also_fits(&self, set: &[Pair]) -> AlsoFits {
        let gaps: Vec<Gap> = set.iter().map(|p| Gap::of(self, &p.gap)).collect();
        let mut out = vec![Vec::new(); set.len()];
        for (other, pair) in set.iter().enumerate() {
            let (sentences, forms) = self.sentences_with(&pair.answer, &HashSet::new());
            let printed: Vec<Vec<String>> = tokens(&pair.answer)
                .into_iter()
                .map(|(_, _, word)| vec![word])
                .collect();
            let mut texts: Vec<HashSet<u64>> = vec![HashSet::new(); set.len()];
            for n in sentences {
                let text = self.str(self.sentences[n as usize].text);
                let all = tokens(text);
                for (own, gap) in gaps.iter().enumerate() {
                    if own == other || texts[own].len() >= gap.sure {
                        continue;
                    }
                    // 「be ______ by」 takes 「reduced」, but not 「reduce」.
                    let forms = if gap.before.is_empty() {
                        &forms
                    } else {
                        &printed
                    };
                    if gap.takes(text, &all, forms) {
                        texts[own].insert(self.text_no(n));
                    }
                }
            }
            for (own, gap) in gaps.iter().enumerate() {
                // The same words around two gaps need no sentence.
                let alike = set[own].gap == pair.gap || set[own].answer == pair.answer;
                if own != other && (alike || texts[own].len() >= gap.sure) {
                    out[own].push(other);
                }
            }
        }
        out
    }
}

impl Words<'_> {
    /// Whether the words before and after the word taught make a phrase with it.
    fn makes_a_phrase(&self, l: &[u32], r: &[u32], forms: &[Vec<String>], taught: &str) -> bool {
        let part = |w: &u32| self.at(*w).part;
        let place = |w: &u32| matches!(part(w), Part::Oneself | Part::Ones | Part::Someone);
        // It begins and ends with a word that says something.
        if l.first()
            .is_some_and(|w| place(w) || part(w) == Part::Article)
            || r.last()
                .is_some_and(|w| matches!(part(w), Part::Article | Part::Ones | Part::Someone))
        {
            return false;
        }
        let text = |w: &u32| self.at(*w).text.as_str();
        if [l.first(), l.last()]
            .into_iter()
            .flatten()
            .any(|w| text(w) == "to")
        {
            return false;
        }
        let content = |list: &[u32]| list.iter().filter(|w| self.is_content(**w)).count();
        if content(l) > 0 && content(r) > 0 || content(l) + content(r) > 2 {
            return false;
        }
        // Another verb after it: 「the neighbor looked」.
        if r.first()
            .is_some_and(|w| self.is_content(*w) && self.at(*w).bent)
        {
            return false;
        }
        // Who does it, before a verb: 「the hurricane destroyed」, 「countries depend」.
        if let Some(who) = l.last().filter(|w| self.is_content(**w)) {
            let past = forms.len() == 1
                && !taught.ends_with("ing")
                && !taught.ends_with('s')
                && inflection_candidates(taught, false)
                    .iter()
                    .any(|b| forms[0].contains(b));
            let plural = text(who).ends_with('s') && self.at(*who).base != self.places[text(who)];
            if past && !text(who).ends_with("ly") || plural && !taught.ends_with('s') {
                return false;
            }
        }
        true
    }
}

/// What stands beside a gap, on each side from the gap outwards.
struct Gap {
    before: Vec<Wanted>,
    after: Vec<Wanted>,
    /// Texts another word must stand there in. A preposition follows many words by chance.
    sure: usize,
}

enum Wanted {
    /// One of these; 「the」 or 「my」 may come first.
    Word(Vec<String>),
    /// Any 「the」 or 「my」.
    Determiner,
    /// Any 「him」 or 「himself」.
    Place(Part),
}

impl Gap {
    fn of(corpus: &Corpus, gap: &str) -> Gap {
        let (before, after) = gap.split_once(BLANK).unwrap_or((gap, ""));
        let words = |text: &str| -> Vec<String> { tokens(text).into_iter().map(|t| t.2).collect() };
        let says = |word: &String| word == "be" || part(word) == Part::Content;
        // As far as its content word, or else its preposition.
        let side = |words: Vec<String>| -> Vec<Wanted> {
            let preposition = |word: &String| part(word) == Part::Preposition;
            let far = words.iter().position(says);
            let far = far.or_else(|| words.iter().position(preposition));
            words[..far.map_or(0, |i| i + 1)]
                .iter()
                .map(|word| match part(word) {
                    Part::Article | Part::Ones => Wanted::Determiner,
                    p @ (Part::Someone | Part::Oneself) => Wanted::Place(p),
                    _ if word == "be" => Wanted::Word(BE.map(str::to_string).to_vec()),
                    Part::Content => Wanted::Word(corpus.vocabulary.word(word, false)),
                    _ => Wanted::Word(vec![word.clone()]),
                })
                .collect()
        };
        let (mut before, after) = (words(before), words(after));
        before.reverse();
        let sure = if before.iter().chain(&after).any(says) {
            1
        } else {
            MIN_TEXTS
        };
        Gap {
            before: side(before),
            after: side(after),
            sure,
        }
    }

    /// Whether a word with these `forms` stands in the sentence as in the gap.
    fn takes(&self, text: &str, all: &[(usize, usize, String)], forms: &[Vec<String>]) -> bool {
        let joined = |i: usize| {
            all.get(i + 1)
                .is_some_and(|next| &text[all[i].1..next.0] == " ")
        };
        // `at`: the next word outwards; `join`: whether only a space is before it.
        let has = |wanted: &[Wanted], at: &dyn Fn(usize) -> Option<usize>| {
            let mut step = 0;
            wanted.iter().all(|w| {
                let Some(mut i) = at(step) else { return false };
                step += 1;
                let determiner = |i: usize| matches!(part(&all[i].2), Part::Article | Part::Ones);
                match w {
                    Wanted::Place(p) => part(&all[i].2) == *p,
                    Wanted::Determiner => determiner(i),
                    Wanted::Word(words) => {
                        if determiner(i) {
                            let Some(next) = at(step) else { return false };
                            step += 1;
                            i = next;
                        }
                        words.contains(&all[i].2)
                    }
                }
            })
        };
        let last = forms.len() - 1;
        (0..all.len().saturating_sub(last)).any(|from| {
            let to = from + last;
            let here = (from..=to)
                .zip(forms)
                .all(|(i, forms)| forms.contains(&all[i].2) && (i == to || joined(i)));
            here && has(&self.before, &|step| {
                let i = from.checked_sub(step + 1)?;
                (i..from).all(joined).then_some(i)
            }) && has(&self.after, &|step| {
                let i = to + step + 1;
                (to..i).all(joined).then_some(i)
            })
        })
    }
}

/// The best phrase of each word; `None` for a word the corpora have none for.
pub(in crate::worksheet::examples) fn phrases(
    words: &[String],
    lex: Option<&Lexicon>,
    hidden: &HashSet<String>,
) -> Vec<Option<CommonPhrase>> {
    let corpus = &*super::CORPUS;
    let hidden = corpus.numbers(hidden);
    words
        .iter()
        .map(|word| corpus.phrase(word, lex, &hidden))
        .collect()
}

/// [`Corpus::also_fits`] of each set.
pub(in crate::worksheet::examples) fn also_fit(sets: &[Vec<Pair>]) -> Vec<AlsoFits> {
    sets.iter()
        .map(|set| super::CORPUS.also_fits(set))
        .collect()
}

#[cfg(test)]
mod tests;
