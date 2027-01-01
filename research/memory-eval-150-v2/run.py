"""重建版 150 題三組比較。

python run.py --work ~/eval-env/work --model ~/eval-env/model --out results/run1
python run.py ... --dev-only        只跑調門檻題，確認程式能動；不碰 150 題
"""
import argparse, asyncio, hashlib, json, platform, statistics, subprocess, time
from collections import Counter
from pathlib import Path
import numpy as np
from stores import Graph, Postgres
from validate import applicable

HERE = Path(__file__).parent
CFG = json.loads((HERE / "config.json").read_text())
METHODS, K = list(CFG["methods"]), CFG["top_k"]
VECTOR = [m for m in METHODS if m != "1"]
load = lambda n: json.loads((HERE / "data" / n).read_text())

def rrf(*lists):
    s = {}
    for l in lists:
        for i, x in enumerate(l):
            s[x] = s.get(x, 0) + 1 / (CFG["rrf_k"] + i + 1)
    return sorted(s, key=lambda x: -s[x])

class Embedder:
    def __init__(self, model, cache):
        self.path, self.model, self.st, self.calls, self.ms = Path(cache), model, None, 0, []
        self.c = dict(np.load(self.path)) if self.path.exists() else {}
    def __call__(self, text):
        e = CFG["embedding"]
        k = hashlib.sha256(f"{e['revision']}|{e['prefix']}|{text}".encode()).hexdigest()
        if k not in self.c:
            if self.st is None:
                import torch
                from sentence_transformers import SentenceTransformer
                torch.set_num_threads(e["threads"])
                self.st = SentenceTransformer(self.model, device=e["device"])
                self.st.default_prompt_name = None
            t = time.perf_counter()
            self.c[k] = np.asarray(self.st.encode(text, prompt="", normalize_embeddings=True), dtype=np.float32)
            self.ms.append((time.perf_counter() - t) * 1000); self.calls += 1
        return self.c[k]
    def save(self):
        np.savez(self.path, **self.c)

def qtext(q): return CFG["embedding"]["query"].format(**q)

async def build(mems, names, emb, work, tag):
    pg, graph = Postgres(work / f"pg-{tag}"), await Graph().open(work / f"graph-{tag}")
    doc = {m["id"]: CFG["embedding"]["document"].format(class_name=names[m["class"]], text=m["text"]) for m in mems}
    V = {i: emb(t) for i, t in doc.items()}
    by = {m["id"]: m for m in mems}
    for m in sorted(mems, key=lambda m: (m["date"], m["id"])):
        pg.add(m, V[m["id"]])
    for sid, mid, scope, f, t in pg.scopes():
        await graph.add(sid, by[mid], scope, f, t, doc[mid], V[mid].tolist())
    return pg, graph, V, by

async def rank(q, a, v, pg, graph, by):
    R, T = {}, {}
    def done(name, t0, ids): R[name], T[name] = ids, (time.perf_counter() - t0) * 1000
    t = time.perf_counter(); r1 = pg.by_date(a); done("1", t, r1)
    t = time.perf_counter(); r2 = pg.by_vector(a, v); done("2a", t, r2)
    t = time.perf_counter(); done("2b", t, rrf(pg.by_vector(a, v), pg.by_date(a)))
    t = time.perf_counter(); el = pg.eligible(a); g1 = await graph.vector(a, el, v.tolist()); done("3a", t, g1)
    t0 = time.perf_counter(); g2 = await graph.fulltext(a, el, qtext(q)); ft = (time.perf_counter() - t0) * 1000
    R["3b"], T["3b"] = rrf(g1, g2), T["3a"] + ft
    t0 = time.perf_counter(); g3 = await graph.walk(a, el); w = (time.perf_counter() - t0) * 1000
    R["3c"] = rrf(g1, g2, g3)
    R["3d"] = rrf(g1, g2, sorted(g3, key=lambda i: (by[i]["date"], i), reverse=True))
    T["3c"] = T["3d"] = T["3b"] + w
    return R, T, {"fulltext": len(g2), "graph_walk": len(g3)}

def violations(ids, q, teacher, ok, by):
    iso = [i for i in ids if (by[i]["teacher"], by[i]["class"]) != (teacher, q["class"])]
    return iso, [i for i in ids if i not in iso and i not in ok]

async def evaluate(qs, mems, classes, emb, pg, graph, V, by):
    rows = []
    for q in qs:
        t = classes[q["class"]]["teacher"]
        a, v = {"teacher": t, "cls": q["class"], "material": q["material"]}, emb(qtext(q))
        ok = {m["id"] for m in applicable(mems, t, q["class"], q["material"]).values()}
        R, T, n = await rank(q, a, v, pg, graph, by)
        row = {"id": q["id"], "type": q["type"], "scope": q["scope"], "gold": q["gold"], "eligible": len(ok), "routes": n, "m": {}}
        for k, ids in R.items():
            iso, stale = violations(ids, q, t, ok, by)     # 檢查全部候選，不只前五
            iso5, stale5 = violations(ids[:K], q, t, ok, by)
            row["m"][k] = {"top5": ids[:K], "ranked": ids, "sim": [round(float(V[i] @ v), 6) for i in ids], "ms": round(T[k], 3),
                           "hit": bool(set(ids[:K]) & set(q["gold"])), "iso5": iso5, "stale5": stale5, "iso": iso, "stale": stale}
        row["control"] = {n: [len(x) for x in violations(pg.unscoped_vector(a, v, c), q, t, ok, by)]
                          for n, c in (("teacher_only", False), ("no_scope_rule", True))}
        rows.append(row)
    return rows

cut = lambda r, t: [i for i, s in zip(r["ranked"], r["sim"]) if s >= t][:K]

def tune(dev):
    out = {}
    pos, neg = [r for r in dev if r["gold"]], [r for r in dev if not r["gold"]]
    for m in VECTOR:
        best = max((np.mean([bool(set(cut(r["m"][m], t / 100)) & set(r["gold"])) for r in pos]) / 2
                    + np.mean([not cut(r["m"][m], t / 100) for r in neg]) / 2, -t) for t in range(101))
        out[m] = -best[1] / 100
    return out

def summarize(rows, th):
    groups = {"換句話說": lambda r: r["type"] == "換句話說", "情況改變_沿用": lambda r: r["scope"] == "reuse", "情況改變_換新": lambda r: r["scope"] == "new",
              "命中_100": lambda r: r["type"] in ("換句話說", "拿新的"), "別班_有答案": lambda r: r["type"] == "別班" and r["gold"]}
    S = {}
    for m in METHODS:
        x = {g: sum(r["m"][m]["hit"] for r in rows if f(r)) for g, f in groups.items()}
        none = [r for r in rows if not r["gold"]]
        x["應回空題數"] = len(none)
        x["正確回空_無門檻"] = sum(not r["m"][m]["top5"] for r in none)
        for a, k in (("隔離違規", "iso"), ("失效違規", "stale")):
            x[a + "_前五題數"] = sum(bool(r["m"][m][k + "5"]) for r in rows)
            x[a + "_全部候選題數"] = sum(bool(r["m"][m][k]) for r in rows)
        x["查詢毫秒中位數"] = round(statistics.median(r["m"][m]["ms"] for r in rows), 2)
        if m in th:
            x["門檻"] = th[m]
            x["門檻後"] = {g: sum(bool(set(cut(r["m"][m], th[m])) & set(r["gold"])) for r in rows if f(r)) for g, f in groups.items()}
            for t in ("回空", "別班"):
                x["門檻後"][f"正確回空_{t}"] = sum(not cut(r["m"][m], th[m]) for r in none if r["type"] == t)
        S[m] = x
    return S

def compare(rows, a, b):
    main = [r for r in rows if r["type"] in ("換句話說", "拿新的")]
    d = np.array([int(r["m"][a]["hit"]) - int(r["m"][b]["hit"]) for r in main])
    rng = np.random.default_rng(CFG["bootstrap"]["seed"])
    boot = d[rng.integers(0, len(d), (CFG["bootstrap"]["n"], len(d)))].mean(1) * 100
    lo, hi = np.percentile(boot, [2.5, 97.5])
    return {"a": a, "b": b, "a_only": int((d > 0).sum()), "b_only": int((d < 0).sum()), "diff_points": float(d.mean() * 100), "ci95": [float(lo), float(hi)]}

async def regression(emb, work):
    """#721 回歸案例：Umbrella 3 → Plastic Ocean 4 →（第二段）Umbrella 5。"""
    mk = lambda i, mat, d, n: {"id": i, "teacher": "T9", "class": "R1", "material": mat, "key": "mc", "date": d, "status": "active",
                               "text": f"〈{mat}〉的選擇題每題用 {n} 個選項。"}
    base = [mk("R3", "The Umbrella Stand", "2026-10-05", 3), mk("R4", "Plastic Ocean", "2026-11-20", 4)]
    out = []
    for tag, mems, want in (("改成5之前", base, ["R3", "R4", "R4"]),
                            ("改成5之後", base + [mk("R5", "The Umbrella Stand", "2026-12-20", 5)], ["R5", "R4", "R5"])):
        pg, graph, V, by = await build(mems, {"R1": "七年級甲班"}, emb, work, f"reg{len(mems)}")
        for mat, w in zip(("The Umbrella Stand", "Plastic Ocean", "Rainy Day"), want):
            q = {"material": mat, "text": "選擇題要放幾個選項？"}
            R, _, _ = await rank(q, {"teacher": "T9", "cls": "R1", "material": mat}, emb(qtext(q)), pg, graph, by)
            out.append({"stage": tag, "material": mat, "want": w, "pass": {m: R[m] == [w] for m in METHODS}})
    return out

async def main():
    p = argparse.ArgumentParser()
    p.add_argument("--work", required=True); p.add_argument("--model", required=True); p.add_argument("--out"); p.add_argument("--dev-only", action="store_true")
    a = p.parse_args()
    work = Path(a.work).expanduser(); work.mkdir(parents=True, exist_ok=True)
    emb = Embedder(str(Path(a.model).expanduser()), work / "vectors.npz")
    mems, classes = load("memories.json"), {c["id"]: c for c in load("classes.json")}
    t = time.perf_counter()
    pg, graph, V, by = await build(mems, {i: c["name"] for i, c in classes.items()}, emb, work, "main")
    built, cost = time.perf_counter() - t, {"memory_embeddings": len(mems), "graph_edges_written": graph.writes, "graph_nodes": len(graph.nodes), "llm_calls": 0}
    common = (mems, classes, emb, pg, graph, V, by)
    dev = await evaluate(load("dev.json"), *common)
    th = tune(dev)
    reg = await regression(emb, work)
    print("回歸案例全過：", all(all(r["pass"].values()) for r in reg), "門檻：", th)
    if a.dev_only:
        emb.save(); print({"pgvector": pg.version, "dev_routes": dict(Counter(bool(r["routes"]["fulltext"]) for r in dev)),
               "dims": len(next(iter(V.values()))), "violations": sum(len(x["iso"]) + len(x["stale"]) for r in dev for x in r["m"].values())})
        return
    rows = await evaluate(load("questions.json"), *common)
    emb.save()
    S = summarize(rows, th)
    clean = lambda m: not any(S[m][f"{v}違規_前五題數"] for v in ("隔離", "失效"))
    best = lambda ms: max(ms, key=lambda m: S[m]["命中_100"])      # 同分取較簡單（較前）的
    g, s = best(["3a", "3b", "3c", "3d"]), best(["1", "2a", "2b"])
    cmp_, D = compare(rows, g, s), CFG["decision"]
    use = clean(g) and cmp_["diff_points"] >= D["graph_min_gain_points"] and cmp_["ci95"][0] > D["ci_lower_above"]
    main100 = [r for r in rows if r["type"] in ("換句話說", "拿新的")]
    out = Path(a.out); out.mkdir(parents=True, exist_ok=True)
    summary = {"label": CFG["label"], "git": subprocess.run(["git", "rev-parse", "HEAD"], capture_output=True, text=True, cwd=HERE).stdout.strip(),
        "dirty": bool(subprocess.run(["git", "status", "--porcelain", "--", "data", "config.json", "run.py", "stores.py", "validate.py"], capture_output=True, text=True, cwd=HERE).stdout),
        "env": {"python": platform.python_version(), "postgres": pg.pg_version, "pgvector": pg.version}, "thresholds": th, "methods": S,
        "random5_expected_hits_100": round(sum(K / r["eligible"] for r in main100), 1), "min_eligible": min(r["eligible"] for r in rows),
        "primary": cmp_, "vs_method_1": {m: compare(rows, m, "1") for m in VECTOR},
        "gates": {m: clean(m) for m in METHODS}, "choose_graphiti": use, "regression": reg, "index_cost": cost, "build_seconds": round(built, 1),
        "control_questions_with_violation": {n: {"隔離": sum(r["control"][n][0] > 0 for r in rows), "失效": sum(r["control"][n][1] > 0 for r in rows)}
                                             for n in ("teacher_only", "no_scope_rule")},
        "fulltext_nonempty": sum(r["routes"]["fulltext"] > 0 for r in rows), "query_embed_ms_median": round(statistics.median(emb.ms), 1) if emb.ms else None}
    (out / "summary.json").write_text(json.dumps(summary, ensure_ascii=False, indent=1))
    (out / "per_question.json").write_text(json.dumps([{**r, "m": {k: {kk: vv for kk, vv in v.items() if kk != "ms"} | {"ranked": v["ranked"][:10], "sim": v["sim"][:10]}
                                                                  for k, v in r["m"].items()}} for r in rows], ensure_ascii=False))
    print(json.dumps({k: summary[k] for k in ("primary", "gates", "choose_graphiti", "control_questions_with_violation")}, ensure_ascii=False))
    for m in METHODS: print(m, json.dumps(S[m], ensure_ascii=False))

if __name__ == "__main__":
    asyncio.run(main())
