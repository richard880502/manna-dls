//! Word families from a dictionary (waste, wasteful, wastefully), so which words belong
//! together never depends on the model.
//!
//! The bundled table is MorphyNet's English derivational table (CC BY-SA 3.0; see
//! `research/word-families/README.md`) with a short hand-written list of families it lacks.
//! Two words are of one family when they share a line of that list, or are at most two steps
//! apart in the table. Phrases and words with a hyphen or an apostrophe have no family.

use std::collections::HashMap;
use std::io::Read;
use std::sync::LazyLock;

use crate::vocabulary::inflection_candidates;

static DATA: &[u8] = include_bytes!("../data/word_families.txt.gz");

/// Words that end like an inflection and are not one (seed is not see + -ed).
pub(crate) const NOT_INFLECTED: [&str; 17] = [
    "bleed", "bred", "breed", "ceiling", "deed", "evening", "feed", "heed", "morning", "need",
    "news", "reed", "seed", "shed", "shred", "speed", "weed",
];

/// One step of the table, seen from one of its two words.
struct Link {
    other: u32,
    affix: u16,
    /// `other` is derived from this word (else this word is derived from `other`).
    down: bool,
    prefix: bool,
}

/// The table as a graph. Words are numbered in alphabetical order and kept in one string.
struct Table {
    text: String,
    /// Word `i` is `text[starts[i]..starts[i + 1]]`.
    starts: Vec<u32>,
    /// The links of word `i` are `links[firsts[i]..firsts[i + 1]]`.
    firsts: Vec<u32>,
    links: Vec<Link>,
    affixes: Vec<String>,
    /// (word, line of the hand-written list), sorted.
    families: Vec<(u32, u16)>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let mut data = String::new();
    flate2::read::GzDecoder::new(DATA)
        .read_to_string(&mut data)
        .expect("the bundled word-family table is valid gzip");
    Table::parse(&data)
});

impl Table {
    /// Panics on a line the build script would not write.
    fn parse(data: &str) -> Self {
        let mut words: Vec<&str> = Vec::new();
        for line in data.lines() {
            let fields = line.split(' ');
            match line.strip_prefix("= ") {
                Some(family) => words.extend(family.split(' ')),
                None => words.extend(fields.take(2)),
            }
        }
        words.sort_unstable();
        words.dedup();
        let id = |w: &str| words.binary_search(&w).expect("a word of the table") as u32;

        let mut affixes: Vec<String> = Vec::new();
        let mut affix_ids: HashMap<&str, u16> = HashMap::new();
        let mut steps: Vec<(u32, Link)> = Vec::new();
        let mut families: Vec<(u32, u16)> = Vec::new();
        let mut family = 0u16;
        for line in data.lines() {
            if let Some(members) = line.strip_prefix("= ") {
                families.extend(members.split(' ').map(|w| (id(w), family)));
                family += 1;
                continue;
            }
            let mut fields = line.split(' ');
            let (Some(base), Some(derived), Some(affix), Some(kind @ ("p" | "s")), None) = (
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
            ) else {
                panic!("not a table line: {line}");
            };
            let affix = *affix_ids.entry(affix).or_insert_with(|| {
                affixes.push(affix.to_string());
                (affixes.len() - 1) as u16
            });
            let (base, derived) = (id(base), id(derived));
            for (from, other, down) in [(base, derived, true), (derived, base, false)] {
                let prefix = kind == "p";
                let link = Link {
                    other,
                    affix,
                    down,
                    prefix,
                };
                steps.push((from, link));
            }
        }
        steps.sort_by_key(|(from, link)| (*from, link.other));
        families.sort_unstable();

        let mut text = String::with_capacity(words.iter().map(|w| w.len()).sum());
        let mut starts = Vec::with_capacity(words.len() + 1);
        let mut firsts = Vec::with_capacity(words.len() + 1);
        let mut at = 0;
        for (i, word) in words.iter().enumerate() {
            starts.push(text.len() as u32);
            text.push_str(word);
            firsts.push(at as u32);
            while at < steps.len() && steps[at].0 == i as u32 {
                at += 1;
            }
        }
        starts.push(text.len() as u32);
        firsts.push(at as u32);
        Table {
            text,
            starts,
            firsts,
            links: steps.into_iter().map(|(_, link)| link).collect(),
            affixes,
            families,
        }
    }

    fn word(&self, id: u32) -> &str {
        let i = id as usize;
        &self.text[self.starts[i] as usize..self.starts[i + 1] as usize]
    }

    fn id(&self, word: &str) -> Option<u32> {
        let (mut low, mut high) = (0, self.starts.len() as u32 - 1);
        while low < high {
            let mid = low + (high - low) / 2;
            match self.word(mid).cmp(word) {
                std::cmp::Ordering::Less => low = mid + 1,
                std::cmp::Ordering::Greater => high = mid,
                std::cmp::Ordering::Equal => return Some(mid),
            }
        }
        None
    }

    fn links(&self, id: u32) -> &[Link] {
        let i = id as usize;
        &self.links[self.firsts[i] as usize..self.firsts[i + 1] as usize]
    }

    fn lines_of(&self, id: u32) -> impl Iterator<Item = u16> + '_ {
        let from = self.families.partition_point(|&(w, _)| w < id);
        self.families[from..]
            .iter()
            .take_while(move |&&(w, _)| w == id)
            .map(|&(_, line)| line)
    }

    /// The word itself and the words it may be an inflection of, as far as the table knows
    /// them.
    fn forms(&self, word: &str) -> Vec<u32> {
        let mut out: Vec<u32> = self.id(word).into_iter().collect();
        if word.len() <= 3 || NOT_INFLECTED.contains(&word) {
            return out;
        }
        let bases: Vec<(String, u32)> = inflection_candidates(word, false)
            .into_iter()
            .filter_map(|b| self.id(&b).map(|id| (b, id)))
            .collect();
        for (base, id) in &bases {
            // hoped is hope, not hop; added is add, not ad.
            let longer = bases.iter().any(|(other, _)| {
                other
                    .strip_prefix(base.as_str())
                    .is_some_and(|rest| rest == "e" || (rest.len() == 1 && base.ends_with(rest)))
            });
            if !longer && !out.contains(id) {
                out.push(*id);
            }
        }
        out
    }

    /// Every word that may be [`Table::joined`] to `a`, and `a` itself; some are not.
    fn near(&self, a: u32) -> Vec<u32> {
        let mut out = vec![a];
        for line in self.lines_of(a) {
            out.extend(self.families.iter().filter(|f| f.1 == line).map(|f| f.0));
        }
        for first in self.links(a) {
            out.push(first.other);
            out.extend(self.links(first.other).iter().map(|second| second.other));
        }
        out
    }

    /// Same line of the hand-written list, or at most two steps apart in the table.
    fn joined(&self, a: u32, b: u32) -> bool {
        if self.lines_of(a).any(|x| self.lines_of(b).any(|y| x == y)) {
            return true;
        }
        let to_b = self.links(b);
        self.links(a).iter().any(|first| {
            first.other == b
                || to_b.iter().any(|second| {
                    // Two words that only share a word built from both (sky, ski: skier), or
                    // two prefixes on one base (income, outcome), are not one family.
                    let built_from_both = first.down && second.down;
                    let two_prefixes = !first.down && !second.down && first.prefix && second.prefix;
                    first.other == second.other && !built_from_both && !two_prefixes
                })
        })
    }
}

/// `word` in lower case, when it is a single word of letters.
fn single_word(word: &str) -> Option<String> {
    let single = !word.is_empty() && word.bytes().all(|b| b.is_ascii_alphabetic());
    single.then(|| word.to_ascii_lowercase())
}

/// Whether two words are of one family. Inflected forms count as their base word, so a word
/// and its own inflections are related too.
pub fn related(a: &str, b: &str) -> bool {
    let (Some(a), Some(b)) = (single_word(a), single_word(b)) else {
        return false;
    };
    let (first, second) = (TABLE.forms(&a), TABLE.forms(&b));
    first
        .iter()
        .any(|&x| second.iter().any(|&y| x == y || TABLE.joined(x, y)))
}

/// The table's numbers of the words `word` may be a form of. Words are [`related`] only when a
/// number here of one is a [`kin`] of the other.
pub fn forms(word: &str) -> Vec<u32> {
    single_word(word).map_or_else(Vec::new, |w| TABLE.forms(&w))
}

/// The numbers a relative of `word` may have among its [`forms`].
pub fn kin(word: &str) -> Vec<u32> {
    forms(word)
        .into_iter()
        .flat_map(|f| TABLE.near(f))
        .collect()
}

/// (prefix, base, suffix): one of the two affixes is set.
pub type Parts = (Option<&'static str>, &'static str, Option<&'static str>);

/// How the table builds `word` from a shorter one, for a support box ("un- + happy",
/// "waste + -ful"). With several ways, the one with the longest base.
pub fn parts(word: &str) -> Option<Parts> {
    let table: &'static Table = &TABLE;
    let id = table.id(&single_word(word)?)?;
    let link = table
        .links(id)
        .iter()
        .filter(|l| !l.down)
        // Ties go to the first in the alphabet.
        .max_by_key(|l| (table.word(l.other).len(), std::cmp::Reverse(l.other)))?;
    let base = table.word(link.other);
    let affix = table.affixes[usize::from(link.affix)].as_str();
    Some(if link.prefix {
        (Some(affix), base, None)
    } else {
        (None, base, Some(affix))
    })
}

// Dictionary lookup and worksheet diagram code drafted with meta-models/Muse-Glimmer-1.5-30B (#687).
static WORD_PARTS: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    include_str!("../data/word_parts.tsv")
        .lines()
        .filter_map(|line| {
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let (word, rest) = line.split_once('\t')?;
            if word.is_empty() {
                return None;
            }
            let (prefix, after_prefix) = rest.split_once('\t')?;
            let (root, suffix) = match after_prefix.split_once('\t') {
                Some((root, suffix)) => {
                    if suffix.contains('\t') {
                        return None;
                    }
                    (root, suffix)
                }
                None => (after_prefix, ""),
            };
            if root.is_empty() || (prefix.is_empty() && suffix.is_empty()) {
                return None;
            }
            Some((word, rest))
        })
        .collect()
});

pub(crate) fn diagram(word: &str) -> Option<String> {
    let entry = if word.bytes().all(|b| !b.is_ascii_uppercase()) {
        WORD_PARTS.get(word)?
    } else {
        let lowered = word.to_ascii_lowercase();
        WORD_PARTS.get(lowered.as_str())?
    };
    let (prefix, rest) = entry.split_once('\t')?;
    let (root, suffix) = match rest.split_once('\t') {
        Some((root, suffix)) => (root, Some(suffix)),
        None => (rest, None),
    };
    let mut out = String::with_capacity(entry.len() + 24);
    if !prefix.is_empty() {
        out.push_str("Prefix: ");
        out.push_str(prefix);
    }
    if !root.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str("Root: ");
        out.push_str(root);
    }
    if let Some(suffix) = suffix {
        if !suffix.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str("Suffix: ");
            out.push_str(suffix);
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

#[cfg(test)]
mod diagram_tests {
    #[test]
    fn devotion_mixed_case() {
        assert_eq!(
            super::diagram("DeVoTiOn"),
            Some("Prefix: de- (from)\nRoot: vot (vow)\nSuffix: -ion (makes a noun)".to_string())
        );
    }

    #[test]
    fn dread_is_none() {
        assert_eq!(super::diagram("dread"), None);
    }

    #[test]
    fn malformed_unknown_is_none() {
        assert_eq!(super::diagram(""), None);
        assert_eq!(super::diagram("unknown?!"), None);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// A word, then words of its family.
    const FAMILIES: &str = "
waste wasteful wasted wastefully
decide decision decisive indecisive decisively
create creation creative creator creativity
beauty beautiful beautifully beautify
important importance unimportant importantly
environment environmental environmentally environmentalist
pollute pollution pollutant polluted
protect protection protective protector
educate education educational educator
success successful succeed successfully
differ difference different differently
depend dependent independence independent dependence
communicate communication communicative
develop development developer
inform information informative
act action active activity actor
produce production product productive producer productivity
imagine imagination imaginative imaginary
electric electricity electrical electrician
science scientist scientific scientifically
strong strength strengthen
long length lengthen
wide width widen
high height
deep depth deepen
die death deadly dead
live life alive lively
choose choice
advise advice advisor
believe belief believable unbelievable
relieve relief
analyze analysis analytical analyst
explain explanation
describe description descriptive
explore exploration explorer
invite invitation
compete competition competitive competitor
recognize recognition recognizable
apply application applicant
responsible responsibility irresponsible responsibly
able ability unable disable disability
possible possibility impossible
legal illegal legally
honest honesty dishonest
happy happiness unhappy happily
friend friendly friendship unfriendly
danger dangerous endanger dangerously
courage courageous encourage encouragement discourage
nature natural naturally unnatural
nation national nationality international
economy economic economical economically economist
history historic historical historian
technology technological technologically
health healthy unhealthy
mystery mysterious
curious curiosity
generous generosity
poor poverty
perform performance performer
employ employment employee employer unemployment
govern government governor
";

    /// Look-alikes and shared prefixes that are not one family.
    const NOT_FAMILIES: &str = "
corner/corn moment/momentum number/numb universe/university press/express sent/sentence
rest/restaurant arrive/rival part/party sign/design late/latter organ/organize
author/authority secret/secretary miss/mission import/important awe/awful
hospital/hospitality station/stationary content/contentious person/personnel busy/business
hard/hardly port/sport passion/passive success/succession custom/customer even/event
form/inform meter/meteor general/generate commun/common polite/politics press/pressure
apart/apartment car/carpet cat/category pan/panic man/mandate bus/business ear/early
ten/tennis not/notice cap/captain count/country plan/planet treat/treaty mass/massage
war/warden pass/passenger vent/adventure quest/question minor/minister state/statue
content/contest apply/apple sum/summer butt/butter let/letter off/offer see/seed see/seeds
feed/fee flow/flower show/shower tow/tower ham/hamster earn/earnest cover/discover
ease/disease lease/release sign/resign search/research source/resource income/outcome
import/export sky/ski home/hope
";

    #[test]
    fn family_pairs_are_related() {
        let mut total = 0;
        let mut missing = Vec::new();
        for line in FAMILIES.trim().lines() {
            let mut words = line.split(' ');
            let head = words.next().unwrap();
            for other in words {
                total += 1;
                if !related(head, other) || !related(other, head) {
                    missing.push(format!("{head}/{other}"));
                }
            }
        }
        assert_eq!(total, 156);
        assert!(missing.len() <= 6, "not related: {missing:?}");
    }

    #[test]
    fn look_alikes_are_not_related() {
        let accepted: Vec<&str> = NOT_FAMILIES
            .split_whitespace()
            .filter(|pair| {
                let (a, b) = pair.split_once('/').unwrap();
                related(a, b) || related(b, a)
            })
            .collect();
        assert!(accepted.is_empty(), "related: {accepted:?}");
    }

    #[test]
    fn inflected_forms_count_as_their_base() {
        assert!(related("wasted", "wasteful"));
        assert!(related("Wasting", "WASTEFUL"));
        assert!(related("decides", "decisions"));
        assert!(related("studies", "student"));
        assert!(related("lives", "alive"));
        assert!(related("waste", "wasted"));
        assert!(!related("sentences", "sent"));
        assert!(!related("added", "advertisement"));
    }

    #[test]
    fn only_single_words_have_a_family() {
        for word in ["", "give up", "well-known", "don't", "café", "qzxv"] {
            assert!(!related(word, word), "{word}");
            assert!(parts(word).is_none(), "{word}");
        }
    }

    #[test]
    fn parts_of_a_word() {
        assert_eq!(parts("unhappy"), Some((Some("un"), "happy", None)));
        assert_eq!(parts("Wasteful"), Some((None, "waste", Some("ful"))));
        assert_eq!(parts("impossible"), Some((Some("im"), "possible", None)));
        assert_eq!(parts("disable"), Some((Some("dis"), "able", None)));
        assert_eq!(parts("teacher"), Some((None, "teach", Some("er"))));
        assert_eq!(parts("happiness"), Some((None, "happy", Some("ness"))));
        assert_eq!(parts("happy"), None);
        assert_eq!(parts("business"), None);
        assert_eq!(parts("army"), None);
    }

    #[test]
    fn the_whole_file_parses() {
        let mut text = String::new();
        flate2::read::GzDecoder::new(DATA)
            .read_to_string(&mut text)
            .unwrap();
        let families = text.lines().filter(|l| l.starts_with("= ")).count();
        let lines = text.lines().count() - families;
        assert!(lines > 170_000, "{lines}");
        assert_eq!(TABLE.links.len(), 2 * lines);
        for i in 0..TABLE.starts.len() as u32 - 1 {
            assert_eq!(TABLE.id(TABLE.word(i)), Some(i));
        }
    }
}
