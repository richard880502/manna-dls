#!/usr/bin/env python3
"""Builds api/data/example_sentences.tsv.gz: the example sentences teachers can search (#674).

usage: python3 -I build.py RAW_DIR SYLLABLES.txt.gz OUT.tsv.gz

RAW_DIR has tatoeba/eng_sentences_detailed.tsv.bz2, tatoeba/eng_sentences_in_lists.tsv.bz2 and
gum/en_gum-ud-{train,dev,test}.conllu. The texts are never changed: a sentence is kept as it is
or left out. The same inputs give the same bytes. See README.md for what is kept and why.
"""
import bz2
import collections
import gzip
import io
import multiprocessing
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).parent
PROOFREAD_LIST = "907"
TOKEN_QUOTA, PAIR_QUOTA, FRAME_QUOTA = 20, 6, 60
FEWEST, MOST = 5, 18
MOST_DOCUMENT = 30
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


def usable(text, words, most):
    return (
        FEWEST <= len(words) <= most
        and PLAIN.match(text) is not None
        and ".." not in text
        and text.count('"') % 2 == 0
        and not re.search(r"[A-Z]{4,}", text)
        and not BLOCKED(text)
    )


def one_good(text):
    return SEVERAL.search(text) is None and usable(text, tokens(text), MOST)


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


def select(rows, scale):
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
    share = {"w": TOKEN_QUOTA, "p": PAIR_QUOTA, "f": FRAME_QUOTA}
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
    for key, author, text, score in select(rows, scale):
        lines.append(f"T\t{key}\t{author}\t{rank(score)}\t{text}")
    documents = found = 0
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
        documents += 1
        found += good
        credit = [d["title"], d["author"]]
        for slip, right in CREDIT_SLIPS:
            credit = [part.replace(slip, right) for part in credit]
        head = [d["id"], *credit, d["sourceURL"], GENRES[d["genre"]]]
        lines.append("\t".join(["G"] + [" ".join(h.split()) for h in head]))
        lines.extend(rows)
    print(f"gum: {documents} documents, {found} examples", file=sys.stderr)
    data = io.BytesIO()
    with gzip.GzipFile(fileobj=data, mode="wb", compresslevel=9, mtime=0) as z:
        z.write(("\n".join(lines) + "\n").encode())
    out.write_bytes(data.getvalue())
    print(f"{len(lines)} lines, {len(data.getvalue())} bytes", file=sys.stderr)


if __name__ == "__main__":
    main()
