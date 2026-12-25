#!/usr/bin/env python3
"""Builds api/data/example_sentences.tsv.gz: the example sentences teachers can search (#674).

usage: python3 -I build.py RAW_DIR SYLLABLES.txt.gz OUT.tsv.gz

RAW_DIR has tatoeba/eng_sentences_detailed.tsv.bz2, tatoeba/eng_sentences_in_lists.tsv.bz2,
gum/en_gum-ud-{train,dev,test}.conllu, global_voices/posts/*.json (fetch_global_voices.py) and
gutenberg/<number>.txt. The texts are never changed: a sentence is kept as it is or left out. The
same inputs give the same bytes. See README.md for what is kept and why.
"""
import bz2
import collections
import gzip
import html
import io
import json
import multiprocessing
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).parent
PROOFREAD_LIST = "907"
# How many sentences a word, a common pair of words and a frame get.
TATOEBA_QUOTA = {"w": 20, "p": 6, "f": 60}
ARTICLES_QUOTA = {"w": 12, "p": 2, "f": 40}
STORIES_QUOTA = {"w": 10, "p": 2, "f": 40}
FEWEST, MOST = 5, 18
MOST_DOCUMENT = 30
FEWEST_DOCUMENT = 6
WORD = re.compile(r"[A-Za-z]+(?:['’][A-Za-z]+)*")
# A whole sentence of plain characters.
PLAIN = re.compile(r"^[\"“]?[A-Z][A-Za-z0-9 ,;:'’\"“”$%&.?!–—-]*[.?!][\"”]?$")
SEVERAL = re.compile(r"[.?!][\"”]? +[\"“]?[A-Z]")
# Genres of UD GUM that are CC BY or in the public domain, and written in sentences.
GENRES = {
    "academic": "CC BY 4.0",
    "textbook": "CC BY 4.0",
    "news": "CC BY 2.5",
    "interview": "CC BY 2.5",
    "speech": "Public domain",
}
# Documents about sex, a contested religion, a child's death, campaigns and parties.
NOT_FOR_CLASS = {
    "GUM_interview_" + name for name in ("dungeon", "cocktail", "peres", "chomsky", "hill", "libertarian")
} | {
    "GUM_news_" + name for name in ("defector", "hackers", "imprisoned", "korea", "election", "homeopathic")
} | {
    "GUM_speech_" + name for name in ("floyd", "remarks", "trump", "impeachment", "maiden")
}
# Slips in GUM's own credits, corrected before they are printed on a sheet.
CREDIT_SLIPS = (
    ("richardnixon", "Richard Nixon"),
    ("Inaugural Adress Ronald Reagan", "Inaugural Address"),
    ("Emma Mardsen", "Emma Marsden"),
    (" (see URL)", ""),
    (" ,", ","),
    (",and", ", and"),
)
# Speeches: only works of the United States government, which are in the public domain.
SPEECH_SITES = ("presidency.ucsb.edu", "congress.gov", "speaker.gov", "whitehouse.gov")
# Names that are looked up like words.
HOME = {"taiwan", "taiwanese", "taipei"}
# Fine to read, but not the first choice for a class.
GRIM = re.compile(
    r"\b(kill|murder|gun|shoot|shot|bomb|blood|dead|die[ds]?\b|death|corpse|drunk|beer|wine|whisk|vodka"
    r"|drugs?\b|jail|prison|arrest|divorc|stab|weapon|cigar|smok|gambl|kiss|girlfriend|boyfriend"
    r"|crime|criminal|steal|stole|rob|thief|cancer|funeral|threat|punch|slap|beat)",
    re.I,
)
# Words of two parts apart, as sentence patterns have them.
FRAMES = [
    ("so", "that"), ("such", "that"), ("too", "to"), ("enough", "to"), ("not", "but"),
    ("only", "but"), ("both", "and"), ("either", "or"), ("neither", "nor"), ("whether", "or"),
    ("not", "until"), ("no", "than"), ("more", "than"), ("less", "than"), ("as", "as"),
    ("the", "the"), ("if", "would"), ("if", "will"), ("had", "would"), ("unless", "will"),
    ("it", "that"), ("it", "to"), ("it", "who"), ("find", "it"), ("found", "it"),
    ("make", "it"), ("made", "it"), ("what", "is"), ("would", "rather"), ("prefer", "to"),
    ("spend", "ing"), ("used", "to"), ("no", "matter"), ("by", "the time"), ("although", ","),
    ("even", "though"), ("hardly", "when"), ("scarcely", "when"), ("sooner", "than"),
    ("from", "ing"), ("prevent", "from"), ("keep", "from"), ("stop", "from"), ("regard", "as"),
    ("think", "of"), ("rather", "than"), ("instead", "of"), ("since", "have"), ("wish", "were"),
    ("wish", "had"), ("as if", "were"), ("the more", "the"), ("not", "because"),
]


class Blocked:
    """The lines of blocked.txt: words, beginnings of words, and expressions."""

    def __init__(self, path):
        words, starts, rest = set(), [], []
        for line in path.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            if re.fullmatch(r"[a-z]+", line):
                words.add(line)
            elif re.fullmatch(r"[a-z]+\*", line):
                starts.append(line[:-1])
            else:
                rest.append(line[:-1] + r"\w*" if re.fullmatch(r"[\w' -]+\*", line) else line)
        self.words, self.starts = words, tuple(starts)
        self.rest = re.compile(r"(?<![\w'-])(?:" + "|".join(rest) + r")(?![\w-])")

    def __call__(self, text):
        text = text.lower().replace("’", "'")
        return any(
            w in self.words or w.startswith(self.starts) for w in re.findall(r"[a-z]+", text)
        ) or bool(self.rest.search(text))


BLOCKED = Blocked(HERE / "blocked.txt")


def tokens(text):
    return [w.lower().replace("’", "'") for w in WORD.findall(text)]


def usable(text, words, most, fewest=FEWEST):
    return (
        fewest <= len(words) <= most
        and PLAIN.match(text) is not None
        and ".." not in text
        and text.count('"') % 2 == 0
        and re.fullmatch(r"([^“”]*“[^“”]*”)*[^“”]*", text) is not None
        and not re.search(r"[A-Z]{4,}", text)
        and not BLOCKED(text)
    )


def one_good(text):
    return SEVERAL.search(text) is None and usable(text, tokens(text), MOST)


# A full stop after these ends no sentence.
SHORT = re.compile(
    r"(?:\b(?:Mr|Mrs|Ms|Dr|St|Rs|Prof|Rev|Hon|Capt|Col|Gen|Lt|Sen|Gov|Jr|Sr|vs|No|Nos|Vol|Fig|pp?|ca?|approx|Inc|Ltd"
    r"|Co|Corp|Dept|Univ|Assn|Ave|Blvd|Rd|Mt|Ft|e\.g|i\.e|cf|al|Jan|Feb|Mar|Apr|Jun|Jul|Aug|Sept?|Oct|Nov|Dec)"
    r"|\b[A-Za-z]|\b[A-Z]\.[A-Z])\.$"
)
SENTENCE_END = re.compile(r"[.?!][\"”’')\]]*(?= +[\"“‘(\[]?[A-Z0-9])")


def sentences(paragraph):
    """The sentences of a paragraph, as they stand."""
    at = 0
    for m in SENTENCE_END.finditer(paragraph):
        if not SHORT.search(paragraph[at:m.start() + 1]):
            yield paragraph[at:m.end()].strip()
            at = m.end()
    if paragraph[at:].strip():
        yield paragraph[at:].strip()


# The books, all by authors who died before 1950: in the public domain in Taiwan and the United States.
BOOKS = {
    11: ("Alice's Adventures in Wonderland", "Lewis Carroll"),
    45: ("Anne of Green Gables", "L. M. Montgomery"),
    55: ("The Wonderful Wizard of Oz", "L. Frank Baum"),
    113: ("The Secret Garden", "Frances Hodgson Burnett"),
    271: ("Black Beauty", "Anna Sewell"),
    289: ("The Wind in the Willows", "Kenneth Grahame"),
    514: ("Little Women", "Louisa May Alcott"),
    902: ("The Happy Prince and Other Tales", "Oscar Wilde"),
    1661: ("The Adventures of Sherlock Holmes", "Arthur Conan Doyle"),
    1874: ("The Railway Children", "E. Nesbit"),
}


# What books of a hundred years ago say of other peoples, of women, and of beating and poisons.
DATED = re.compile(
    r"\b(native (servants?|bearers?|women|men|people|boys?)|natives|(a|the) (native|black)(?=[.,;!?’ ]*$|’s|'s)|blacks"
    r"|savages?|heathens?|gyps\w+|chinam[ae]n|irishm[ae]n|scotchm[ae]n|frenchm[ae]n|negro\w*|colou?red (man|men|woman|people)"
    r"|white (man|men|people)|papists?|ayahs?|salaam\w*|rajahs?|hindoos?|hottentots?|lascars?|turks?\b(?!ey)|jews?"
    r"|foreigners?|half-caste|wench|dunce|opium|cocaine|morphine|flog\w*|poison\w*|murder\w*|suicide|hanged|corpse"
    r"|thrash\w*|whipping|whip (a|the|her|him|you) (child|girl|boy)|orphan asylum|lunatics?|feminine|womanly|unwomanly"
    r"|(a|any) (woman|girl) (can|should|must|ought|is|never|always)|(the|all|most) (women|girls) (are|is|can|should|must))\b",
    re.I,
)
# Speech spelt as it sounds, and dashes and stress as typewriters had them.
SPELT = re.compile(
    r"--|_|\b(tha|thee|thou|thy|ain[’']t|yer|ye|nowt|summat|wot|afore|shan|dunno|haf|fust|hev|jes|kak|dinn|oop|ennyworth"
    r"|astar|kerwollowps|graidelest|muffings|punchtuation|mortyfied|bequeethe|mashay|testiment|tuddy|lessin|nargerie"
    r"|effalunt|effacious|blarnerying|mismanagment|nyang|brekker|lawk|significating|comprenny|cloop|rung the"
    r"|creeters?|bein|mester|weeny|cagey|cette|jeune|jolie|vous|salle"
    r"|frere|allumettes|bubchen|bedeuten|zeiten|madamoiselle|chasseed"
    r"|(they|we|you) was|(he|she|it) don[’']t|them (words|things|boys|girls)|me (wants?|loves?))\b"
    # Cut endings (goin') but for a plural's, cut beginnings ('em), and cuts elsewhere (p'ison).
    r"|\b\w{1,8}(?<!s)[’'](?![\w”\"])|(?<!\w)[’']\w|\w[’'](?!(s|t|d|ll|re|ve|m|clock)\b)\w",
    re.I,
)

# Lines of verse run together.
VERSE = re.compile(r"[a-z,;:—] (And|The|Which|Some|My|But|With|When|For|All|By|That|To|In|Its|Said|Or|Of|On|A|Dim|Then) [a-z]")


def gutenberg(raw):
    """The books, without what Project Gutenberg wrote around them."""
    for number, (title, author) in BOOKS.items():
        text = (raw / f"gutenberg/{number}.txt").read_text(encoding="utf-8-sig")
        text = text.split("*** START OF", 1)[1].split("\n", 1)[1].split("*** END OF", 1)[0]
        lines = []
        for paragraph in re.split(r"\n\s*\n", text):
            paragraph = " ".join(paragraph.split())
            # Verse, headings and lists are set line by line; they end without a full stop.
            if re.search(r"[.?!][\"”’')]*$", paragraph) and "[" not in paragraph:
                lines.extend(None if DATED.search(t) else t for t in sentences(paragraph))
            elif paragraph:
                lines.append(None)
        yield {
            "source": "gutenberg", "id": str(number), "title": title, "author": author,
            "url": f"https://www.gutenberg.org/ebooks/{number}", "licence": "Public domain",
            "sentences": lines,
        }


# Posts taken over from others, which may have terms of their own.
TAKEN_OVER = re.compile(
    r"republish|re-publish|cross-?post|(originally|first) (published|appeared|posted)|partnership (agreement|with)"
    r"|is (re)?posted here|content[- ]sharing|used with permission from the author"
    r"|(post|article|story) (was|is) written (jointly )?by (?!the author)|co-?(written|authored) by|guest post by",
    re.I,
)
# Lines about the post itself, and pictures' credits.
ABOUT_POST = re.compile(
    r"\b(global voices|rising voices|this (post|article|story|interview|piece|series)|photo(graph)? (by|from|courtesy)"
    r"|image (by|from|courtesy)|screen ?shot|courtesy of|permission|creative commons|licen[sc]ed?|click|hashtag"
    r"|retweet|tweet(s|ed)?|facebook|twitter|blogger|blog(s|ged)?|translat(ed|ion|or) (by|from)|see also|read more"
    r"|here (is|are)|below|above|the following|video|editor|(his|her|their) post|gv)\b"
    # Who speaks in an interview, and slips of the pen.
    r"|^[A-Z][\w.’' ]{0,25}: |\b(?P<twice>the|a|an|to|of|in|is|and|for|as|with|on|this|are) (?P=twice)\b|\b(a|an) (the|make|an?)\b|\bin not\b"
    r"|\b(the|a|an) (that|this|these|those|her|his|its|their|is|are|of)\b"
    r"|\ba (?=[aeio])(?!(one|once|uni|eu)\b)(?!one-|once-)|\ban (?=[bcdfgjklmnpqrstvwxyz])"
    r"|USD \$|\bhere and here\b|\bdonating\b|\bembedded\b",
    re.I,
)


# News that needs a teacher beside it: conflicts of the day, party politics, addiction, sexual health.
HEATED = re.compile(
    r"\b(circumcis\w*|hiv|aids|qat|narco\w*|cartels?|drug (lords?|use|users|abuse|traffick\w*|deal\w*)|drugs? of abuse"
    r"|inhalants?|alcohol(ic|ism|-addicted)|overdos\w*|gender.based violence|domestic violence|sexual\w*|abortions?"
    r"|prostitut\w*|traffick(ed|ers|ing)|militants?|militias?|regimes?|opposition (party|leader|politician)s?|ruling party"
    r"|socialist party|communist party|trump|putin|xi jinping|erdogan|chavez|chávez|maduro|palestin\w*|israel\w*|gaza"
    r"|hamas|zionis\w*|war in ukraine|invasion|annex\w*|crimea|jihad\w*|isis|taliban|refugee plan|occupied territor\w*"
    r"|incit\w+ violence|coup|airstrikes?|death toll|corpses?|bodies were|beheaded|suicides?|cremat\w*)\b",
    re.I,
)


def paragraphs(markup):
    """The running text of a post: no captions, quotations, lists or embedded posts."""
    markup = re.sub(r"(?s)<(script|style|blockquote|figure|table|ul|ol|iframe)\b.*?</\1>", " ", markup)
    markup = re.sub(r'(?s)<div[^>]*class="[^"]*(wp-caption|gv-pull|factbox|notes)[^"]*".*?</div>', " ", markup)
    for inside in re.findall(r"(?s)<p\b[^>]*>(.*?)</p>", markup):
        text = html.unescape(re.sub(r"<br ?/?>", " ", inside))
        yield " ".join(re.sub(r"<[^>]+>", "", text).replace("\xa0", " ").split())


def global_voices(raw):
    """The posts of global_voices.tsv that are Global Voices' own."""
    authors = {}
    for line in (HERE / "global_voices.tsv").read_text(encoding="utf-8").splitlines():
        number, author = line.split("\t")
        authors[int(number)] = author
    posts = {}
    for path in sorted((raw / "global_voices/posts").glob("*.json")):
        for post in json.loads(path.read_text(encoding="utf-8")):
            posts[post["id"]] = post
    for number, author in sorted(authors.items()):
        post = posts[number]
        body = post["content"]["rendered"]
        title = " ".join(html.unescape(re.sub(r"<[^>]+>", "", post["title"]["rendered"])).split())
        if TAKEN_OVER.search(re.sub(r"<[^>]+>", "", body)) or any(f(title) for f in (BLOCKED, GRIM.search, HEATED.search)):
            continue
        lines = []
        for paragraph in paragraphs(body):
            lines.extend(None if HEATED.search(t) else t for t in sentences(paragraph))
            lines.append(None)
        yield {
            "source": "global_voices", "id": str(number), "title": title, "author": author,
            "url": post["link"], "licence": "CC BY 3.0", "sentences": lines,
        }


def documents(found, scale, quota):
    """The lines of documents that have far more sentences than we need: the chosen ones, and what
    stands before and after each."""
    found = list(found)
    rows = []
    for d, document in enumerate(found):
        report = document["source"] == "global_voices"
        for n, text in enumerate(document["sentences"]):
            if (
                text is not None
                and usable(text, tokens(text), MOST_DOCUMENT, FEWEST_DOCUMENT)
                # Someone else's words, or about the post.
                and not (report and ('"' in text or "“" in text or ABOUT_POST.search(text)))
                and (report or not (SPELT.search(text) or VERSE.search(text)))
            ):
                rows.append(((d, n), "", text))
    # Read one by one and found wanting: left out here, so that nothing unread takes their place.
    wanting = set((HERE / "left_out.txt").read_text(encoding="utf-8").splitlines())
    chosen = {key: score for key, _, text, score in select(rows, scale, quota) if text not in wanting}
    lines = []
    for d, document in enumerate(found):
        mine = [n for n in range(len(document["sentences"])) if (d, n) in chosen]
        if not mine:
            continue
        beside = {m for n in mine for m in (n - 1, n + 1)}
        lines.append("\t".join(["G"] + [document[k] for k in ("source", "id", "title", "author", "url", "licence")]))
        for n, text in enumerate(document["sentences"][:mine[-1] + 2]):
            if (d, n) in chosen:
                lines.append(f"S\t{rank(chosen[d, n] / 3)}\t{text}")
            elif n in beside and text and text not in wanting and not (BLOCKED(text) or "@" in text or "http" in text):
                # Project Gutenberg marks italics with underscores.
                lines.append(f"C\t{text.replace('_', '')}")
            else:
                lines.append("X")
    print(f"  {sum(line[0] == 'G' for line in lines)} documents", file=sys.stderr)
    return lines


def tatoeba(raw):
    chosen = set()
    with bz2.open(raw / "tatoeba/eng_sentences_in_lists.tsv.bz2", "rt", encoding="utf-8") as f:
        for line in f:
            number, _, sentence = line.rstrip("\n").partition("\t")
            if number == PROOFREAD_LIST:
                chosen.add(sentence)
    with bz2.open(raw / "tatoeba/eng_sentences_detailed.tsv.bz2", "rt", encoding="utf-8") as f:
        for line in f:
            key, _, text, author = line.rstrip("\n").split("\t")[:4]
            if key in chosen and author not in ("", "\\N"):
                yield int(key), author, text


def gum(raw):
    """The documents of the genres we may use, each with its sentences in order."""
    documents = []
    for split in ("train", "dev", "test"):
        with open(raw / f"gum/en_gum-ud-{split}.conllu", encoding="utf-8") as f:
            for line in f:
                if line.startswith("# newdoc id = "):
                    documents.append({"id": line[14:].strip(), "sentences": []})
                elif line.startswith("# meta::"):
                    key, _, value = line[8:].partition("=")
                    documents[-1][key.strip()] = value.strip()
                elif line.startswith("# s_type = "):
                    kind = line[11:].strip()
                elif line.startswith("# text = "):
                    documents[-1]["sentences"].append((line[9:].rstrip("\n"), kind))
    for d in documents:
        if d["id"] not in NOT_FOR_CLASS and d["genre"] in GENRES and (
            d["genre"] != "speech" or any(s in d["sourceURL"] for s in SPEECH_SITES)
        ):
            yield d


class Scale:
    """How far a sentence is from a good example: 0 is best. Learnt from the usable sentences."""

    CALENDAR = set(
        "monday tuesday wednesday thursday friday saturday sunday january february march april "
        "may june july august september october november december english".split()
    )

    def __init__(self, texts, dictionary):
        count = collections.Counter(w for text in texts for w in set(tokens(text)))
        # A name: more often with a capital inside a sentence than without one.
        inside = collections.Counter()
        for text in texts:
            for m in list(WORD.finditer(text))[1:]:
                if m[0][0].isupper():
                    inside[m[0].lower().replace("’", "'")] += 1
        self.names = {w for w, n in inside.items() if n * 2 > count[w] and w.split("'")[0] != "i"}
        self.people = {w for w in count if w.split("'")[0] in self.names - self.CALENDAR}
        self.common = {w for w, n in count.items() if n >= 60} | self.names
        self.dictionary = dictionary

    def known(self, w):
        return w.split("'")[0] in self.dictionary or w in self.names

    def __call__(self, text, words):
        rare = set(words) - self.common
        return (
            abs(len(words) - 11) * 0.4
            + 4.0 * sum(w in self.people for w in words)
            + 0.7 * len(rare)
            + 3.0 * sum(not self.known(w) for w in rare)
            + 0.6 * (text[-1] != ".")
            + 3.0 * (GRIM.search(text) is not None)
        )


def rank(score):
    """One digit for the data file."""
    return min(9, int(score))


def select(rows, scale, share):
    """The rows that give every word, every common pair of words and every frame its share, each
    with its score."""
    lists = [tokens(text) for _, _, text in rows]
    scores = [scale(row[2], words) for row, words in zip(rows, lists)]
    names, known = scale.names, scale.known
    named = [not scale.people.isdisjoint(words) for words in lists]
    order = sorted(range(len(rows)), key=lambda i: (round(scores[i], 3), rows[i][0]))
    # The same sentence about another person or number is one sentence.
    people = {"i", "you", "he", "she", "we", "they", "my", "your", "his", "her", "our", "their",
              "me", "him", "us", "them"}
    seen, best = set(), []
    for i in order:
        shape = tuple(
            "_" if w.split("'")[0] in names or w in people else w
            for w in lists[i]
        )
        if shape not in seen:
            seen.add(shape)
            best.append(i)
    print(f"  {len(rows)} usable, {len(best)} apart", file=sys.stderr)

    wants = collections.defaultdict(list)
    for i in best:
        words = lists[i]
        for w in set(words):
            if w in HOME or w not in names and known(w):
                wants[("w", w)].append(i)
        for pair in set(zip(words, words[1:])):
            if not (pair[0] in names or pair[1] in names):
                wants[("p", *pair)].append(i)
        text = " " + " ".join(words) + " "
        for a, b in FRAMES:
            at = text.find(f" {a} ")
            if at >= 0 and (
                "," in rows[i][2] if b == "," else
                re.search(r"\w{2}ing ", text[at + len(a) + 1:]) if b == "ing" else
                f" {b} " in text[at + len(a) + 1:]
            ):
                wants[("f", a, b)].append(i)
    kept, has = set(), collections.Counter()
    of = collections.defaultdict(list)
    for want, places in wants.items():
        if want[0] != "p" or len(places) >= 15:
            for i in places:
                of[i].append(want)
    # The rarest first: what they bring counts for the common ones.
    for want in sorted(wants, key=lambda k: (len(wants[k]), k)):
        if want[0] == "p" and len(wants[want]) < 15:
            continue
        for i in wants[want]:
            # Sentences about Tom and the like fill only half a share.
            if has[want] >= share[want[0]] / (2 if named[i] else 1):
                if named[i]:
                    continue
                break
            if i not in kept:
                kept.add(i)
                for w in of[i]:
                    has[w] += 1
    words = sum(1 for k in wants if k[0] == "w")
    print(f"  {len(kept)} kept for {words} words", file=sys.stderr)
    return [(*rows[i], scores[i]) for i in sorted(kept, key=lambda i: rows[i][0])]


def main():
    raw, syllables, out = map(pathlib.Path, sys.argv[1:4])
    with gzip.open(syllables, "rt", encoding="utf-8") as f:
        dictionary = {line.split()[0].replace("-", "").lower() for line in f if line.strip()}
    lines = []
    print("tatoeba", file=sys.stderr)
    every = list(tatoeba(raw))
    with multiprocessing.Pool() as pool:
        good = pool.map(one_good, (r[2] for r in every), chunksize=20_000)
    rows = [r for r, ok in zip(every, good) if ok]
    scale = Scale([text for _, _, text in rows], dictionary)
    for key, author, text, score in select(rows, scale, TATOEBA_QUOTA):
        lines.append(f"T\t{key}\t{author}\t{rank(score)}\t{text}")
    kept = found = 0
    for d in gum(raw):
        # A sentence that cannot be an example stays as context, unless it is blocked.
        rows = []
        for text, kind in d["sentences"]:
            text = " ".join(text.split())
            good = kind in ("decl", "sub", "wh", "q", "imp", "multiple") and usable(
                text, tokens(text), MOST_DOCUMENT
            )
            hidden = BLOCKED(text) or "@" in text or "http" in text
            if good:
                rows.append(f"S\t{rank(scale(text, tokens(text)) / 3)}\t{text}")
            else:
                rows.append("X" if hidden else f"C\t{text}")
        good = sum(row[0] == "S" for row in rows)
        if good == 0:
            continue
        kept += 1
        found += good
        credit = [d["title"], d["author"]]
        for slip, right in CREDIT_SLIPS:
            credit = [part.replace(slip, right) for part in credit]
        head = ["gum", d["id"], *credit, d["sourceURL"], GENRES[d["genre"]]]
        lines.append("\t".join(["G"] + [" ".join(h.split()) for h in head]))
        lines.extend(rows)
    print(f"gum: {kept} documents, {found} examples", file=sys.stderr)
    for source, quota in ((global_voices, ARTICLES_QUOTA), (gutenberg, STORIES_QUOTA)):
        print(source.__name__, file=sys.stderr)
        lines.extend(documents(source(raw), scale, quota))
    data = io.BytesIO()
    with gzip.GzipFile(fileobj=data, mode="wb", compresslevel=9, mtime=0) as z:
        z.write(("\n".join(lines) + "\n").encode())
    out.write_bytes(data.getvalue())
    print(f"{len(lines)} lines, {len(data.getvalue())} bytes", file=sys.stderr)


if __name__ == "__main__":
    main()
