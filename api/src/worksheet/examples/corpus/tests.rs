//! A small file of the bundled file's own shape.

use super::*;

const DATA: &str = "\
T\t12\tCK\t2\tI never waste food.
T\t10\tCK\t3\tDon't waste my time.
T\t11\tAnn\t0\tThe wasteful pipes are gone.
T\t13\tAnn\t0\tDon't waste my time!
G\tgum\tGUM_news_x\tPipes mended\tWikinews\thttps://en.wikinews.org/wiki/Pipes\tCC BY 2.5
S\t4\tThe town will not waste water now.
C\tThe old pipes leaked for years.
X
S\t1\tNobody wants to waste it.
G\tgum\tGUM_academic_y\tOn water\tA. One, B. Two and C. Three\thttps://www.mdpi.com/y\tCC BY 4.0
C\tWater is dear.
S\t5\tCities waste much of it.
G\tglobal_voices\t832660\tSaving water\tAnn Lee\thttps://globalvoices.org/2024/01/02/saving-water/\tCC BY 3.0
S\t6\tFarms waste water too.
G\tvoa\t7040276\tMoon Crew Named\tVOA Learning English\thttps://learningenglish.voanews.com/a/moon-crew-named/7040276.html\tPublic domain
S\t7\tRockets waste much fuel.
G\tgutenberg\t11\tAlice's Adventures in Wonderland\tLewis Carroll\thttps://www.gutenberg.org/ebooks/11\tPublic domain
C\tAlice sighed wearily.
S\t2\tI think you might waste less time.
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
            "gum:GUM_academic_y:2",
            "global_voices:832660:1",
            "voa:7040276:1"
        ]
    );
    assert_eq!(keys(&shelves[2]), ["gutenberg:11:2"]);
    let order: Vec<Shelf> = shelves.iter().map(|s| s.shelf).collect();
    assert_eq!(order, [Shelf::Daily, Shelf::Articles, Shelf::Stories]);
}

#[test]
fn a_global_voices_label_links_the_post_and_a_book_is_public_domain() {
    let shelves = search("waste", &[]);
    let post = &shelves[1].hits[3];
    assert_eq!(post.source, RealSource::GlobalVoices);
    assert_eq!(
        post.label,
        "Ann Lee, “Saving water”, Global Voices (globalvoices.org/?p=832660), CC BY 3.0"
    );
    let credit = post.credit.as_ref().unwrap();
    assert_eq!(credit.site, "Global Voices");
    assert_eq!(
        credit.url,
        "https://globalvoices.org/2024/01/02/saving-water/"
    );
    assert_eq!(
        credit.licence_url.as_deref(),
        Some("https://creativecommons.org/licenses/by/3.0/")
    );

    let book = &shelves[2].hits[0];
    assert_eq!(book.source, RealSource::Gutenberg);
    assert_eq!(
        book.label,
        "Lewis Carroll, “Alice's Adventures in Wonderland”, gutenberg.org, public domain"
    );
    assert_eq!(book.before.as_deref(), Some("Alice sighed wearily."));
    assert!(!book.credit.as_ref().unwrap().attribution);
    // The context around the examples is never a hit.
    assert!(search("wearily", &[]).iter().all(|s| s.hits.is_empty()));
}

#[test]
fn a_voa_article_is_public_domain_and_still_asks_for_credit() {
    let shelves = search("waste", &[]);
    let article = &shelves[1].hits[4];
    assert_eq!(article.source, RealSource::Voa);
    assert_eq!(
        article.label,
        "“Moon Crew Named”, VOA Learning English (learningenglish.voanews.com/a/7040276.html), public domain"
    );
    let credit = article.credit.as_ref().unwrap();
    assert_eq!(credit.site, "VOA Learning English");
    assert_eq!(
        credit.url,
        "https://learningenglish.voanews.com/a/moon-crew-named/7040276.html"
    );
    assert_eq!((credit.attribution, &credit.licence_url), (true, &None));
}

#[test]
fn a_document_gives_its_neighbours_up_to_what_was_left_out() {
    let shelves = search("waste", &[]);
    let [after_gap, first, academic, _, _] = &shelves[1].hits[..] else {
        panic!("five hits");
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
    let shelves = search(
        "waste",
        &[
            "tatoeba:13",
            "gum:GUM_news_x:4",
            "global_voices:832660:1",
            "voa:7040276:1",
            "gutenberg:11:2",
            "gone:1",
        ],
    );
    assert_eq!(
        keys(&shelves[0]),
        ["tatoeba:12", "tatoeba:10", "tatoeba:11"]
    );
    assert_eq!(shelves[1].hits.len(), 2);
    assert!(shelves[2].hits.is_empty());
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
fn documents_of_equal_examples_take_turns() {
    let book = |name: &str, first: &str| {
        format!(
            "G\tgutenberg\t{name}\tBook {name}\tAnn\thttps://www.gutenberg.org/ebooks/{name}\tPublic domain\n\
             {first}S\t0\tWe waste {name} cups.\nS\t0\tWe waste {name} hats.\nS\t1\tWe waste {name} pens.\n"
        )
    };
    let corpus = Corpus::parse(&(book("7", "X\n") + &book("8", "")));
    let shelves = corpus.search(&Query::word("waste"), None, &HashSet::new());
    assert_eq!(
        keys(&shelves[2]),
        [
            "gutenberg:8:1",
            "gutenberg:7:2",
            "gutenberg:8:2",
            "gutenberg:7:3",
            "gutenberg:8:3",
            "gutenberg:7:4"
        ]
    );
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
        "gum:832660:1",
        "global_voices:GUM_news_x:1",
        "gutenberg:11:1",
        "gutenberg:11:02",
        "",
    ] {
        assert_eq!(corpus.find_key(unknown), None, "{unknown}");
    }
}

#[test]
fn a_public_domain_text_asks_for_no_name() {
    let data = "G\tgum\tg\tA speech\tNancy Pelosi\thttps://www.speaker.gov/s\tPublic domain\n\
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
fn a_key_says_its_dataset() {
    use RealSource::*;
    for source in [Exam, Tatoeba, Gum, GlobalVoices, Voa, Gutenberg] {
        assert_eq!(serde_json::to_value(source).unwrap(), source.name());
        assert_eq!(RealSource::named(source.name()), Some(source));
        assert_eq!(source_of(&format!("{}:1:2", source.name())), source);
    }
}

#[test]
fn the_whole_file_parses() {
    assert!(CORPUS.tatoeba > 100_000, "{}", CORPUS.tatoeba);
    assert!(CORPUS.sentences.len() - CORPUS.tatoeba > 1_000);
    for d in &CORPUS.documents {
        assert!(licence_url(&d.licence).is_some() || d.licence == PUBLIC_DOMAIN);
        assert!(!matches!(d.source, RealSource::Exam | RealSource::Tatoeba));
    }
    assert_eq!(CORPUS.named.len(), CORPUS.documents.len());
    for source in [
        RealSource::Gum,
        RealSource::GlobalVoices,
        RealSource::Voa,
        RealSource::Gutenberg,
    ] {
        assert!(CORPUS.documents.iter().any(|d| d.source == source));
    }
    for n in (0..CORPUS.sentences.len() as u32).step_by(997) {
        assert_eq!(CORPUS.find_key(&CORPUS.key(n)), Some(n));
    }
}
