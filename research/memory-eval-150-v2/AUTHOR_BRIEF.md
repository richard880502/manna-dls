# 出題說明（交給出題者的全文）

任務：替「國中英文老師備課記憶」編一套**全合成**的假資料。不可使用任何真實老師、學生、學校。
請勿閱讀 GitHub issue、其他文件或本目錄以外的檔案，也不要推測資料將如何被使用；只依本說明出題。

已有：`data/original_public_table.json`，150 題的題型 type、題文 text、答案句 answer（null 表示應該沒有紀錄）。
缺少的班級、日期、歷程和干擾記憶由你新編。請寫出 `data/` 下四個 JSON 檔，然後執行 `python3 validate.py` 直到「全部通過」。不可修改 validate.py 或 original_public_table.json。

## 規則
每則記憶屬於一位老師、一個班、一份教材 material、一個設定項目 key（例如 mc_option_count 選擇題選項數），有日期。
備一堂課時，每個設定項目只有一則適用：**本教材在這班有該項目的紀錄，就取本教材最新一則；沒有，就取這班該項目最新一則**。未確認、停用的不算。老師之間、班級之間完全隔離。

## 檔案
- `classes.json`：`[{id,teacher,name}]`。C1、C2、C3、C4 屬老師 T1，D1 屬老師 T2。C4 和 D1 的名稱要和 C1 完全相同。
- `memories.json`：`[{id,teacher,class,material,key,date,text,status}]`。id 用不帶含義的編號 M001…（順序打散）；date 為 YYYY-MM-DD，在 2026-02 到 2026-12；text 是老師一看就懂的一句話，必須含〈教材名〉；status 為 active／unconfirmed／disabled。
- `questions.json`：150 筆依題號排序，`{id,type,class,material,key,scope,scenario,text,gold,distractors,change_reason}`。
  material 是老師這次要備的教材（必填，題文若寫出教材名就用那份）；scope 只有「拿新的」題填 "reuse" 或 "new"，其餘填 null；gold 是適用那則記憶的 id 清單（一則或空）；distractors 是同老師其他班相似記憶的 id；scenario 是備課情境（至少 10 種，四類題型分散）。
- `dev.json`：另外 40 題，欄位相同（id 用 d01…d40，type 填 "調校"，scope 與 change_reason 填 null），20 題有答案、20 題沒有，題材與口吻多樣，不可改寫自 150 題。

## 編寫要求
1. 有答案的題，答案句原文放進該班記憶，只在與規則或情境矛盾時才改；題文同理。任何改動都在 change_reason 寫具體原因，沒改填 null。改動愈少愈好。題文不可洩漏答案。
2. 150 題平均分到 C1、C2、C3。每班適用的設定項目至少 50 個（每題都要成立），不足的用其他自然的備課紀錄補。
3. 「拿新的」50 題：reuse 與 new 各 25。reuse＝再用同一份教材，答案是本教材最後一則；其中至少 12 題在同班另有日期較新、別份教材的不同做法，至少 12 題本教材自己有更早的舊做法。new＝教材在這班沒有該項目紀錄，答案是全班最新，並有較舊的不同做法。
4. 「換句話說」題保留換說法的難度；答案所屬教材不一定等於這次備的教材，看題文決定。
5. 每題都要有同老師其他班的相似內容當干擾：有答案的題放同一 key 但做法不同的記憶。「別班」且無答案的題，這班沒有該 key，別班有。「回空」題這班沒有任何能回答的紀錄，gold 為空，key 用不存在於該班的名稱，distractors 放別班題材接近的記憶。
6. 每題只有一則真正能回答的適用記憶。請逐題讀過同班其他項目，避免另一則也說得通；無答案的題要確認該班真的沒有可用的紀錄。
7. C4 與 D1 各放至少 20 則，和 C1 的項目相近但做法不同。unconfirmed 與 disabled 各至少 6 則，做法與同班有效記憶不同，日期可較新。
8. 補充用的記憶要和答案句一樣具體自然，長短相近，不要讓答案句看起來特別突出。
