#!/usr/bin/env python3
# implementation assisted by meta-models/Muse-Glimmer-1.5-30B
import gzip
import json
import sys
import zipfile
from itertools import combinations

ALLOWED = set("abcdefghijklmnopqrstuvwxyz '-")
POS = {"adj", "adv", "noun", "verb"}


def basename(name):
    return name.rsplit("/", 1)[-1]


def clean(word):
    if not isinstance(word, str):
        return None
    word = word.strip()
    if not word or any(c not in ALLOWED for c in word):
        return None
    return word


def add_pair(pairs, a, b):
    a, b = clean(a), clean(b)
    if not a or not b or a == b:
        return
    pairs.add((a, b) if a < b else (b, a))


def clean_members(members):
    if not isinstance(members, list):
        return ()
    return tuple(sorted({c for m in members if (c := clean(m))}))


def load_json(zf, name):
    with zf.open(name) as f:
        return json.load(f)


def iter_senses(data):
    if not isinstance(data, dict):
        return
    for lemma, pos_map in data.items():
        if not isinstance(pos_map, dict):
            continue
        for pos_data in pos_map.values():
            if not isinstance(pos_data, dict):
                continue
            senses = pos_data.get("sense")
            if isinstance(senses, list):
                for sense in senses:
                    if isinstance(sense, dict):
                        yield lemma, sense


def main():
    if len(sys.argv) != 3:
        print("Usage: python3 build.py input.zip output.tsv.gz", file=sys.stderr)
        return 2
    inp, outp = sys.argv[1:]

    with zipfile.ZipFile(inp) as zf:
        names = sorted(
            n for n in zf.namelist()
            if n.startswith("src/yaml/") and n.endswith(".json")
        )
        entry_names = [n for n in names if basename(n).startswith("entries-")]
        synset_names = [
            n for n in names if basename(n).split(".", 1)[0] in POS
        ]
        adj_names = [n for n in synset_names if basename(n).startswith("adj.")]

        # Pass 1: sense id -> lemma.
        sense_to_lemma = {}
        for name in entry_names:
            for lemma, sense in iter_senses(load_json(zf, name)):
                sid = sense.get("id")
                if isinstance(sid, str) and sid:
                    sense_to_lemma.setdefault(sid, lemma)

        # Pass 2: explicit antonyms only.
        minus = set()
        for name in entry_names:
            for lemma, sense in iter_senses(load_json(zf, name)):
                antonyms = sense.get("antonym")
                if isinstance(antonyms, list):
                    for target_id in antonyms:
                        target = (
                            sense_to_lemma.get(target_id)
                            if isinstance(target_id, str) else None
                        )
                        if target:
                            add_pair(minus, lemma, target)
        del sense_to_lemma

        # Synset members: shared-member '+' pairs across all POS.
        plus = set()
        adj_members = {}
        for name in synset_names:
            data = load_json(zf, name)
            if not isinstance(data, dict):
                continue
            is_adj = basename(name).startswith("adj.")
            for synset_id, synset in data.items():
                if not isinstance(synset, dict):
                    continue
                members = clean_members(synset.get("members"))
                plus.update(combinations(members, 2))
                if is_adj:
                    adj_members.setdefault(synset_id, members)

        # Direct adjective similar links only (no transitive closure).
        for name in adj_names:
            data = load_json(zf, name)
            if not isinstance(data, dict):
                continue
            for synset_id, synset in data.items():
                if not isinstance(synset, dict):
                    continue
                src = adj_members.get(synset_id)
                if not src:
                    continue
                similar = synset.get("similar")
                if isinstance(similar, list):
                    for target_id in similar:
                        dst = (
                            adj_members.get(target_id)
                            if isinstance(target_id, str) else None
                        )
                        if dst:
                            for a in src:
                                for b in dst:
                                    add_pair(plus, a, b)

    rows = sorted(
        [f"{a}\t+\t{b}\n" for a, b in plus]
        + [f"{a}\t-\t{b}\n" for a, b in minus]
    )
    with open(outp, "wb") as raw:
        with gzip.GzipFile(
            filename="", mode="wb", compresslevel=9, fileobj=raw, mtime=0
        ) as gz:
            for row in rows:
                gz.write(row.encode())

    print(f"plus: {len(plus)}")
    print(f"minus: {len(minus)}")
    print(f"total: {len(rows)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
