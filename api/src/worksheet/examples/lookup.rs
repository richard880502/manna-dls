//! The words a search looks through, by what they may be a form of. Comparing each of some
//! fifty thousand with every word asked for took most of a search's time.

use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::vocabulary::{inflection_candidates, irregular_verb_bases};
use crate::word_family;
use crate::worksheet::checks::pattern_words::{is_closed_word, is_fixed_word};
use crate::worksheet::checks::sheet_text::same_word;

pub struct Lookup {
    words: Vec<Box<str>>,
    /// (hash of the word or of what it may be a form of, its place), sorted.
    bases: Vec<(u64, u32)>,
    /// (number of a form in the family table, place of the word), sorted.
    forms: Vec<(u32, u32)>,
}

fn hash(word: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    word.hash(&mut hasher);
    hasher.finish()
}

fn places<K: Ord + Copy>(list: &[(K, u32)], key: K) -> impl Iterator<Item = u32> + '_ {
    let from = list.partition_point(|(k, _)| *k < key);
    list[from..]
        .iter()
        .take_while(move |(k, _)| *k == key)
        .map(|(_, place)| *place)
}

impl Lookup {
    pub fn new<S: Into<Box<str>>>(words: impl IntoIterator<Item = S>) -> Self {
        let words: Vec<Box<str>> = words.into_iter().map(Into::into).collect();
        let (mut bases, mut forms) = (Vec::new(), Vec::new());
        for (place, word) in (0..).zip(&words) {
            bases.push((hash(word), place));
            if let Some(owner) = word.strip_suffix("'s") {
                bases.push((hash(owner), place));
            }
            let of = inflection_candidates(word, false);
            bases.extend(of.iter().map(|base| (hash(base), place)));
            forms.extend(word_family::forms(word).into_iter().map(|f| (f, place)));
        }
        bases.sort_unstable();
        bases.shrink_to_fit();
        forms.sort_unstable();
        forms.shrink_to_fit();
        Lookup {
            words,
            bases,
            forms,
        }
    }

    /// The words at `places` that `accepts` takes: what is looked up only narrows them down.
    fn pick(&self, places: BTreeSet<u32>, accepts: impl Fn(&str) -> bool) -> Vec<String> {
        places
            .into_iter()
            .map(|place| &*self.words[place as usize])
            .filter(|word| accepts(word))
            .map(str::to_string)
            .collect()
    }

    fn with_base<'a>(&'a self, base: &str) -> impl Iterator<Item = u32> + 'a {
        places(&self.bases, hash(base))
    }

    /// The words that are `word` in any form, or, with `family`, a relative of it.
    pub fn word(&self, word: &str, family: bool) -> Vec<String> {
        let mut near: BTreeSet<u32> = self.with_base(word).collect();
        for base in inflection_candidates(word, false) {
            near.extend(self.with_base(&base));
        }
        if family {
            for kin in word_family::kin(word) {
                near.extend(places(&self.forms, kin));
            }
        }
        self.pick(near, |w| {
            same_word(w, word) || family && word_family::related(word, w)
        })
    }

    /// The words that may stand for the fixed word `word` of a pattern.
    pub fn fixed_word(&self, word: &str) -> Vec<String> {
        let near = if is_closed_word(word) {
            (0..self.words.len() as u32).collect()
        } else {
            let bases = irregular_verb_bases(word);
            self.with_base(word)
                .chain(bases.into_iter().flat_map(|base| self.with_base(base)))
                .collect()
        };
        self.pick(near, |w| is_fixed_word(w, word))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everyday words with their forms and relatives, look-alikes, and what is no word.
    fn vocabulary() -> Vec<&'static str> {
        include_str!("lookup_words.txt")
            .split_whitespace()
            .collect()
    }

    #[test]
    fn it_finds_what_comparing_every_word_finds() {
        let all = vocabulary();
        let lookup = Lookup::new(all.iter().copied());
        // Every one takes a minute.
        for &word in all
            .iter()
            .step_by(11)
            .chain(&["had", "is", "found", "waste", "to"])
        {
            for family in [false, true] {
                let compared: Vec<&str> = all
                    .iter()
                    .copied()
                    .filter(|w| same_word(w, word) || family && word_family::related(word, w))
                    .collect();
                assert_eq!(lookup.word(word, family), compared, "{word} {family}");
            }
            let compared: Vec<&str> = all
                .iter()
                .copied()
                .filter(|w| is_fixed_word(w, word))
                .collect();
            assert_eq!(lookup.fixed_word(word), compared, "{word} fixed");
        }
    }
}
