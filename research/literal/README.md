# 本義和比喻義

[活動資料](../../api/data/literal.tsv)以常見的具體意義與延伸用法為一組。每個義項都附有 Open English WordNet 的 synset 編號。哪些用法適合放在一起比較，以及相通點的說明，都是編輯判斷。WordNet 沒有替這份表判定哪些字是比喻。查表時忽略英文字母大小寫，其餘拼法要相同。未收錄代表這份表尚未核對，不能據此斷言單字沒有比喻義。

## 來源

- [Open English WordNet 2026](https://github.com/globalwordnet/english-wordnet/releases/tag/2026-edition)，Open English WordNet contributors 與 Princeton WordNet，依 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) 使用。取用詞目與義項編號，重新配對、撰寫中文說明。[JSON 壓縮檔](https://github.com/globalwordnet/english-wordnet/releases/download/2026-edition/english-wordnet-2026-json.zip) SHA-256 為 `126d271824ccfb57a991bbdfdf4d73b2662bda54b461a010b1aed83eb2a04597`。
- 真實例句來自[「找例句」所用語料](../example-corpora/README.md)。表內只存句子識別碼，執行時從同一份語料取得原句、作者與授權資訊。管理者已隱藏的句子不使用。
- 備用例句由指定的 `meta-models/Muse-Glimmer-1.5-30B` 協助編寫並經校對。每個義項獨立選句。找不到可用原句時才顯示備用句及「AI 編寫」標記。

## 新增或更新詞目

1. 用同一個英文詞目找兩個相關義項，查閱 WordNet 原文定義。兩個無關的同形異義字不適合這項活動。
2. 在站內語料找清楚示範該義項、適合學生且單獨閱讀也清楚的例句，逐句核對。未找到合適的原句時，識別碼填 `-`。
3. 用 Tab 分開八欄，依序填入小寫詞目、本義 synset、比喻義 synset、本義例句識別碼、比喻義例句識別碼、兩句備用例句（各一欄）、給教師的中文說明。即使已選好原句，仍要準備語料更新或隱藏時的備用句。
4. 更新資料後在 `api` 執行 `cargo test --locked --lib literal`。改版語料時重新確認識別碼及語境。
