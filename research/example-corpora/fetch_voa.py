#!/usr/bin/env python3
"""Fetches articles of VOA Learning English for build.py (#644), one request every four seconds.

usage: python3 -I fetch_voa.py DIR posts     the articles of voa.tsv, to DIR/<number>.html
       python3 -I fetch_voa.py DIR choose    writes a new voa.tsv (see README.md)

The site's robots.txt allows its articles and site maps, but not its search. Only the article is
kept of a page: what a machine reads of it (section, title, date), and its text.
"""
import gzip
import pathlib
import re
import sys
import time
import urllib.error
import urllib.request

HERE = pathlib.Path(__file__).parent
LIST = HERE / "voa.tsv"
SITE = "https://learningenglish.voanews.com"
MAPS = ("1", "2", "3", "4", "latest")
SINCE = "2019-01-01"
MOST = 2000
# Quizzes, recordings and lists of links; and news that needs a teacher beside it. By the address.
NOT_READ = re.compile(
    r"\b(quiz|podcast|video|lesson|level|lets learn|test your|day in photos|news words|words in the news)\b"
    r"|\b(covid\w*|corona\w*|virus\w*|pandemic\w*|vaccin\w*|lockdowns?|masks?|omicron|delta variant"
    r"|trump\w*|biden\w*|harris|obama|putin|xi|elections?|elected|votes?|voters?|voting|ballots?|campaigns?|primary"
    r"|democrat\w*|republican\w*|congress\w*|senat\w*|lawmakers?|impeach\w*|supreme court|court|judges?|lawsuits?|trial"
    r"|white house|president of|prime minister|ministers?|government\w*|officials?|sanctions?|tariffs?|treaty|talks"
    r"|military|army|navy|troops?|soldiers?|wars?|missiles?|nuclear|weapons?|arms|guns?|shootings?|attacks?|fighting|fighters?"
    r"|police|crimes?|criminals?|prison\w*|arrest\w*|charged|guilty|protest\w*|coup|rebels?|militants?|terror\w*|taliban"
    r"|migra\w*|immigra\w*|refugees?|asylum|border|visas?|deport\w*|racis\w*|racial|slave\w*|genocide|rights"
    r"|ukrain\w*|russia\w*|israel\w*|gaza|palestin\w*|syria\w*|iran\w*|iraq\w*|afghan\w*|kabul|myanmar|rohingya|uyghurs?|xinjiang"
    r"|hong kong|taiwan\w*|tibet\w*|north korea\w*|venezuela\w*|china s|kills?|killed|dead|deaths?|dies|died|bod(y|ies)"
    r"|earthquakes?|hurricanes?|typhoons?|floods?|flooding|wildfires?|crash\w*|collapse\w*|explosions?|religio\w*|muslims?|islam\w*"
    r"|christians?|church\w*|jewish|pope|gay|lgbt\w*|transgender|abortion|sex\w*|drugs?|opioids?|marijuana|cannabis|alcohol\w*"
    r"|beer|wine|smok\w*|vap\w*|tobacco|suicid\w*|abus\w*|harass\w*|cancer|obes\w*|bans?|banned)\b",
    re.I,
)


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "generic-client"})
    for wait in (30, 60, 120, None):
        try:
            with urllib.request.urlopen(request, timeout=60) as answer:
                body = answer.read()
            time.sleep(4)
            return body
        except urllib.error.HTTPError as e:
            if e.code in (404, 410):
                return b""
            if wait is None:
                raise
            time.sleep(wait)
        except (TimeoutError, OSError):
            if wait is None:
                raise
            time.sleep(wait)


def choose(folder, unwanted):
    """Evenly over the years, from the articles whose address tells what they are about."""
    found = {}
    for name in MAPS:
        path = folder / f"sitemap_{name}.xml.gz"
        if not path.exists():
            path.write_bytes(fetch(f"{SITE}/sitemap_428_{name}.xml.gz"))
        data = path.read_bytes()
        text = (gzip.decompress(data) if data[:2] == b"\x1f\x8b" else data).decode("utf-8")
        for m in re.finditer(r"/a/([^/<]+)/(\d+)\.html</loc><lastmod>([\d-]{10})", text):
            title = m[1].replace("-", " ").strip()
            if m[3] >= SINCE and not NOT_READ.search(title) and not unwanted(title.capitalize()):
                found[int(m[2])] = m[1]
    numbers = sorted(found)
    step = max(1, len(numbers) / MOST)
    chosen = [numbers[int(i * step)] for i in range(min(MOST, len(numbers)))]
    LIST.write_text("".join(f"{n}\t{found[n]}\n" for n in chosen), encoding="utf-8")
    print(f"{len(chosen)} of {len(numbers)}", file=sys.stderr)


def article(page):
    """What we need of a page, without menus, pictures and scripts."""
    about = re.search(r'<script type="application/ld\+json">.*?</script>', page, re.S)
    text = page.find('class="wsw"')
    if not about or text < 0:
        return ""
    return about[0] + "\n<div " + re.split(r'<div class="(?:c-mmp|region|media-block-wrap)', page[text:])[0]


def posts(folder):
    rows = [line.split("\t") for line in LIST.read_text(encoding="utf-8").splitlines()]
    # Every tenth first: a part of them is already a fair sample.
    for number, slug in (row for start in range(10) for row in rows[start::10]):
        path = folder / f"{number}.html"
        if not path.exists():
            path.write_text(article(fetch(f"{SITE}/a/{slug}/{number}.html").decode("utf-8")), encoding="utf-8")


def main():
    folder, what = pathlib.Path(sys.argv[1]), sys.argv[2]
    folder.mkdir(parents=True, exist_ok=True)
    if what == "choose":
        sys.path.insert(0, str(HERE))
        import build

        choose(folder, lambda title: build.BLOCKED(title) or build.GRIM.search(title) or build.HEATED.search(title))
    else:
        posts(folder)


if __name__ == "__main__":
    main()
