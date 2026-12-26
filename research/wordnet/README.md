# 單字學習單的同反義詞核對

資料來自 [Open English WordNet 2026 Edition](https://github.com/globalwordnet/english-wordnet/releases/tag/2026-edition)，由 Princeton WordNet 與 Open English WordNet 團隊製作。此處的衍生資料依 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) 授權使用。

## 核對範圍

轉檔時只保留小寫英文詞條和直接關係。相似字採同一組同義詞（synset）或形容詞的直接 similar 關係，反義字採詞義明列的 antonym。兩個方向都可查詢，不沿關係鏈推論。索引省略釋義、例句和詞義編號。

查得到代表字典中至少有一組詞義有這個關係。多義字在課文中是否適用，仍由教師依上下文判斷。查不到也可能是拼法或收錄範圍造成的。正式站使用隨程式打包的索引，核對時不會把教材傳給字典網站。

## 重建索引

下載 [2026 JSON 壓縮檔](https://github.com/globalwordnet/english-wordnet/releases/download/2026-edition/english-wordnet-2026-json.zip)，在專案根目錄執行下列指令。來源檔 SHA-256 為 `126d271824ccfb57a991bbdfdf4d73b2662bda54b461a010b1aed83eb2a04597`。

```sh
python3 research/wordnet/build.py english-wordnet-2026-json.zip api/data/wordnet.tsv.gz
cd api && cargo test --locked --lib wordnet
```
