//! A small file of the bundled file's own shape.

use super::*;

const DATA: &str = "\
T\t12\tCK\t2\tI never waste food.
T\t10\tCK\t3\tDon't waste my time.
T\t11\tAnn\t0\tThe wasteful pipes are gone.
T\t13\tAnn\t0\tDon't waste my time!
G\tGUM_news_x\tPipes mended\tWikinews\thttps://en.wikinews.org/wiki/Pipes\tCC BY 2.5
S\t4\tThe town will not waste water now.
C\tThe old pipes leaked for years.
X
S\t1\tNobody wants to waste it.
G\tGUM_academic_y\tOn water\tA. One, B. Two and C. Three\thttps://www.mdpi.com/y\tCC BY 4.0
C\tWater is dear.
S\t5\tCities waste much of it.
";

fn search(word: &str, hidden: &[&str]) -> Vec<ShelfHits> {
    let hidden = hidden.iter().map(|k| k.to_string()).collect();
    Corpus::parse(DATA).search(&Query::word(word), None, &hidden)
}

fn keys(shelf: &ShelfHits) -> Vec<&str> {
    shelf.hits.iter().map(|h| h.key.as_str()).collect()
}

#[test]
fn the_word_comes_before_its_family_then_the_better_example() {
    let shelves = search("waste", &[]);
    assert_eq!(shelves[0].shelf, Shelf::Daily);
    // 13 has the letters of 10, which is earlier but ranked worse.
    assert_eq!(
        keys(&shelves[0]),
        ["tatoeba:13", "tatoeba:12", "tatoeba:11"]
    );
    assert_eq!(
        keys(&shelves[1]),
        [
            "gum:GUM_news_x:4",
            "gum:GUM_news_x:1",
            "gum:GUM_academic_y:2"
        ]
    );
}

#[test]
fn a_document_gives_its_neighbours_up_to_what_was_left_out() {
    let shelves = search("waste", &[]);
    let [after_gap, first, academic] = &shelves[1].hits[..] else {
        panic!("three hits");
    };
    assert_eq!((&after_gap.before, &after_gap.after), (&None, &None));
    assert_eq!(first.before, None);
    assert_eq!(
        first.after.as_deref(),
        Some("The old pipes leaked for years.")
    );
    assert_eq!(academic.before.as_deref(), Some("Water is dear."));
    assert_eq!(first.label, "“Pipes mended”, Wikinews, CC BY 2.5");
    assert_eq!(
        academic.label,
        "A. One et al., “On water”, mdpi.com, CC BY 4.0"
    );
}

#[test]
fn a_hidden_sentence_is_never_a_hit() {
    let shelves = search("waste", &["tatoeba:13", "gum:GUM_news_x:4", "gone:1"]);
    assert_eq!(
        keys(&shelves[0]),
        ["tatoeba:12", "tatoeba:10", "tatoeba:11"]
    );
    assert_eq!(shelves[1].hits.len(), 2);
}

#[test]
fn a_shelf_lists_so_many_and_counts_the_rest() {
    let data: String = (0..30)
        .map(|i| format!("T\t{i}\tCK\t0\tWe waste {i} cups.\n"))
        .collect();
    let shelves = Corpus::parse(&data).search(&Query::word("waste"), None, &HashSet::new());
    assert_eq!((shelves[0].hits.len(), shelves[0].more), (MOST_HITS, 6));
}

#[test]
fn a_key_names_one_sentence() {
    let corpus = Corpus::parse(DATA);
    for n in 0..corpus.sentences.len() as u32 {
        assert_eq!(corpus.find_key(&corpus.key(n)), Some(n));
    }
    for unknown in [
        "tatoeba:010",
        "tatoeba:9",
        "gum:GUM_news_x:2",
        "gum:GUM_news_x:0",
        "gum:nothing:1",
        "",
    ] {
        assert_eq!(corpus.find_key(unknown), None, "{unknown}");
    }
}

#[test]
fn a_public_domain_text_asks_for_no_name() {
    let data = "G\tg\tA speech\tNancy Pelosi\thttps://www.speaker.gov/s\tPublic domain\n\
                S\t0\tWe waste nothing.\n";
    let corpus = Corpus::parse(data);
    let credit = corpus.credit(0);
    assert_eq!((credit.attribution, credit.licence_url), (false, None));
    assert_eq!(
        corpus.label(0),
        "Nancy Pelosi, “A speech”, speaker.gov, public domain"
    );
}

#[test]
fn the_whole_file_parses() {
    assert!(CORPUS.tatoeba > 100_000, "{}", CORPUS.tatoeba);
    assert!(CORPUS.sentences.len() - CORPUS.tatoeba > 1_000);
    for d in &CORPUS.documents {
        assert!(licence_url(&d.licence).is_some() || d.licence == PUBLIC_DOMAIN);
    }
}
