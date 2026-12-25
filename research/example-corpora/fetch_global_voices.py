#!/usr/bin/env python3
"""Fetches the Global Voices posts for build.py (#674), one request every ten seconds as the site asks.

usage: python3 -I fetch_global_voices.py DIR posts     the posts of global_voices.tsv, to DIR/posts
       python3 -I fetch_global_voices.py DIR choose    writes a new global_voices.tsv (see README.md)

The site's API gives a post's author only as a number; the name is read from one post's page.
"""
import collections
import html
import json
import pathlib
import re
import sys
import time
import urllib.request

HERE = pathlib.Path(__file__).parent
LIST = HERE / "global_voices.tsv"
SITE = "https://globalvoices.org"
SINCE = "2015-01-01"
# Arts & Culture, History, Environment, Travel, Youth, Education, Health, Music, Sport, Food, Literature,
# Language, Film, Technology, Science, Good News, Photography.
TOPICS = "239,258,250,280,282,247,257,269,278,254,267,296,252,279,276,1477,270"
# Politics, Governance, Human Rights, Protest, International Relations, Freedom of Speech, Law, War & Conflict,
# Elections, Ethnicity & Race, Breaking News, Religion, Migration, Disaster, Humanitarian Response, Censorship,
# Labor, LGBTQ+, Refugees, Hong Kong, China, Palestine, Israel, Announcements, Digital Activism, Women & Gender.
NOT_TOPICS = "287,256,259,271,283,227,265,281,248,1355,20,275,1358,245,1360,1551,264,1364,273,49,2688,93,24,222,1363,1361"
PER_AUTHOR, FEWEST_OF_AUTHOR = 60, 8
# Accounts for what other publishers or guests wrote, which may have terms of its own.
PARTNERS = {
    "350.org", "Agência Mural", "Akhal-Tech Collective", "Balkan Diskurs", "Cari-Bois News", "Ensia",
    "Guest Contributor", "Metamorphosis Foundation", "Nepali Times", "PRI/PRX's The World", "Radio Ambulante",
    "Rising Voices",
}


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "generic-client"})
    for wait in (30, 60, 120, None):
        try:
            with urllib.request.urlopen(request, timeout=60) as answer:
                body = answer.read().decode("utf-8")
            time.sleep(10)
            return body
        except (TimeoutError, OSError):
            # The site is slow now and then.
            if wait is None:
                raise
            time.sleep(wait)


def listed(folder):
    """Every post on the topics: number, date, address, title and the author's number."""
    folder.mkdir(parents=True, exist_ok=True)
    page = 1
    while True:
        path = folder / f"{page}.json"
        if not path.exists():
            path.write_text(fetch(
                f"{SITE}/wp-json/wp/v2/posts?per_page=100&page={page}&categories={TOPICS}"
                f"&categories_exclude={NOT_TOPICS}&after={SINCE}T00:00:00&_fields=id,date,link,title,author,categories"
            ), encoding="utf-8")
        posts = json.loads(path.read_text(encoding="utf-8"))
        yield from posts
        if len(posts) < 100:
            return
        page += 1


def name_on(page):
    """The byline of a post's page."""
    m = re.search(r'<meta name="author" content="([^"]+)"', page)
    return " ".join(html.unescape(m[1]).split()) if m else None


def choose(folder, unwanted):
    posts = {p["id"]: p for p in listed(folder / "meta")}
    by_author = collections.defaultdict(list)
    for p in sorted(posts.values(), key=lambda p: p["date"], reverse=True):
        if not unwanted(html.unescape(p["title"]["rendered"])):
            by_author[p["author"]].append(p)
    chosen = [(a, theirs[:PER_AUTHOR]) for a, theirs in sorted(by_author.items()) if len(theirs) >= FEWEST_OF_AUTHOR]
    names = folder / "authors.json"
    known = json.loads(names.read_text(encoding="utf-8")) if names.exists() else {}
    for author, theirs in chosen:
        if str(author) not in known:
            known[str(author)] = name_on(fetch(theirs[0]["link"]))
            names.write_text(json.dumps(known, ensure_ascii=False, indent=1), encoding="utf-8")
    rows = [(p["id"], known[str(a)]) for a, theirs in chosen if known[str(a)] not in PARTNERS | {None} for p in theirs]
    LIST.write_text("".join(f"{number}\t{name}\n" for number, name in sorted(rows)), encoding="utf-8")


def posts(folder):
    folder = folder / "posts"
    folder.mkdir(parents=True, exist_ok=True)
    numbers = [line.split("\t")[0] for line in LIST.read_text(encoding="utf-8").splitlines()]
    for at in range(0, len(numbers), 50):
        path = folder / f"{at // 50:03}.json"
        if not path.exists():
            path.write_text(fetch(
                f"{SITE}/wp-json/wp/v2/posts?per_page=50&include={','.join(numbers[at:at + 50])}"
                "&_fields=id,date,link,title,content"
            ), encoding="utf-8")


def main():
    folder, what = pathlib.Path(sys.argv[1]), sys.argv[2]
    if what == "choose":
        sys.path.insert(0, str(HERE))
        import build

        choose(folder, lambda title: build.BLOCKED(title) or build.GRIM.search(title) or build.TAKEN_OVER.search(title))
    else:
        posts(folder)


if __name__ == "__main__":
    main()
