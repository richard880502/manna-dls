"""Builds api/data/word_families.txt.gz from MorphyNet's English derivational table (CC BY-SA 3.0).

Usage: python3 build.py path/to/eng.derivational.v1.tsv path/to/syllables.txt.gz path/to/word_families.txt.gz

The table's columns are base, derived, base part of speech, derived part of speech, affix and
"prefix" or "suffix". A line is kept when both words are two or more lowercase letters, they
differ, and the base is in the syllable dictionary. The pairs of not-family.txt are cut apart.

The output is sorted: a table line is "base derived affix p|s", and a family of irregular.txt
is "= word word ...".
"""

import gzip
import pathlib
import re
import sys

here = pathlib.Path(__file__).resolve().parent
src, syllables, dst = sys.argv[1:4]


def rows(name):
    text = (here / name).read_text(encoding="utf-8")
    return [line.split() for line in text.splitlines() if line and not line.startswith("#")]


with gzip.open(syllables, "rt", encoding="utf-8") as f:
    known = {line.split()[0].replace("-", "") for line in f}

table = set()
with open(src, encoding="utf-8") as f:
    for line in f:
        base, derived, _, _, affix, kind = line.rstrip("\n").split("\t")
        if base == derived or base not in known:
            continue
        if re.fullmatch("[a-z]{2,}", base) and re.fullmatch("[a-z]{2,}", derived):
            table.add((base, derived, affix, {"prefix": "p", "suffix": "s"}[kind]))

near: dict[str, set[str]] = {}
for base, derived, _, _ in table:
    near.setdefault(base, set()).add(derived)
    near.setdefault(derived, set()).add(base)

cut = set()


def unlink(a, b):
    if b in near.get(a, ()):
        near[a].remove(b)
        near[b].remove(a)
        cut.add((a, b))
        cut.add((b, a))


denied = rows("not-family.txt")
for a, b in denied:
    unlink(a, b)
for a, b in denied:
    for middle in sorted(near.get(a, set()) & near.get(b, set())):
        unlink(middle, b)

families = rows("irregular.txt")
for a, b in denied:
    for family in families:
        assert not (a in family and b in family), f"{a} {b} is in both lists"

lines = [" ".join(row) for row in table if row[:2] not in cut]
kept = len(lines)
lines += ["= " + " ".join(family) for family in families]
text = "".join(line + "\n" for line in sorted(set(lines)))
with open(dst, "wb") as f:
    f.write(gzip.compress(text.encode(), 9, mtime=0))
print(f"{kept} table lines ({len(table) - kept} cut), {len(families)} families")
