"""Evaluates the platform-material search: keyword only (the shared core of docs/SEARCH.md),
vector only, and hybrid (keyword + embeddings, fused), with the chunking of
`api/src/material_embeddings.rs`. Results: docs/LIBRARY_SEARCH_EVAL.md.

The materials (title, category, tags, text) are read from a CSV export kept outside the
repository (`$LIBRARY_CSV`, default ~/manna-data/library/platform_materials.csv). Vectors are
cached in `$EVAL_CACHE` (default ~/manna-data/library/eval-cache). The embedding request goes
through `EMBED_CMD` (see ../retrieval-eval/embed.py): the key never passes through here.

    EMBED_CMD='…' python3 evaluate.py              # the default settings
    python3 evaluate.py --sweep                     # chunk sizes, recipes, margins, caps
    python3 evaluate.py --examples                  # per query, default settings
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
CSV_PATH = Path(os.environ.get("LIBRARY_CSV", "~/manna-data/library/platform_materials.csv")).expanduser()
CACHE = Path(os.environ.get("EVAL_CACHE", "~/manna-data/library/eval-cache")).expanduser()
MODEL = os.environ.get("EMBEDDING_MODEL", "embeddinggemma-2")
BATCH = 48

# ---------------------------------------------------------------- the keyword core (search.rs)

SEPARATORS = re.compile(r"[\s　、，,；;。]+")
WEIGHTS = {"title": 5, "category": 3, "tags": 3, "note": 2, "text": 1}


def parse(raw: str) -> list[tuple[bool, str]]:
    terms: list[tuple[bool, str]] = []
    for part in SEPARATORS.split(raw[:200]):
        if not part or len(terms) == 8:
            continue
        t = part.lower()
        term = (t.isascii() and any(c.isalpha() for c in t), t)
        if term not in terms:
            terms.append(term)
    return terms


def _alnum(c: str) -> bool:
    return c.isascii() and c.isalnum()


def occurs(term: tuple[bool, str], text: str) -> bool:
    word, t = term
    hay = text.lower()
    if not word:
        return t in hay
    start = hay.find(t)
    while start >= 0:
        end = start + len(t)
        rest = hay[end:]
        if rest.startswith("es") and not (len(rest) > 2 and _alnum(rest[2])):
            end += 2
        elif rest.startswith("s") and not (len(rest) > 1 and _alnum(rest[1])):
            end += 1
        before = hay[start - 1] if start > 0 else ""
        after = hay[end] if end < len(hay) else ""
        if not (before and _alnum(before)) and not (after and _alnum(after)):
            return True
        start = hay.find(t, start + len(t))
    return False


def keyword_rank(docs: list[dict], q: str) -> list[tuple[int, int]]:
    """(doc index, score) of the docs every term occurs in, best first, then newest."""
    terms = parse(q)
    out = []
    for i, d in enumerate(docs):
        total = 0
        for term in terms:
            best = 0
            for field in ("title", "category", "tags", "note", "text"):
                values = d["tags"] if field == "tags" else [d[field]]
                if any(occurs(term, v) for v in values):
                    best = max(best, WEIGHTS[field])
            if best == 0:
                break
            total += best
        else:
            if terms:
                out.append((i, total))
    out.sort(key=lambda x: (-x[1], -docs[x[0]]["order"]))
    return out


# ---------------------------------------------------------------- chunks (material_embeddings.rs)


def chunks(text: str, size: int, min_chars: int = 20) -> list[tuple[int, int]]:
    out: list[tuple[int, int]] = []
    cur_start, cur_len = None, 0
    pos = 0

    def flush():
        nonlocal cur_start, cur_len
        if cur_start is not None:
            piece = text[cur_start:cur_start + cur_len]
            if sum(not c.isspace() for c in piece) >= min_chars:
                out.append((cur_start, cur_len))
        cur_start, cur_len = None, 0

    for line in text.split("\n"):
        n = len(line)
        if n > size:
            flush()
            for k in range(0, n, size):
                cur_start, cur_len = pos + k, min(size, n - k)
                flush()
        elif cur_start is None:
            cur_start, cur_len = pos, n
        elif cur_len + 1 + n <= size:
            cur_len += 1 + n
        else:
            flush()
            cur_start, cur_len = pos, n
        pos += n + 1
    flush()
    return out


def embed_text(d: dict, chunk: str, recipe: str) -> str:
    body = " ".join(chunk.split())
    if recipe == "title":
        return f"{d['title']}｜{d['category']}：{body}"[:2000]
    return body[:2000]


# ---------------------------------------------------------------- embeddings with a cache


def _key(text: str) -> str:
    return hashlib.sha256(f"{MODEL}\0{text}".encode()).hexdigest()


class Embeddings:
    def __init__(self) -> None:
        CACHE.mkdir(parents=True, exist_ok=True)
        self.path = CACHE / f"{MODEL}.jsonl"
        self.vectors: dict[str, list[float]] = {}
        if self.path.exists():
            for line in self.path.open(encoding="utf-8"):
                row = json.loads(line)
                self.vectors[row["k"]] = row["v"]

    def get(self, texts: list[str]) -> list[list[float]]:
        missing = list(dict.fromkeys(t for t in texts if _key(t) not in self.vectors))
        for i in range(0, len(missing), BATCH):
            batch = missing[i:i + BATCH]
            vectors = self._call(batch)
            with self.path.open("a", encoding="utf-8") as f:
                for t, v in zip(batch, vectors):
                    self.vectors[_key(t)] = v
                    f.write(json.dumps({"k": _key(t), "v": v}) + "\n")
            print(f"  embedded {min(i + BATCH, len(missing))}/{len(missing)}", file=sys.stderr)
        return [self.vectors[_key(t)] for t in texts]

    def _call(self, texts: list[str]) -> list[list[float]]:
        cmd = os.environ.get("EMBED_CMD")
        if not cmd:
            sys.exit("EMBED_CMD is not set and some texts are not cached")
        body = json.dumps({"model": MODEL, "input": texts}, ensure_ascii=False).encode()
        for _ in range(4):
            proc = subprocess.run(cmd, shell=True, input=body, capture_output=True)
            try:
                data = sorted(json.loads(proc.stdout)["data"], key=lambda d: d["index"])
                assert len(data) == len(texts)
                return [d["embedding"] for d in data]
            except Exception:  # noqa: BLE001 - retried, reported without the body
                continue
        sys.exit(f"embedding failed: {proc.stdout[:200]!r}")


# ---------------------------------------------------------------- fusion (search::fuse)

RRF_K = 60.0


def fuse(keyword: list[tuple[int, int]], vector: list[tuple[int, float]]) -> list[int]:
    fused: dict[int, float] = {}
    sim: dict[int, float] = {}
    best = max(keyword[0][1], 1) if keyword else 1
    rank, prev = 0, None
    for i, (doc, score) in enumerate(keyword):
        if score != prev:
            rank, prev = i + 1, score
        fused[doc] = fused.get(doc, 0.0) + (score / best) / (RRF_K + rank)
    for i, (doc, s) in enumerate(vector):
        fused[doc] = fused.get(doc, 0.0) + 1.0 / (RRF_K + i + 1)
        sim[doc] = s
    return sorted(fused, key=lambda d: (-fused[d], -sim.get(d, -1.0), d))


# ---------------------------------------------------------------- evaluation


def load_docs() -> list[dict]:
    csv.field_size_limit(10**9)
    docs = []
    with CSV_PATH.open(encoding="utf-8") as f:
        for i, r in enumerate(csv.reader(f)):
            tags = [t for t in r[17].strip("{}").split(",") if t]
            docs.append({"title": r[2], "note": r[3], "text": r[9], "category": r[16], "tags": tags,
                         "order": i})
    return docs


def relevant(docs: list[dict], rel: dict) -> set[int]:
    out = set()
    for i, d in enumerate(docs):
        if "category" in rel and d["category"] == rel["category"]:
            out.add(i)
        if "title_all" in rel and all(t in d["title"] for t in rel["title_all"]):
            out.add(i)
        if "title_any" in rel and any(t in d["title"] for t in rel["title_any"]):
            out.add(i)
        if "text" in rel and rel["text"].lower() in d["text"].lower():
            out.add(i)
    return out


def doc_vectors(docs, emb, size, recipe):
    """The doc index of every chunk and the normalised chunk vectors."""
    pieces, owners = [], []
    for i, d in enumerate(docs):
        for start, n in chunks(d["text"], size):
            pieces.append(embed_text(d, d["text"][start:start + n], recipe))
            owners.append((i, start, n))
    matrix = np.array(emb.get(pieces), dtype=np.float32)
    matrix /= np.linalg.norm(matrix, axis=1, keepdims=True)
    return np.array([i for i, _, _ in owners]), matrix


def run(docs, queries, emb, size, recipe, margin, cap, enough, candidates=20, examples=False):
    owner, matrix = doc_vectors(docs, emb, size, recipe)
    qmat = np.array(emb.get([q["q"] for q in queries]), dtype=np.float32)
    qmat /= np.linalg.norm(qmat, axis=1, keepdims=True)
    qvecs = dict(zip([q["q"] for q in queries], qmat))
    rows = []
    for q in queries:
        rel = relevant(docs, q["rel"])
        kw = keyword_rank(docs, q["q"])
        qv = qvecs[q["q"]]
        sims = matrix @ qv
        per_doc = np.full(len(docs), -1.0)
        np.maximum.at(per_doc, owner, sims)
        best = sorted(((i, float(per_doc[i])) for i in range(len(docs)) if per_doc[i] > -1.0),
                      key=lambda x: -x[1])[:candidates]
        kw_ids = {i for i, _ in kw}
        top = best[0][1] if best else 0.0
        admitted = [] if len(kw_ids) >= enough else [
            i for i, s in best if i not in kw_ids and s >= top - margin][:cap]
        allowed = kw_ids | set(admitted)
        hybrid = [i for i in fuse(kw, best) if i in allowed]
        lists = {"keyword": [i for i, _ in kw], "vector": [i for i, _ in best], "hybrid": hybrid}
        row = {"id": q["id"], "kind": q["kind"], "n_rel": len(rel), "recall": len(rel & set(hybrid)) / max(1, len(rel)),
               "semantic_only": len(admitted), "noise": sum(1 for i in admitted if i not in rel)}
        for name, lst in lists.items():
            rr = next((1 / (k + 1) for k, i in enumerate(lst[:10]) if i in rel), 0.0)
            hit5 = any(i in rel for i in lst[:5])
            p5 = sum(1 for i in lst[:5] if i in rel) / max(1, min(5, len(rel)))
            row[name] = {"rr": rr, "hit5": hit5, "p5": p5, "n": len(lst)}
        rows.append(row)
        if examples:
            show = lambda lst: [f"{docs[i]['title']}{'*' if i in rel else ''}" for i in lst[:5]]
            print(f"\n{q['id']} {q['q']}  (relevant {len(rel)}, semantic-only {len(admitted)}, noise {row['noise']})")
            print("  keyword:", show(lists["keyword"]))
            print("  hybrid: ", show(hybrid))
            print("  sims:   ", [f"{docs[i]['title'][:14]}{'*' if i in rel else ''} {s:.3f}" for i, s in best[:5]])
    return rows


def summary(rows) -> dict:
    out = {}
    for kind in ["meta", "synonym", "topic_zh", "topic_en", "all"]:
        sel = [r for r in rows if kind == "all" or r["kind"] == kind]
        if not sel:
            continue
        out[kind] = {"n": len(sel), "noise": sum(r["noise"] for r in sel),
                     "hybrid_recall": round(sum(r["recall"] for r in sel) / len(sel), 3),
                     "semantic_only": sum(r["semantic_only"] for r in sel)}
        for m in ("keyword", "vector", "hybrid"):
            out[kind][m] = {k: round(sum(float(r[m][k]) for r in sel) / len(sel), 3) for k in ("hit5", "rr", "p5")}
    return out


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--size", type=int, default=600)
    ap.add_argument("--recipe", default="title", choices=["title", "chunk"])
    ap.add_argument("--margin", type=float, default=0.05)
    ap.add_argument("--enough", type=int, default=3)
    ap.add_argument("--cap", type=int, default=5)
    ap.add_argument("--sweep", action="store_true")
    ap.add_argument("--examples", action="store_true")
    a = ap.parse_args()
    docs = load_docs()
    queries = json.loads((HERE / "queries.json").read_text(encoding="utf-8"))
    emb = Embeddings()
    if a.sweep:
        for size, recipe in ((600, "title"), (900, "title"), (600, "chunk")):
            for margin in (0.03, 0.05, 0.08):
                for cap in (3, 5):
                    al = summary(run(docs, queries, emb, size, recipe, margin, cap, a.enough))["all"]
                    print(f"size={size} recipe={recipe} margin={margin} cap={cap}: "
                          f"hybrid hit5={al['hybrid']['hit5']} mrr={al['hybrid']['rr']} p5={al['hybrid']['p5']} "
                          f"recall={al['hybrid_recall']} | keyword hit5={al['keyword']['hit5']} mrr={al['keyword']['rr']} "
                          f"| semantic-only={al['semantic_only']} noise={al['noise']}")
        return
    rows = run(docs, queries, emb, a.size, a.recipe, a.margin, a.cap, a.enough, examples=a.examples)
    print(json.dumps(summary(rows), ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
