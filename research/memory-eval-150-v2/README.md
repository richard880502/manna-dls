# 班級與教材記憶檢索評測：重建版 150 題（#721）

**這是重建版，不是原資料。** 原本 150 題只從 [#721 的公開留言](https://github.com/richard880502/manna-dls/issues/721#issuecomment-8280221265)救回題文、題型與正解文字（`data/original_public_table.json`）。班級、教材歷程、日期、干擾記憶、調校題全部重新編寫。全部是合成假資料，不含真實老師或學生資料。分數不能和原成績相減來推論「改規則的效果」。

## 規則
- 先限制同老師、同班、已確認且未停用，再逐個設定項目選範圍。
- 沿用同一份教材：取該教材最後一次做法。新教材：取該班該項目最新做法。

## 題目與改動
- 換句話說 50、情況改變 50（沿用 25／換新 25）、別班 25（18 有答案、7 應回空）、回空 25。另有 40 題只用來訂門檻。
- 改題 2 題（071、081），原因在 `questions.json` 的 `change_reason`；其餘 148 題題文與全部答案句沿用留言原文。
- 每題另填 `material`（這次備的教材），由重建者指定，不是原資料。
- `M` 編號已打散，不含答案線索。

## 誰做了什麼
- 出題與干擾：獨立代理依 `AUTHOR_BRIEF.md` 編寫，未告知比較哪些做法；它列目錄時看過程式檔名，沒有打開。
- 標準答案：出題者填寫，`validate.py` 依規則另行推算，兩者一致；再由第二個代理在看不到答案的情況下作答，190 題全部一致（`data/independent_check.json`）。兩者都是 AI 代理，不是真人老師。
- 核對者提出的疑慮保留不改：016、053、067、076、103 題文透露部分答案；068 另有一則 M301 也說得通；038 場景不同。
- 執行比較者（撰寫程式的代理）讀過舊版逐題結果，沒有據此改題。

## 做法、門檻、計分
見 `config.json`，與 #721 相同。凍結前只用 40 題調校題和回歸案例試跑過程式，沒有跑過 150 題。
- 主指標：換句話說＋情況改變共 100 題，前五則命中，不加門檻。
- 隔離、失效違規：檢查 150 題的前五則與全部候選，用 `validate.py` 的規則判斷，不用檢索程式自己的條件。
- 對照組故意拿掉班級條件或範圍規則，確認檢查抓得到問題。
- Graphiti 0.32.1 用內嵌 FalkorDB；事實直接寫入，不經模型抽取。教材範圍與班級預設各一條關係，搜尋前依 PostgreSQL 正本限制。

## 重跑
```bash
uv venv --python 3.12 ~/eval-env/venv && uv pip install --python ~/eval-env/venv/bin/python -r requirements.txt
# 模型：google/embeddinggemma-2，版本見 config.json，下載到 repo 外的 ~/eval-env/model
python3 validate.py && shasum -a 256 -c FROZEN.sha256
~/eval-env/venv/bin/python run.py --work ~/eval-env/work --model ~/eval-env/model --out results/run1
```
模型、向量快取、資料庫與虛擬環境都放在 repo 外。
