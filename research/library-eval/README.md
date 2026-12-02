# 平台教材搜尋評估

比較平台教材的三種搜尋：只用關鍵字（`docs/SEARCH.md` 的共用規則）、只用語意向量、兩者融合。結果與採用的設定見 `docs/LIBRARY_SEARCH_EVAL.md`。

- `queries.json`：53 題查詢與判定相關的規則（標題、類別，或文章裡的一句英文）。
- `evaluate.py`：關鍵字比對、切段、融合都是 Rust 程式的移植，改了其中一邊要一起改。

教材匯出與向量快取放在版本庫外（`~/manna-data/library/`），不提交。
