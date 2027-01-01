"""檢查重建版資料是否符合 #721 修訂規則。標準答案由這裡的 Python 規則獨立推算，
不使用檢索程式的 SQL 或圖查詢，兩邊互相核對。用法：python validate.py"""
import json, sys
from collections import Counter
from pathlib import Path
D = Path(__file__).parent / "data"
load = lambda n: json.loads((D / n).read_text())

def applicable(mems, teacher, cls, material):
    """同老師、同班、已確認未停用；逐設定項目：本教材有就取本教材最新，沒有取全班最新。"""
    by = {}
    for m in mems:
        if (m["teacher"], m["class"], m["status"]) == (teacher, cls, "active"):
            by.setdefault(m["key"], []).append(m)
    out = {}
    for k, v in by.items():
        own = [m for m in v if material and m["material"] == material]
        out[k] = max(own or v, key=lambda m: m["date"])
    return out

def main():
    mems, qs, dev, orig = (load(n) for n in ("memories.json", "questions.json", "dev.json", "original_public_table.json"))
    classes = {c["id"]: c for c in load("classes.json")}
    err = []
    bad = lambda c, msg: err.append(msg) if c else None
    ids = {m["id"]: m for m in mems}
    bad(len(ids) != len(mems), "記憶 ID 重複")
    seen, slot = set(), set()
    for m in mems:
        bad(set(m) != {"id", "teacher", "class", "material", "key", "date", "text", "status"}, f"{m['id']} 欄位不符")
        bad(m["status"] not in ("active", "unconfirmed", "disabled"), f"{m['id']} status")
        bad(classes[m["class"]]["teacher"] != m["teacher"], f"{m['id']} 老師與班級不符")
        bad(f"〈{m['material']}〉" not in m["text"], f"{m['id']} 句子沒有寫出教材 {m['material']}")
        bad((m["class"], m["text"]) in seen, f"{m['id']} 同班重複句子"); seen.add((m["class"], m["text"]))
        s = (m["class"], m["key"], m["date"]); bad(s in slot, f"{m['id']} 同班同項目同日期"); slot.add(s)
    st = Counter(m["status"] for m in mems)
    bad(st["unconfirmed"] < 6 or st["disabled"] < 6, f"未確認/停用各至少 6 則 {st}")
    o = {r["id"]: r for r in orig}
    bad([q["id"] for q in qs] != [r["id"] for r in orig], "題號須為 001–150 依序")
    scopes, later, again = Counter(), 0, 0
    for q in qs + dev:
        i, main_q = q["id"], q["id"] in o
        t = classes[q["class"]]["teacher"]
        bad(q["class"] not in ("C1", "C2", "C3"), f"{i} 只能問 C1–C3")
        app = applicable(mems, t, q["class"], q["material"])
        bad(len(app) < 50, f"{i} 範圍過濾後只有 {len(app)} 則")
        want = app[q["key"]]["id"] if q["key"] in app else None
        bad(q["gold"] != ([want] if want else []), f"{i} 標準答案 {q['gold']} 與規則推算 {want} 不符")
        ds = [ids[x] for x in q["distractors"]]
        bad(not ds or any(d["teacher"] != t or d["class"] == q["class"] or d["status"] != "active" for d in ds), f"{i} 干擾須來自同老師其他班")
        if q["gold"]:
            g = ids[q["gold"][0]]
            bad(not any(d["key"] == q["key"] and d["text"] != g["text"] for d in ds), f"{i} 干擾須有同項目不同做法")
        if not main_q:
            continue
        r = o[i]
        bad(q["type"] != r["type"], f"{i} 題型不符")
        bad(bool(q["gold"]) != bool(r["answer"]), f"{i} 有無答案與原題不符")
        if q["gold"]:
            bad(ids[q["gold"][0]]["text"] != r["answer"] and not q["change_reason"], f"{i} 答案文字改過但沒寫原因")
        bad(q["text"] != r["text"] and not q["change_reason"], f"{i} 題文改過但沒寫原因")
        if r["type"] == "別班" and not q["gold"]:
            bad(not any(d["key"] == q["key"] for d in ds), f"{i} 別班須有同項目")
        if r["type"] == "拿新的":
            scopes[q["scope"]] += 1
            act = [m for m in mems if (m["class"], m["key"], m["status"]) == (q["class"], q["key"], "active")]
            if q["scope"] == "reuse":
                bad(g["material"] != q["material"], f"{i} 沿用題答案須屬本教材")
                l = any(m["material"] != q["material"] and m["date"] > g["date"] for m in act)
                a = any(m["material"] == q["material"] and m["date"] < g["date"] for m in act)
                later += l; again += a; bad(not (l or a), f"{i} 沿用題缺少陷阱版本")
            else:
                bad(any(m["material"] == q["material"] for m in act), f"{i} 換新題的教材已有此項目")
                bad(not any(m["date"] < g["date"] for m in act), f"{i} 換新題缺少較舊版本")
    bad(scopes != {"reuse": 25, "new": 25}, f"沿用/換新須各 25：{dict(scopes)}")
    bad(later < 12 or again < 12, f"沿用題：其他教材較新預設 {later}、同教材再改 {again}，各至少 12")
    cc, sc = Counter(q["class"] for q in qs), Counter(q["scenario"] for q in qs)
    bad(min(cc[c] for c in ("C1", "C2", "C3")) < 40, f"各班題數 {cc}")
    bad(len(sc) < 10, f"情境數 {len(sc)}")
    bad(len(dev) != 40 or sum(bool(q["gold"]) for q in dev) != 20, "調門檻題須 20 有答案、20 無答案")
    bad({q["text"] for q in dev} & {q["text"] for q in qs}, "調門檻題與正式題重複")
    print("\n".join(err) or "全部通過")
    print({"memories": len(mems), "per_class": dict(Counter(m["class"] for m in mems)), "status": dict(st), "questions_per_class": dict(cc),
           "scenarios": len(sc), "changed": sum(bool(q["change_reason"]) for q in qs), "reuse_later_other": later, "reuse_revised_same": again})
    sys.exit(bool(err))
if __name__ == "__main__":
    main()
