"""從 #721 留言 8280221265 的逐題表取回題文與正解。這是唯一救回的原始資料；
原始班級、日期、歷程與干擾記憶都沒有救回，本目錄其餘資料都是重建版新編的。
用法：python extract_original.py comment.json > data/original_public_table.json"""
import json, re, sys
rows = []
for line in json.load(open(sys.argv[1]))["body"].splitlines():
    c = [x.strip() for x in line.strip().strip("|").split(" | ")]
    if re.fullmatch(r"\d{3}", c[0]) and len(c) == 11:
        rows.append({"id": c[0], "type": c[1], "text": c[2],
                     "answer": None if c[3] == "（應該回空）" else c[3]})
assert len(rows) == 150, len(rows)
json.dump(rows, sys.stdout, ensure_ascii=False, indent=1)
