# Phase 2.0：知識庫與詞彙

以下為**新增或變更**；未提到的端點維持原樣。Migration `0007_knowledge_base.sql`。背景與擷取品質見 [`LLM_VALIDATION.md`](../LLM_VALIDATION.md) §3、§8。

## 重點

- **課綱條目是真的了**：`knowledge_items` 的課綱條目帶官方代碼、學習表現／學習內容、類別、學習階段、科目、`*`／`◎` 標記，以及來源文件、版本、頁碼、來源 PDF 的 SHA-256 與匯入批次。
- **條文一律由資料庫帶出**。模型只能引用代碼；顯示給教師的條文、來源、版本、頁碼都依代碼從資料庫查（例如課例 SOP 的課綱連結）。查不到的代碼不得補寫條文（規格 §2.1 第 9 點）。
- **詞彙級別一律查表**。詞彙級別分析是純規則比對，不呼叫模型。
- **只停用、不刪除**：內容有變的列成為新版本，舊版本設 `retired_at`。重複匯入同一份檔案不會產生任何變動。
- 課綱與詞彙表的**資料不在 repo 內**（授權未確認）；資料表一開始是空的，由知識庫管理頁匯入。測試一律用合成的假資料。

## 角色與權限

新角色 `kb_manager`（介面顯示「知識庫管理員」）：在同一個網站內管理知識庫，沒有主持人的其他權限。主持人在後台「帳號與角色」把已經註冊的帳號改成這個角色（或改回來），對方不必重新登入（見文末「帳號與角色」）。

| 能力（capability） | 內容 | `pi` | `kb_manager` | `teacher`／`ra`／`rater`／`engineer` |
|---|---|---|---|---|
| `administer` | 帳號與角色（含 Google 綁定與停用）、提示詞版本、平台設定、教師備課經驗匯入（碰到身分、研究資料或 AI 行為的都算） | ✓ | ✗（403） | ✗（403） |
| `manage_knowledge` | 課綱條目與詞彙表的匯入、預覽、停用示範條目、現況、查看條目、隱藏語料例句（`/api/admin/hidden-examples`，見 `worksheets.md`「隱藏句子」） | ✓ | ✓ | ✗（403） |
| （登入即可） | 自己的班級、單元、課例；課綱查詢；詞彙分析 | ✓ | ✓ | ✓ |

- 後端只在一處決定角色有哪些能力（`auth::role_can`），端點用 `teacher.require(Capability::…)` 檢查；之後新增能力（例如教材管理）是多一個列舉值與一行對應，不必到處比對角色字串。
- `kb_manager` 也是一個帳號（有研究編號與學校類型），可以用自己的備課功能，但**看不到其他教師的任何資料**：教師端點本來就只回本人的資料（別人的回 404）。
- `GET /api/me` 多回 `capabilities: ("administer" | "manage_knowledge")[]`；前端依它決定顯示哪些入口（`web/src/lib/permissions.ts`，登入回應沒有這個欄位時依角色推得）。
- 「共通」一節的「`/api/admin/*` 只限 `role = "pi"`」改為：下表標示「知識庫管理」的端點需要 `manage_knowledge`，其餘 `/api/admin/*` 需要 `administer`。

## 型別變更

```ts
type SchoolTrack = "general" | "vocational" | "comprehensive";   // 新增綜合型高中（綜高）
type ItemTrack = SchoolTrack | "both";                            // 知識庫條目、教師備課經驗；both＝各類型共用
type Role = "teacher" | "pi" | "kb_manager" | "ra" | "rater" | "engineer";
interface Teacher { /* … */ capabilities?: ("administer" | "manage_knowledge")[] }

interface KnowledgeItem {
  item_code: string;        // 匯入用的唯一代碼，例如 108-G-3-V-7（普高）、108-V-…（技高）、108-C-…（綜高）、外語-技-英語IV-2
  version: number;
  category: string;         // curriculum | grammar | vocab | siop | …
  school_track: ItemTrack;
  title: string;            // 課綱條目：標記＋官方代碼＋學習表現／學習內容｜類別
  content: string;          // 課綱條目：官方條文
  official_code: string;    // 來源上印的代碼，例如 ◎3-Ⅴ-7；非課綱條目為 ""
  item_kind: "" | "learning_performance" | "learning_content";
  strand_name: string;      // 例如 語言能力（讀）
  stage: string;            // 學習階段 II | III | IV | V；"" 表示不適用
  subject: string;          // 英語文、英語、職場、日語…
  advanced: boolean;        // * 較高階
  recurring: boolean;       // ◎ 跨階段重複
  source_doc: string; source_version: string; source_page: string;
}
```

綜合型高中：`teachers`、`classes`、`knowledge_items`、`teacher_cases` 的 `school_track` 都接受 `comprehensive`，彼此一致。綜高有自己的領綱（112 條），所以綜高教師查到的是綜高條目加上 `both` 的共用條目，不會混入普高或技高的條文。

## 端點

### 教師（登入即可）

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/knowledge/curriculum` | query：`q?`（關鍵字）、`track?`（預設教師的學校類型）、`kind?`（`learning_performance` \| `learning_content`）、`stage?`（`II`–`V` 或 `all`，預設 `V`）、`subject?`（科目或 `all`，預設英語相關科目）、`limit?`（預設 20，最多 100） | `{ track; filter: { kind; stage; subject }; ranked: boolean; items: { item: KnowledgeItem; score: number; title_score: number }[] }` |

**課綱檢索**（`api/src/retrieval.rs`）

- 範圍：教師的學校類型＋`both`；只取未停用條目的最新版本；只取有官方代碼的課綱條目（內建的 `DEMO-CUR-*` 示範條目自稱「不是課綱原文」，不會出現在這個端點）。
- 預設只找**高中（第五學習階段）、英語相關科目**（`英語文`、外語群的 `英語`、`職場`）。知識庫收了全部 1,352 條，其中普高領綱含國小、國中階段 254 條，外語群含日語、商業概論、數位科技等 508 條；這些要用 `stage`、`subject` 明確指定。
- 排序沿用 Phase 1：英文詞（小寫、去停用詞、簡單複數還原）加中文二字組，分數＝命中的不同 token 數＋標題命中數；同分依代碼。沒有可用關鍵字時依代碼順序列出（`ranked: false`）。
- **依代碼查**（`retrieval::curriculum_by_codes`，課例 SOP 的課綱連結用；不套用上面的預設範圍）：`item_code`（唯一）一定查得到；官方代碼（`3-Ⅴ-7` 或 `3-V-7` 皆可，`*`、`◎`、空白忽略）比對所有學校類型的條目，因為三份領綱的官方代碼彼此重複。只做完全比對，沒有模糊比對。

**詞彙級別分析**（`api/src/vocabulary.rs`，移植自 `research/sop-validation/vocab/analyze.py`；學習單的詞彙檢核使用，沒有獨立的端點）

```ts
interface VocabularyAnalysis {
  wordlist_version: string;            // 使用的詞彙表版本
  target_level: number;
  basis: {
    counted_tokens: number;            // token_ratio 的分母：對應得到詞彙表的詞次
    counted_types: number;             // type_ratio 的分母：對應得到詞彙表的不同詞
    denominator_note: string;          // 分母的中文說明
    excluded_tokens: { proper_nouns: number; unknown: number; multiword: number; appendix: number };  // 未計入分母
    match_types: { exact?: number; inflection?: number; derived?: number };
  };
  level_distribution: { level: 1|2|3|4|5|6; tokens: number; token_ratio: number; types: number; type_ratio: number }[];
  above_target: { base: string; level: number; count: number;
                  positions: { form: string; line: number; col: number; context: string;
                               match: "exact" | "inflection" | "ambiguous" | "derived";
                               also_listed_level?: number; rule?: string }[] }[];   // 級別高的在前
  ambiguous_forms: { word; base; level; also_listed_level }[];   // 詞形歧義，取較低級
  derived_matches: { word; base; level; rule }[];                // 規則衍生的推定對應（re-、non-、un-、-less、-ly、-ness）
  multi_level_words: { base: string; levels: number[]; used_level: number }[];   // 一詞多級，取最低級
  proper_nouns: Listed[];   // 專有名詞
  unknown: Listed[];        // 未收錄或無法判定（occurrences 有 note 與 context）
  multiword: Listed[];      // 連字號詞、複合詞（occurrences 有 kind 與 component_levels）
  appendix_words: Listed[]; // 附錄詞彙：數字、星期、月份、國名…（occurrences 有 category）
  limits: string[];         // 給教師看的資料限制
  disclaimer: string;       // 「不是大考中心的官方評定…」
}
interface Listed { word: string; count: number; occurrences: { line: number; col: number; /* … */ }[] }  // 最多列 20 處
```

- 詞形還原只靠規則：原形比對 → 不規則變化表 → 詞尾規則（-s/-es/-ies、-ed、-ing、重複子音、-er/-est、所有格、縮寫）。`line`、`col` 從 1 起算，`col` 以字元計。
- 顯示比例時**必須同時顯示分母與未計入的數量**（規格 §9.6）；`basis` 與四個另列清單就是為此。
- 已知限制（回應的 `limits` 也會帶）：不判斷詞性與詞義（`broke`、`learned` 取較低級並標示）；詞彙表沒有片語，也偵測不到片語；句首大寫的未收錄詞無法判定是不是專有名詞；英式拼法與不在表內的不規則變化會落入未收錄；未收錄詞不計入任何一級，只看比例會低估難度；還原正確率尚未以人工標註語料量測。
- 和研究用腳本的兩處差異（270 份學習單文字逐一比對，其餘輸出相同）：`-ed`／`-ing` 優先選動詞時改為比對完整的詞類（原腳本把 `adv.` 當成含 `v.`，會把 `pasting` 還原成 `past`）；全文開頭有空白時，第一個詞仍視為句首。

### 知識庫管理（`pi` 或 `kb_manager`）

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| POST | `/api/admin/knowledge/import` | `Content-Type: text/csv`；query：`dry_run?=true`。必要欄位同 Phase 1；選填欄位：`official_code, item_kind, strand, strand_name, stage, subject, advanced, recurring, source_sha256` | `ImportResult` |
| POST | `/api/admin/vocabulary/import` | `Content-Type: text/csv`；query：`dry_run?=true`。欄位：`word, headword, level, pos, kind, appendix_category, list_version, source_doc, source_page, source_sha256` | `ImportResult` |
| GET | `/api/admin/knowledge/summary` | – | `{ knowledge: { active; real_active; demo_active; groups: { school_track; category; item_kind; demo; count }[] }; vocabulary: { active_forms; groups: { list_version; level \| null; forms; entries }[] }; recent_batches: { id; kind; file_sha256; row_count; inserted; updated; unchanged; imported_by; created_at }[] }` |
| POST | `/api/admin/knowledge/retire-demo` | query：`dry_run?=true` | `{ dry_run; demo_active; demo_by_category; real_active; categories_left_empty: string[]; retired }`；沒有任何正式條目時 `409` |
| GET | `/api/admin/knowledge/items` | query：`q?`（搜尋字，規則見 `docs/SEARCH.md`）、`category?`、`track?`、`kind?`、`status?`（`active` 預設 \| `retired` \| `all`）、`limit?`、`offset?` | `{ total; items: (KnowledgeItem & { source_sha256; import_batch_id; created_at; retired_at; match?: { fields: string[]; snippet: string \| null } })[] }`。搜尋欄位與權重：`code`＝item_code 與 official_code 8、`title` 5、`category` 3、`text`＝content 1。有搜尋字時依相關程度再依原本順序排。`match` 只在有搜尋字時出現：`{ fields: ("code"\|"title"\|"category"\|"text")[]; snippet: string \| null }`，`snippet` 是內文第一個命中處前後約 110 字 |
| GET | `/api/admin/vocabulary/items` | query：`q?`（詞形或詞條的開頭）、`level?`（`1`–`6` \| `appendix`）、`status?`、`limit?`、`offset?` | `{ total; items: VocabularyRow[] }` |

```ts
interface ImportResult {
  dry_run: boolean;
  rows: number;                 // 檔案列數
  inserted: number;             // 第一次出現的代碼／詞形
  updated: number;              // 內容有變：新增一版，舊版停用
  unchanged: number;            // 和目前的最新版相同：不動
  by_track?: Record<string, number>;   // 知識庫
  by_level?: Record<string, number>;   // 詞彙表；"appendix"＝附錄
  sha256: string;               // 上傳的 CSV 的 SHA-256
  batch_id: number | null;      // 沒有任何變動或 dry_run 時為 null
  imported: number;             // 沿用 Phase 1：實際受理的列數（dry_run 為 0）
}
```

**匯入規則**

- 全有或全無；任何一列不合格就整份拒絕，錯誤訊息指出第幾列。
- 先 `dry_run=true` 看 `inserted`／`updated`／`unchanged`，再正式匯入。檔案沒列到的條目不會被動到（不會因為漏列而停用）。
- 知識庫條目以 `item_code` 為單位；詞彙表以（`list_version`、`word`、`headword`、`pos`、`kind`、`appendix_category`）為單位。
- `source_sha256` 是**來源文件**（PDF）的 SHA-256；知識庫 CSV 沒有這一欄時沿用 Phase 1 的行為，存 CSV 本身的 SHA-256。上傳檔案的 SHA-256 記在 `import_batches.file_sha256`。
- 詞彙表一列是一個**可比對的詞形**：`a/an` 展開成 `a`、`an` 兩列，`agree(ment)` 展開成 `agree`、`agreement`，`headword` 保留原本印的詞條。`kind`：`base` \| `variant` \| `derived` \| `appendix`；`appendix`（附錄詞彙，未分級）的 `level` 留空。

**示範條目**：內建的 16 條 `DEMO-*` **不會自動停用**，由主持人或知識庫管理員按「停用示範條目」。選這個做法的原因：示範條目除了 3 條假的課綱描述，還有文法、詞彙教學、SIOP 共 13 條，課綱匯入並不會取代它們；自動停用會讓教案建議可引用的內容在沒有人決定的情況下改變。預覽會列出停用後哪些類別會沒有任何條目；知識庫還沒有正式條目時拒絕停用。

## 匯入檔

由 `research/sop-validation/kb/` 的腳本產生，放在 repo 外（`~/manna-data/kb/import/`）：

```bash
python kb/ingest_curriculum.py <PDF 資料夾>     # → curriculum_items.csv
python kb/ingest_vocab.py <詞彙表 PDF>          # → ceec_vocab.csv
python kb/build_import_csv.py                   # → import/curriculum_import.csv、import/vocabulary_import.csv、import/import_manifest.json
```

| 檔案 | 列數 | 內容 |
|---|---|---|
| `curriculum_import.csv` | 1,352 | 普高 401（含國小、國中階段 254）、技高 839（語文領域 120＋外語群 719）、綜高 112 |
| `vocabulary_import.csv` | 6,373 | 6,012 個詞條展開成 6,183 個詞形，加附錄詞彙 190 個 |

全部 1,352 條都匯入的理由：四份文件擷取到的代碼與全文出現的代碼完全一致（無遺漏、無多出）；外語群 719 條另以逐頁文字比對，711 條逐字相同，其餘 8 條只差在比對用文字的換行位置。與高中英文無關的條目靠檢索的預設範圍排除，而不是不匯入，這樣任何被引用的代碼都查得到條文。普高領綱有 8 條跨頁接續的條目（3-Ⅴ-13、Ae-Ⅲ-1、Ae-Ⅳ-1、B-Ⅳ-3、B-Ⅴ-2、B-Ⅴ-15、D-Ⅲ-3、D-Ⅳ-2），建議匯入後在管理頁對一次原文。

## 資料表

- `knowledge_items` 新增 `official_code, item_kind, strand, strand_name, stage, subject, advanced, recurring, import_batch_id`。
- `vocabulary_items`（新）：`word, headword, level（1–6，附錄為 NULL）, pos, kind, appendix_category, list_version, source_doc, source_page, source_sha256, version, import_batch_id, retired_at`。
- `import_batches`（新）：每次**有變動**的匯入一筆：`kind, file_sha256, row_count, inserted, updated, unchanged, imported_by, created_at`。
- `teachers`、`invite_codes` 的 `role` 多 `kb_manager`；五個資料表的 `school_track` 多 `comprehensive`。（`invite_codes` 後來在 issue #267 移除。）

## usage_logs 新事件

誰（`teacher_id`）、何時（`created_at`）之外，`payload` 為：

| 事件 | payload |
|---|---|
| `knowledge_imported`、`vocabulary_imported` | `{ batch_id, sha256, rows, inserted, updated, unchanged }`（每次正式匯入都記，沒有變動也記；`dry_run` 不記） |
| `demo_knowledge_retired` | `{ retired, by_category }` |

## 前端

- **知識庫管理** `/knowledge`：只有 `pi` 與 `kb_manager` 在頂端列看得到入口。其他角色直接開這個網址會看到「這個頁面只開放給計畫主持人與知識庫管理員」，頁面不會呼叫任何管理端點（呼叫了也是 403）。內容：目前內容（各學校類型的課綱條目數、詞彙表各級詞條數、示範條目與「停用示範條目」、最近的匯入與檔案 SHA-256）、匯入課綱條目、匯入詞彙表（選檔 →「預覽」→「確認匯入」；一次只有一個匯入在等確認）、查看條目與查看詞彙表（只能看，可篩選，一次 20 筆）。
- **後台管理** `/admin`（只有 `pi`）：邀請碼的角色多「知識庫管理員」、學校類型多「綜高」（邀請碼後來在 issue #267 移除）；知識庫匯入移到知識庫管理頁，其餘不變。
- 初次使用的備課偏好問卷不會擋在知識庫管理頁前面。
- 課綱查詢用在課例 SOP 的目標步驟（`web/src/api/knowledge.ts` 的 `searchCurriculum`）；詞彙級別分析用在學習單的詞彙檢核。

## 尚未有的資料

- **學測、統測歷屆考題：完全沒有。** 規格 §9.6 的「歷屆考題能力對應度」無資料可做。
- 各來源文件的**官方原始連結**：交付的 PDF 沒有附網址，系統目前只能顯示文件名稱、版本與頁碼，不由工程端或模型填寫網址。
- 技高、綜高兩份語文領綱的發布日期（PDF 內未標示）與詞彙表的使用授權，待計畫確認。
# Phase 2.4：語意索引與混合檢索

以下為**新增或變更**；未提到的端點維持原樣。Migration `0011_embeddings.sql`。評估見 [`RETRIEVAL_EVAL.md`](../RETRIEVAL_EVAL.md)。

## 重點

- 知識庫條目可以建立**語意索引**（embedding 向量）。檢索時同時用原本的關鍵字（英文詞＋中文二字組）與語意相似度排序，再合併（混合檢索）。英文教材或目標因此也找得到中文條文；只用關鍵字時一條都找不到。
- **語意索引是加分，不是依賴**：沒設定模型（`EMBEDDING_PROVIDER=none`，預設）、模型逾時或出錯、條目還沒建索引時，一律退回只用關鍵字，AI 功能、匯入與啟動都不會因此失敗或變慢超過查詢逾時（預設 2.5 秒）。
- 過濾條件不變：學校類型（含 `both`）、`kind`、`stage`、`subject`、只取未停用的最新版本，都在排序**之前**套用；語意相似度只在這些候選內排序。
- 條文仍一律由資料庫依代碼帶出；模型只能引用檢索清單中的代碼（[LLM_VALIDATION.md](../LLM_VALIDATION.md)）。語意索引只改變「哪些條目進清單、排第幾」。

## 設定（環境變數）

| 變數 | 預設 | 說明 |
|---|---|---|
| `EMBEDDING_PROVIDER` | `none` | `openai_compatible`（國網中心）\| `fake`（測試用，決定性）\| `none` |
| `EMBEDDING_BASE_URL` | – | `openai_compatible` 必填，例如 `https://portal.genai.nchc.org.tw/api/v1`；呼叫 `{base}/embeddings` |
| `EMBEDDING_API_KEY` | – | Bearer 金鑰。國網中心的 embeddings 金鑰與對話模型的金鑰**不同** |
| `EMBEDDING_MODEL` | `embeddinggemma-2` | |
| `EMBEDDING_DIMS` | `768` | 必須等於模型輸出的維度；不符的回應視為失敗 |
| `EMBEDDING_QUERY_TIMEOUT_MS` | `2500` | 檢索時等查詢向量的上限，超過就只用關鍵字 |
| `EMBEDDING_TIMEOUT_SECS` | `60` | 建立索引時每批（32 條）的上限 |

設定值不合法（未知的 provider、缺 `EMBEDDING_BASE_URL`、維度不是數字或超過 16,000）時**不會擋住啟動**：語意索引關閉，啟動紀錄寫一行警告。金鑰不會出現在紀錄或錯誤訊息（錯誤只記 HTTP 狀態碼）。

## 嵌入的內容

每個條目嵌入一段文字（`kb_embeddings::embed_text`）：

- 課綱條目：`科目｜學習表現或學習內容｜類別名稱：條文`，例如 `英語文｜學習表現｜語言能力（讀）：<條文>`。**不含代碼**：代碼對模型只是符號，精確代碼另以代碼比對（`curriculum_by_codes`）。四種寫法的比較見 RETRIEVAL_EVAL.md。
- 其他條目（文法、SIOP 等）：`標題：內容`。超過 2,000 字的截斷。
- 教師備課經驗（`teacher_cases`）沒有向量，也不參與知識庫檢索（原本只有已移除的教案建議會用到，#400）。
- 查詢：送出的文字去頭尾空白，取前 2,000 字。同一段查詢在同一個執行個體內只嵌入一次（最近 64 筆的快取）。

## 資料表

- `knowledge_items.embedding`（`vector(1024)`，從未使用）**移除**。
- `knowledge_embeddings`（新）：每個 `knowledge_items` 列（＝一個版本）一筆：`model`、`dims`、`content_hash`（嵌入文字與版本標記的 SHA-256）、`embedding`（`vector`，不固定維度）。檢索**只讀目前設定的 `model`＋`dims`** 的列；換模型時舊向量自動被忽略，重新建立後取代。768 維的列有 HNSW 索引（cosine）；目前的檢索在已過濾的候選內精確計算相似度（幾千條只要數毫秒，也不會因近似搜尋漏掉過濾後的條目）。
- `embedding_jobs`（新）：每次建立索引一筆：`target`（`knowledge` \| `materials`，預設 `knowledge`）、`trigger`（`import` \| `edit`＝平台教材變動 \| `manual` \| `startup`）、`model`、`dims`、`status`（`running` \| `done` \| `failed`）、`total`、`embedded`、`error`、`started_by`、時間。
- `retrieval_logs` 新增：`method`（`keyword` \| `hybrid` \| `all`＝全部條目都給模型、沒有排序）、`embedding_model`、`fallback_reason`（有設定模型卻沒用上的原因：`empty_query`、`embedding_timeout`、`embedding_failed`、`no_vectors`、`vector_lookup_failed`）、`candidates`（回傳的條目依序：`{ item_code, keyword_rank, keyword_score, vector_rank, similarity, fused }`）。

## 建立索引

- **匯入後自動**：課綱或知識庫匯入**提交之後**，在背景開始；匯入的回應不等它。啟動時也會在背景補做缺少的部分（第一次部署、換模型、上次中斷）。
- **冪等**：一列的 `model`、`dims`、`content_hash` 都相符就不再嵌入。沒有變動的重複匯入不會開始建立。
- **可續做**：每批 32 條，每批存一次；失敗的批次重試 2 次，仍失敗就停下並記在 `embedding_jobs.error`，已存的保留，下次從缺少的繼續。
- 同時只有一個建立在跑；跑的期間又有匯入，結束時會再掃一次。停用（舊版本）條目的向量會被刪除。

## 教材的語意索引

教材（`purpose = material`、有文字或有圖片描述，包含平台教材和老師自己的教材）另外建立索引，供教材搜尋找出內容相近的教材（`docs/SEARCH.md`「語意搜尋」）。老師自己的教材只有本人搜尋得到；文字會送到嵌入服務，「隱私說明」頁有寫。

- `material_chunks`：每份教材切成約 600 字的段落（`start_char`、`char_len` 是字元位置），每段一個向量；`material_embedding_state`：每份教材的 `model`、`dims`、`content_hash`（版本標記、標題、類別、全文的 SHA-256）、`chunk_count`。刪除教材時一併刪除。沒有向量索引，精確掃描（約一千五百列）。
- 觸發：啟動時、之後每 10 分鐘（新增或改過的老師教材由這一次補上，所以剛存的教材最多 10 分鐘後才找得到相近內容）、管理員新增或修改（標題、類別、標籤）平台教材之後、平台教材 OCR 完成之後、知識庫頁的「建立語意索引」（`rebuild`，`force` 同時重做教材）。和知識庫共用同一個「一次只跑一個」的背景工作，知識庫先、教材後；每份教材一個交易（刪舊段落、寫新段落、更新狀態），每批 32 段，失敗重試 2 次；連續 3 份失敗就停下，錯誤記在 `embedding_jobs`，下次從沒做完的繼續。

## 端點

### 知識庫管理（`pi` 或 `kb_manager`，`manage_knowledge`）

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/admin/knowledge/embeddings` | – | `EmbeddingStatus` |
| POST | `/api/admin/knowledge/embeddings/rebuild` | `{ force?: boolean }`（可不帶內容；`force` 全部重做，預設只補缺少或過期的） | `202` `EmbeddingStatus & { started: boolean }`（`started: false`：已有一次在跑）；沒設定模型 → `409` |

```ts
interface EmbeddingStatus {
  enabled: boolean;              // false：沒設定模型，只用關鍵字
  provider: "none" | "fake" | "openai_compatible";
  model: string | null; dims: number | null;
  active_items: number;          // 使用中的條目（含示範條目）
  embedded: number;              // 有目前模型向量的使用中條目
  other_model: number;           // 舊模型或其他維度的向量（檢索不用）
  running: boolean;
  job: { id; trigger; model; dims; status; total; embedded; error: string | null; created_at; finished_at } | null;  // 最近一次（知識庫）
  materials: {                   // 教材的語意索引
    total: number;               // 有文字或有圖片描述的教材（purpose = material，平台和老師自己的）
    embedded: number;            // 有目前模型索引的
    chunks: number;              // 它們的段落數
    job: { …同上，total／embedded 以教材份數計 } | null;  // 最近一次教材的建立
  };
}
```

`usage_logs` 新事件 `knowledge_embeddings_rebuild`：`{ force, model }`。

### 教師端變更

- `GET /api/knowledge/curriculum`：有 `q` 時用混合檢索；回應多 `method: "keyword" | "hybrid"`，每筆多 `similarity?`（hybrid 才有）；`score` 仍是關鍵字分數，只靠語意找到的條目為 0。`ranked` 在 hybrid 時為 `true`。沒有 `q` 時照舊依代碼列出。
- SOP 目標（`POST /api/lessons/:id/sop/objectives`）：條目不超過 150 條的學校類型（普高、綜高）照舊全部給模型（`method: "all"`）；超過的（技高 331 條）以混合檢索取前段、再依代碼補滿 150 條。

## 排序與融合

`retrieval::fuse`：加權倒數排名融合。

```
fused = 1.0 × (關鍵字分數 / 本次最高關鍵字分數) / (60 + 關鍵字名次)
      + 1.0 / (60 + 向量名次)
```

- 關鍵字名次為並列名次（同分同名次）；沒有關鍵字命中或沒有向量的條目，該項為 0。
- 同分依相似度高者、再依代碼。
- 參數由 RETRIEVAL_EVAL.md 的 31 題決定；k 與權重的其他組合差異在雜訊範圍內。

## 前端

知識庫管理頁多「語意索引」區塊：「1,352 條中 1,352 條已建立語意索引」、模型與維度、舊模型的向量數、最近一次的結果（中斷時顯示原因與已完成數），以及「建立語意索引」按鈕（全部完成時為「重新檢查」）。建立中每 1.5 秒更新進度。沒設定模型時只顯示「尚未設定語意索引模型，目前只用關鍵字檢索。」

---

# Phase 2.2：教材與註記

以下為**新增或變更**；未提到的端點維持原樣。Migration `0009_materials.sql`。依據：《學習單產生器：教師選項與 SOP 整合規格》§4.2、§4.4、§9.7、§10 第 23–28 項，`docs/BLUEPRINT.md` §13.3（教材只屬於一位教師、不共用、不訓練；刪除即實際刪除原檔與衍生資料）。給規格 §12 第 1、11、12、13 項的回覆在 `docs/ENGINEERING_REPLY.md`。外部資源搜尋（§4.3）不在這一版。

## 重點

- **教師自己的教材庫**：貼上文字、上傳檔案、或記下一個網址。只有擁有者看得到；其他人存取任何一份都是 404。
- **原檔放物件儲存**（`STORAGE_BACKEND=s3|fs|none`，見 README「教材檔案儲存」），瀏覽器從不直接連到儲存空間。
- **刪除是真的刪除**：原檔物件、擷取的文字與段落、註記、課例連結一起刪；課例 SOP 留下「教材已刪除」，逐字引文從 SOP 與 AI 紀錄移除（見「刪除」）。
- **註記另外存**，不改教材；每則可勾「提供給 AI」（預設不勾）。只有勾了、沒隱藏、找得到位置的註記會給 AI，並標明是教師註記。註記不會出現在學生版或任何學生端輸出。
- 課例 SOP 第 1 步改用教材庫（貼上、從教材庫選、上傳），舊的 `lesson_sop_materials` 搬進教材庫後刪除。

## 能力（capability）

新增 `use_materials`（教材庫）：目前所有角色都有（每個帳號都可以備課）；放成能力是為了日後要收窄時只改 `auth::role_can` 一處。`GET /api/me` 的 `capabilities` 多這一項；`GET /api/config` 多 `uploads_enabled: boolean`。

## 可以上傳什麼

| 類型 `kind` | 副檔名 | 單檔上限 | 處理 |
|---|---|---|---|
| `document` | `.txt` `.docx` `.pdf` | 20 MB | 擷取文字（見下），可註記、可給 Manna 分析 |
| `image` | `.png` `.jpg`（`.jpeg`）`.webp` `.gif` | 10 MB | 保存、在檢視區顯示；開啟 OCR 時辨識文字（Phase 2.10） |
| `audio` | `.mp3` `.m4a` `.wav` | 30 MB | 保存、瀏覽器內建播放器（可拖曳）；不分析 |
| `video` | `.mp4` `.webm` | 100 MB | 同上 |
| `text` | （貼上） | 50,000 字 | 程式分段 |
| `link` | （網址） | 2,000 字元 | 只存網址、標題、來源說明；**不抓取網頁**。要出題時老師把內文貼進同一份教材（見「修改課文」，#583） |

- 每位教師：檔案合計 1 GB、教材 300 份（任何類型）。上傳時同時最多處理 2 個（其餘排隊）。
- 先看副檔名，再看檔頭（magic bytes）：副檔名對但內容不符（例如改名的執行檔、叫 `.png` 的 HTML）→ 400。`.doc`、`.ppt`、`.svg`、`.html` 等一律不收。
- 同一位教師重複上傳同一個檔案（SHA-256 相同）→ 409，訊息說已經在哪一份。
- 回應的 `Content-Type` 由伺服器依副檔名決定，並一律加 `X-Content-Type-Options: nosniff`、`Content-Security-Policy: default-src 'none'; sandbox`、`Cache-Control: private, no-store`；文件以下載（attachment）回應，圖片與影音以 inline 回應。

## 文字擷取與段落

- **TXT**：UTF-8（含 BOM）、UTF-16（有 BOM）、Big5；分段規則與貼上的文字相同。
- **DOCX**：讀 `word/document.xml` 的每個段落（含表格內的段落與文字方塊），依文件順序；追蹤修訂中刪除的文字（以及其中的 tab 和符號）不算；tab 與換行視為空白。要學生填的空格在文字裡寫出來：加底線的一段空白（空格、全形空格、tab、U+F020）寫成 `______`，中間只有數字的寫成 `__21__`；Wingdings 的箭頭寫成 `←`、`→`。讀法改了就加 `materials::docx::READER_VERSION`（記在 `materials.reader_version`），伺服器啟動時把舊版讀的**平台** Word 檔重讀一次（`materials::reread`）：段落 id 沿用（比對時不看空格），文字有變才 `revision` + 1，之後更新語意索引和試題索引。
- **PDF**：純 Rust（`pdf-extract`）逐頁擷取。有空行時以空行分段，沒有時以「句末標點＋明顯短於最長行」判斷段尾；行尾連字號斷字會接回。每段記下起始頁碼（`page`）。
- **掃描的 PDF**（沒有文字層）：`text_status = "no_text"`，原檔照常保存與下載；開啟 OCR 時在背景辨識文字（見「Phase 2.10：掃描檔與 OCR」）。讀不出來（加密、損壞、解析器不支援的字型）：`failed`，開啟 OCR 時同樣改用 OCR 辨識。超過 300,000 字的文件只保留前面（`text_truncated = true`），原檔完整保存。
- 段落 `id`（`p1`…）在同一份教材內穩定且不重複使用：貼上的文字修改後，文字沒變的段落沿用原 id，教材的 `revision` 加 1；**舊文字不保留**。上傳的檔案不能改文字（要換請刪除後重傳，或另外貼上）。

## 型別

```ts
type MaterialKind = "text" | "document" | "image" | "audio" | "video" | "link";
type MaterialTextStatus = "ready" | "no_text" | "failed" | "not_applicable";

interface Material {            // 清單用，不含文字
  id: number; kind: MaterialKind; origin: "paste" | "upload" | "url";
  title: string; source_note: string; url: string | null; filename: string | null;
  content_type: string | null; size_bytes: number; sha256: string | null;
  has_file: boolean;            // 有原檔可預覽／下載
  text_status: MaterialTextStatus; text_truncated: boolean; page_count: number | null;
  paragraph_count: number; word_count: number; revision: number;
  created_at: string; updated_at: string;
  lessons: Array<{ lesson_id: number; lesson_title: string; unit_title: string }>;
  worksheet_count: number; annotation_count: number;
}
interface MaterialDetail extends Material {
  text: string;
  paragraphs: Array<{ id: string; no: number; text: string; page?: number;
                     group?: string;    // 題組：同一題組的段落（「第 6 至 10 題為題組」那行、文章與各題）共用，例如 "6-10"（只有考卷）
                     front?: true;      // 考卷的封面文字（作答注意事項、計分方式、著作權說明）；沒選段落時不納入
                   }>;
}

interface MaterialAnnotation {
  id: number; material_id: number;
  quote: string;                // 標記的原文（伺服器從段落取，不採用用戶端送的文字）
  note: string; share_with_ai: boolean; hidden: boolean;
  anchor: {                     // 註記「現在」在哪裡，每次讀取時重新定位
    status: "ok" | "moved" | "lost";     // lost → 前端顯示「需要重新確認位置」
    paragraph_id: string | null; paragraph_no: number | null;
    start: number | null; end: number | null;   // 段落文字內的 UTF-16 位置（與瀏覽器選取相同）
  };
  created_at: string; updated_at: string;
}
```

`SopMaterial`（Phase 2.1）多了 `kind`、`origin`、`url`、`filename`、`has_file`、`text_status`、`text_truncated`、`page_count`，段落可能有 `page`；`version_no` 現在是教材的 `revision`。`SopState` 多 `material_deleted: boolean`；`GET …/sop/versions` 每列多 `material_deleted`。

## 端點（登入即可；只能存取自己的教材，其他人的回 404）

| Method | Path | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/materials` | `?lesson_id=`（選填：只列連到該課例的） | `{ materials: Material[], usage: { used_bytes, quota_bytes, count, max_count }, limits: { files: [{ ext, kind, max_bytes }], max_pasted_chars, max_note_chars }, storage: "s3"\|"fs"\|"none", uploads_enabled }`，新到舊 |
| POST | `/api/materials` | `{ kind: "text", title?, source_note?, text, lesson_id? }` 或 `{ kind: "link", title?, source_note?, url, lesson_id? }` | `MaterialDetail` |
| POST | `/api/materials/upload` | `multipart/form-data`：`file`（必填）、`title`、`source_note`、`lesson_id`；`read_layout=true` 只有初稿檢核的上傳會送（PDF 一律先用 OCR 讀版面，見「初稿檢核：上傳的初稿怎麼分區塊」） | `MaterialDetail`，同一份檔案已在教材庫時加 `reused: true`；`read_layout=true` 而沒有讀版面時加 `draft_note: { reason, message }`（見「初稿檢核」的「上傳表單」）。`title` 空白時用檔名。儲存未設定 → 503 `unavailable`「這個環境還沒有設定檔案儲存空間…」 |
| GET | `/api/materials/:id` | – | `MaterialDetail` |
| PUT | `/api/materials/:id` | `{ title?, source_note?, text?, url? }` | `MaterialDetail`。`text` 只限貼上的教材和網址教材（網址教材貼上的內文就地存入，網址保留，#583；不能改成空白：不要了請刪除），`url` 只限網址教材 |
| DELETE | `/api/materials/:id` | – | `{ deleted: true, annotations: number, lessons: number[] }`（見「刪除」） |
| POST | `/api/materials/:id/file-link` | – | `{ url, expires_at }`：給 `<img>`／`<audio>`／`<video>` 用的 60 分鐘連結（見下）。沒有原檔 → 404 |
| GET | `/api/materials/:id/file` | Bearer 權杖，或 `?t=<file-link 的權杖>`；`?download=1` 改為下載；支援 `Range: bytes=…` | 原檔（200 或 206；範圍不合 416） |
| GET | `/api/materials/:id/thumbnail` | Bearer 權杖 | 預覽圖（JPEG，寬 480 px）：上傳的 PDF 第 1 頁或圖片。見「知識庫：教材牆與預覽圖」 |
| PUT／DELETE | `/api/lessons/:id/materials/:material_id` | – | 把教材連到課例／取消連結（多對多）。課例 SOP 第 1 步正在用的教材不能在這裡取消（409，請到第 1 步換教材） |
| GET | `/api/materials/:id/annotations` | – | `MaterialAnnotation[]`，依閱讀順序；隱藏的也列（`hidden: true`），找不到位置的排最後 |
| POST | `/api/materials/:id/annotations` | `{ paragraph_id, start, end, note?, share_with_ai? }` | `MaterialAnnotation`。範圍必須在該段落內；一份教材最多 500 則；註記 ≤ 2,000 字、標記 ≤ 2,000 字 |
| PUT | `/api/annotations/:id` | `{ note?, share_with_ai?, hidden?, anchor?: { paragraph_id, start, end } }` | `MaterialAnnotation`。`anchor` 用於教師重新確認位置 |
| DELETE | `/api/annotations/:id` | – | `{ deleted: true }`。只刪註記，教材不變 |
| GET | `/api/materials/:id/annotations/ai` | – | `{ material_id, notes: Array<{ annotation_id, paragraph_id, paragraph_no, quote, note }>, prompt_block }`：**只有**勾了提供給 AI、未隱藏、找得到位置的註記 |

### 為什麼是後端串流，不是 MinIO 的 presigned URL

`file-link` 發的是**本站 API** 的連結：權杖以後端程序內的隨機金鑰（HMAC-SHA256）簽章，綁定教材 id、教師 id 與到期時間；使用時仍重新檢查教材存在且屬於該教師。所以 MinIO 不必對外開放、連結外流也打不開別人的東西、教材一刪除連結立即失效。代價是檔案流量經過後端，影音以 Range 分段傳送，對 2 核心主機可以接受。

### 給 AI 管線的註記

Rust 端：`materials::annotations::shared_with_ai(db, teacher_id, material_id)` 回傳上述 `notes`，`ai_context_block(&notes)` 產生 prompt 文字，開頭固定為「教師註記（教師自己寫的備課筆記，不是教材原文，也不是外部來源；只供理解教學重點，不得寫進學生版）」。這是註記進入任何 AI 管線的唯一入口；沒勾的註記不會被讀到。輸入快照記錄註記時比照教材：只記 id 與雜湊，不記內容（學習單產生器接上時遵守）。

## 註記的定位

- 存的是：段落 id、段落內 UTF-16 起訖位置、標記的原文（由伺服器從段落取出）、前後各 32 字的上下文，以及做註記時教材的 `revision`。
- 每次讀取重新定位：同段同位置文字相同 → `ok`；同段內找得到原文（有多處時取上下文最吻合、再取最近）→ `moved`；別的段落中有一處明顯最吻合 → `moved`；否則 `lost`（前端顯示「需要重新確認位置」，註記內容保留，教師可重新選取位置或刪除）。
- 前端選取若落在英文單字中間，會延伸到整個單字；跨段落的選取不能成為一則註記（請只選一段）。

## 刪除

`DELETE /api/materials/:id` 依序：

1. 刪除儲存空間中的原檔物件（以及它的預覽圖，見「知識庫：教材牆與預覽圖」；其他教材也是同一個檔案時預覽圖保留）。**刪不掉就整個不刪**，回 503「原檔沒有刪除成功…所以這份教材還沒有刪除」（預覽圖刪不掉時是「預覽圖沒有刪除成功…」）；儲存未設定而教材有原檔時同樣不刪。
2. 同一個交易內：刪除教材列（文字、段落）、註記、課例與學習單連結；用到它的 SOP 版本 `material_id` 設為 null、`material_deleted = true`，指向它段落的參照改名為 `m<id>-p3`（不會被誤認為下一份教材的段落），**從它逐字引用的片段**（分析與語言重點的 `evidence`）換成「［教材已刪除］」；這些課例的 AI 紀錄（`ai_interactions.output`、`lesson_sop_jobs.result`）中的逐字引文與教材名稱同樣移除。教師自己寫的分析、目標、任務都保留。
3. `material_deletions` 記一筆（教材 id、類型、大小、是否有原檔、註記數、時間；沒有標題、檔名、雜湊或內容），`usage_logs` 記 `material_deleted`。

教師自己的教材還是某個範本的範例時，這裡不刪（409，請刪除範本，原檔會跟著一起刪）；刪除範本時範例也走同一條刪除路徑。見「我的範本：刪除範本連同原檔」。

前端在頁面上確認，明說「永久刪除、無法復原」以及會一起刪掉什麼、哪些課例會顯示「教材已刪除」。

## 課例 SOP（Phase 2.1）的變更

- `PUT /api/lessons/:id/sop/material` 另收 `{ material_id: number }`（從教材庫選）與 `{ material_id: null }`（從課例移除，教材留在教材庫）；原本的 `{ title, source_note, text }`（貼上）照舊。空白 `text` 也是「從課例移除」，**不再**代表刪除。
- 貼上：課例目前的教材是貼上的、且沒有其他課例或學習單在用 → **就地修改**（revision + 1，舊文字不保留）；否則建立一份新的貼上教材，段落 id 接續原本的教材（文字沒變的段落沿用 id）。
- 換教材時，SOP 內容裡指向舊教材段落的參照改名為 `m<舊教材 id>-p3`，換回來時復原；前端把找不到的段落顯示為「原段落已變更」。
- 教材不再隨 SOP 版本保存：舊版本顯示的是教材**現在**的樣子（`material_version_no` 是當時的修訂次數）。這是硬刪除規則的必然結果。
- 沒有文字的教材（圖片、影音、還沒貼上內文的網址、掃描的 PDF）可以是第 1 步的教材，但請 Manna 分析時回 400「這份教材沒有可以讀的文字…」。
- AI 紀錄：第 3 步課綱檢索的查詢字串改為只記教師自己的文字與教材的字數＋雜湊（`retrieval_logs.query_text`、`input_snapshot.retrieval.query`）；工作列多 `material_id`。

## 舊資料搬遷（`0009_materials.sql`）

- 每個「最新 SOP 版本仍有教材」的課例：把**最新**那一份 `lesson_sop_materials` 變成該教師的一份貼上教材（標題、來源說明、文字、段落與 id 計數照搬，`revision` = 原本的版本號），並連到該課例；所有指向該課例舊教材列的 SOP 版本改指向它。
- 較早的教材文字，以及教師已經移除教材的課例的文字：**不搬、隨舊表一起刪除**；曾經有教材的版本標 `material_deleted = true`。
- 已記錄的 `sop_objectives` 檢索查詢字串改寫為字數＋雜湊。
- `lesson_sop_materials` 刪除。

## usage_logs 新事件

| event | payload |
|---|---|
| `material_created` | `{ material_id, kind, origin, ext?, size_bytes?, text_status? }` |
| `material_deleted` | `{ material_id, kind, lessons }`（`lessons` 是受影響課例數） |

## 前端

- **`MaterialViewer`**（`web/src/components/material/MaterialViewer.tsx`）：一個元件兩種用法。
  - `mode="panel"`：課例 SOP 第 2–7 步的「對照教材」、備課庫教材的檢視，從左側滑出。
  - `mode="pane"`：與工作區並排的一欄，可拖曳或用方向鍵調整寬度（320–760px，記在瀏覽器）、收合成直立的「對照教材」、全螢幕。學習單產生器使用：
    ```tsx
    <div className="material-split">
      <MaterialViewer mode="pane" materialId={id} />
      <div className="material-split-main">…設定、結果或編修區…</div>
    </div>
    ```
  - Props：`materialId: number | null`、`mode`、`open?`／`onClose?`（panel）、`material?`（已有資料時免再請求）、`empty?`（沒有教材時顯示）、`defaultCollapsed?`（pane）。
  - 1100px 以下 pane 改為蓋在頁面上；760px 以下兩種都是全螢幕的教材頁，頂端固定「收起教材」。
  - 內容：印刷樣式、頁邊段落編號、PDF 頁碼分隔、註記（藍色底線＋藍色淡底小塊，絕不用金色）、選取文字出現「加註記」、提供給 AI、修改、隱藏／顯示隱藏的註記、刪除（頁內確認）、重新確認位置；圖片／音訊／影片以瀏覽器內建元件預覽，可下載原檔；網址教材顯示連結（新分頁開啟）。
- **備課庫 → 教材**：列出教材（類型、段數、頁數、大小、註記數、用在哪些課例）、上傳檔案／貼上文字／加入網址（每種都有隱私與著作權提醒）、改名、永久刪除（頁內確認）。
- **我的教材的網址卡片**（#583）：還沒有內文的網址教材，「用這篇出題」換成「貼上內文後出題」，下面一直顯示「網址只會收藏連結，出題需要課文內文」（也是按鈕的無障礙說明，不靠滑鼠移上去）。按了開啟貼文視窗，帶入教材標題、顯示來源網址；存好後清單重新讀取，這張卡的「用這篇出題」選單自動打開、焦點在第一個工具。取消不送出；存檔失敗時原因留在視窗裡，教材不變、也不新增教材。
- **課例第 1 步**：貼上文字、從教材庫選、上傳檔案；有教材時可修改（貼上的）、換一份、從這個課例移除；教材被刪除時顯示「教材已刪除」。

---

# Phase 2.9：教材參考、我的教材、學習單範本

以下為**新增或變更**；既有端點只多了選填欄位與回應欄位。Migration `0017_library_areas.sql`。

教材與學習單分開：平台有兩個參考區「平台教材」（知識庫的課綱、詞彙表、歷屆學測／統測英文試題）與「學習單範本」；教師自己上傳的是「我的教材」，自己的學習單範例移到「我的範本」。挑選教材或範本用一個像商店的視窗：搜尋框、有數量的分類籤、篩選籤、卡片格。管理員（`pi`、`kb_manager`）上傳與管理平台的兩個區。

**這一版沒有**：把考卷切成一篇篇文章（OCR）、自動匯入範例、推薦。分類與標籤先放好。

## 資料

- `materials` 新增：
  - `scope`：`personal`（只有擁有者，和以前一樣）｜`platform`（所有教師可讀可用，只有 ManageKnowledge 能改或刪）。
  - `purpose`：`material`（教材）｜`worksheet_sample`（學習單範例，版型的來源）。範例不會出現在教材清單。
  - `category`：平台教材用固定清單（伺服器檢查）：
    - 平台教材（`purpose = material`）：學測英文、統測英文、課綱、詞彙表、考試說明、其他。
    - 範例與範本（`purpose = worksheet_sample`）：字彙、文法句型、閱讀理解、課文講義、自學講義、寫作、聽說、學習反思、其他。
    - 個人的教材通常是空字串。
  - `tags TEXT[]`：自由標籤（例如年度 `114`、`試題`、`參考答案`、`三民`）。每個 ≤20 字、每列最多 12 個；前後空白去掉、重複的去掉（保留第一次的寫法與順序）。超過 → 400。
  - **補資料**：當過版型 `source_material_id` 的教材，`purpose` 改成 `worksheet_sample`。
- `worksheet_templates` 新增 `scope`、`category`（範本清單；可以是空字串）、`tags`。平台範本來自一份平台的範例教材。
- 平台的列保留上傳的管理員為 `teacher_id`（稽核用）。管理員自己的「我的教材」不包含她上傳的平台教材，個人額度也不算。

## 存取

- **平台的列**：每位登入的教師都可以**讀**（清單、詳細、文字、原檔 `/materials/:id/file` 與 `file-link`、`/worksheet-templates/:id`），也可以**用**（學習單與備課對話的 `material_id`／`template_id`、`template_material_id`、`POST /api/worksheet-templates { material_id }`）。改與刪只有 ManageKnowledge：其他人經由 `PUT`／`DELETE /api/materials/:id`、`PUT`／`PATCH`／`DELETE /api/worksheet-templates/:id`、`POST …/retry` 都是 **403**（版型的訊息請教師「另存成我的範本」）。ManageKnowledge 經由這些教師端點也可以改（和管理端點同一套規則）。
- **個人的列**：只有擁有者，和以前一樣；別人的 id → 404。
- **課例連結與課例 SOP 第 1 步**仍然只接受自己的個人教材（平台教材 → 404）。
- **用平台教材做學習單**照常留下教材快照：之後平台教材被刪，已經做好的學習單不受影響。平台範本被刪，學習單的 `template` 變成 null，內容保留。
- **註記是個人的**：在平台教材上，每位教師只看得到、只能改刪自己的註記；`annotation_count`、`GET …/annotations`、`GET …/annotations/ai` 與送給 AI 的註記都只算這位教師自己的（`material_annotations.teacher_id`）。教材詳細的 `lessons`、`worksheet_count` 同樣只算自己的。平台教材被刪時，所有人的註記一起刪除。

## 範例離開「我的教材」

- 用個人教材做出版型（任何路徑：`POST /api/worksheet-templates`、備課對話的 `template_material_id`、照我的學習單做的上傳），那份教材的 `purpose` 就變成 `worksheet_sample`（`updated_at` 不變）。平台教材不會被改。
- 教師上傳與貼上可以帶 `purpose`（上傳是 multipart 欄位，貼上與網址是 JSON 欄位；預設 `material`；其他值 → 400）。照我的學習單做的範例上傳送 `worksheet_sample`。
- `GET /api/materials` 預設只列 `purpose = material` 的個人教材；`?purpose=worksheet_sample` 列自己的範例；`?purpose=material` 同預設。有 `lesson_id` 而沒有 `purpose` 時，列出連到該課例的所有教材（不分用途）。`?purpose=worksheet_sample&orphaned=true` 只列沒有任何範本在用的範例（見「我的範本：刪除範本連同原檔」）。
- 備課對話「找教學資源」比對的「自己的教材」只看「我的教材」（個人、`purpose = material`）。

## 型別

```ts
// 既有型別多的欄位
interface Material { /* …既有欄位… */
  scope: "personal" | "platform"; purpose: "material" | "worksheet_sample";
  category: string; tags: string[];
}
interface WsTemplateSummary { /* …既有欄位… */ scope: "personal" | "platform"; category: string; tags: string[]; }

interface MaterialCard {
  id: number; title: string; scope: "personal" | "platform"; category: string; tags: string[];
  kind: string;
  file_type: "pdf" | "docx" | "text" | "image" | "audio" | "video" | "link";  // .txt 上傳與貼上的文字都是 text
  page_count: number | null; paragraph_count: number; word_count: number;
  excerpt: string;            // 文字的前 280 字，空白合併成一個空格（沒有文字時是 ""）
  text_status: string; looks_like_worksheet: boolean; created_at: string;
  exam_paper: boolean;        // 是考卷的平台教材（每個 area 都有這一欄）
  owner_label: "Manna 知識庫" | "我";
  uploaded_by?: string;       // 只有管理清單：上傳者的研究編號
  size_bytes?: number;        // 只有管理清單
  match?: { fields: string[]; snippet: string | null };  // 只在搜尋有詞時
}
interface TemplateCard {
  id: number; title: string; scope: "personal" | "platform"; status: "extracting" | "ready" | "failed";
  category: string; tags: string[];
  worksheet_kind: string; instruction_language: string;   // 還沒有版本時是 ""
  section_count: number; section_titles: string[];        // 前 6 個 title_pattern
  source_material: { id: number; title: string; file_type: string; page_count: number | null } | null;
  updated_at: string; owner_label: "Manna 範本" | "我";
  uploaded_by?: string; size_bytes?: number;               // 只有管理清單（size_bytes 是範例原檔的大小）
  match?: { fields: string[]; snippet: string | null };   // 只在搜尋有詞時
  error?: string | null;                                   // 只有管理清單：讀取失敗的原因
}
interface Facet { key: string; count: number }
interface BrowsePage<C, F> { items: C[]; next_cursor: string | null; facets: F; total: number }
type MaterialBrowse = BrowsePage<MaterialCard, { categories: Facet[]; tags: Facet[]; file_types: Facet[] }>;
type TemplateBrowse = BrowsePage<TemplateCard, { categories: Facet[]; tags: Facet[]; langs: Facet[] }>;
```

## 瀏覽（登入即可）

| Method | Path | 查詢參數 | 回應 |
|---|---|---|---|
| GET | `/api/browse/materials` | `area=reference\|papers\|mine`（預設 `reference`）、`q`、`category`、`tag`（可重複，全部都要符合）、`file_type`、`fits_lesson=true`、`sort=relevance\|new\|title`（有搜尋字時預設 `relevance`，否則 `new`）、`cursor`、`limit`（預設 24，最多 60） | `MaterialBrowse`。`area=reference` 有搜尋字且語意索引可用時，還會找出**內容相近**的平台教材（規則見 `docs/SEARCH.md`「語意搜尋」）：它們也算在 `total` 與 facets 裡，`match` 是 `{ fields: ["similar"], snippet }`（`snippet` 是最相近的一段，約 110 字，超過加「…」）；`sort=relevance` 時關鍵字排名與向量排名融合，`new`、`title` 照指定排序。嵌入失敗、逾時或沒設定模型時只用關鍵字，不回錯誤。`area=mine` 不做語意搜尋。`area=papers`（平台教材）同 `reference`，但只有是考卷（試卷）的平台教材，見「試卷：大題與相關檔案」 |
| GET | `/api/browse/templates` | `area=platform\|mine`（預設 `platform`）、`q`、`category`、`tag`、`lang=英文\|中文\|中英並用`、`sort`（同上）、`cursor`、`limit` | `TemplateBrowse` |

- 列：`reference` = 平台 + `material`；`mine` = 自己的個人 + `material`。`platform` = 平台範本中 `ready` 的；`mine` = 自己的範本（任何狀態）。
- `fits_lesson=true`：有文字（`text_status = ready`）且至少 1 段。段數不設上限（以前是 1–40 段）；網頁的篩選名稱是「有文字、可直接出題」。
- **搜尋** `q`（最多 200 字）：規則同 `docs/SEARCH.md`。在空白與 `、，,；;。` 切成最多 8 個詞，**每個詞都要出現在某個欄位**（不同詞可在不同欄位，所以「115 試題」找得到標題 115、標籤試題的教材）；含英文字母的 ASCII 詞要整個單字相符（可加 `s`／`es`：`ai` 不會中 daily），其他詞（中文、數字）是不分大小寫的子字串。
  - 教材欄位：`title`（標題）、`category`（分類）、`tags`、`note`（`source_note`）、`text`（全文）。
  - 範本欄位：`title`、`category`、`tags`、`kind`（`worksheet_kind`）、`material`（範例教材的標題）；不比對全文。
  - 相關度＝每個詞取它出現的最重欄位的權重後加總（標題 5、分類／標籤／`kind` 3、`note`／`material` 2、全文 1）。
- **排序** `sort`：`relevance`（分數高到低，再 `created_at, id` 由新到舊）、`new`、`title`。`q` 有詞且沒給 `sort` 時預設 `relevance`；沒有詞時預設 `new`，明說 `relevance` 也當作 `new`。
- **`match`**（卡片欄位，只在 `q` 有詞時出現）：`{ fields: string[]; snippet: string | null }`。`fields` 是有命中的欄位名（教材依 `title`、`category`、`note`、`tags`、`text` 的順序；範本依 `title`、`category`、`kind`、`material`、`tags`）；`snippet` 是全文第一個命中處前後約 110 字（前後被截斷以「…」表示），教材全文沒命中以及範本一律為 `null`。
- **facets** 只依 `area` 與 `q` 計算（不看其他篩選），所以每個籤顯示選它會有幾筆。分類依上面的固定清單順序（再來是其他值；空字串不列）；標籤依數量多到少（最多 40 個）；`file_types` 依 pdf、docx、text、image、audio、video、link；`langs` 依 英文、中文、中英並用。只列數量大於 0 的。`facets.all`＝符合 `area` 與 `q` 的全部筆數（「全部」籤；沒有分類的也算，所以可能大於各分類的和）。
- `total`：符合 `area`、`q` 與所有篩選的總數。
- **cursor**：`new` 依 `created_at, id` 由新到舊、`title` 依 `title, id` 的穩定 keyset；`relevance` 用略過筆數（`r.<offset>`，清單不大）。不透明字串，照 `next_cursor` 原樣送回；換了 `sort` 的 cursor → 400。
- 參數值不合（`area`、`file_type`、`lang`、`sort`（需為 relevance、new 或 title）、`limit` 不是數字、`fits_lesson` 不是 true/false、cursor 讀不懂）→ 400。

## 試卷：大題與相關檔案（#676，Migration `0127_exam_files.sql`）

教師在「平台教材」只看到考卷：打開一份、選一個大題，再進四個設計入口；設計畫面可以打開這份考卷的相關檔案。

| Method | Path | 回應 |
|---|---|---|
| GET | `/api/materials/:id/exam` | `{ sections: ExamSection[], references: ExamReference[] }`。讀得到的教材都可以（需 `UseMaterials`），否則照一般的 404；`references` 只有平台考卷有 |

```ts
interface ExamSection {
  title: string;                 // 「閱讀測驗」
  label: string;                 // 「閱讀測驗（第 35–46 題）」；不知道題號時只有 title
  first: number | null; last: number | null;
  paragraph_ids: string[];       // 不含大題標題行、頁碼頁首與封面；選擇題型的大題另不含作答說明
  preview: string;               // 文字的前 200 字
}
interface ExamReference { kind: "scoring" | "guide" | "features" | "answers" | "analysis"; label: string; id: number; title: string }
interface MaterialExam { section: string | null; references: ExamReference[] }
```

- **大題**由已存的段落文字找（`materials/exam/sections.rs`），所以一行一段的 PDF、OCR、Word 檔與重建過的考卷都適用；沒有大題標題的文字是空陣列。`填充`、`中譯英`、`作文` 等非選擇題型的「說明／提示」是題目的一部分，保留。
- **`MaterialExam`** 出現在四個回應的 `material_exam`：`PrepSession`、`SopState`、`WorksheetState`、初稿檢核的詳情。教材不是平台考卷時是 `null`。`section`：用整個大題時是它的 `label`，幾個整個大題用「、」接起來，只用某一大題的一部分是「閱讀測驗（部分段落）」，其他情形或沒有選段落是 `null`。學習單與初稿檢核把它存在教材複本（`material.source.section`），提示詞裡的教材名稱是「標題｜大題」。用大題做的備課對話、學習單和檔名自動帶大題名稱（「115學測英文_試題 閱讀測驗」），同一份考卷做的東西才分得出來；換大題時跟著改，教師改過的名稱不動。
- **哪些是考卷、哪個檔案屬於哪份考卷**（`materials/exam_files.rs`，全伺服器只有這一套檔名規則，考題例句的索引也用它）：看標題、檔名與標籤（考科看分類，考試說明等其他分類看名稱）。答題卷一律不列；含「評分、考試說明、學習指引、說明、特色、答案、解析／詳解」的是相關檔案；考卷是名稱有「試題／試卷」（含參考試卷）、或名稱看不出來而內文像考卷的檔案（課綱、詞彙表、考試說明這三類會附例題，不看內文）。
  - 只連同一種考試（學測、統測、統測外語群），且要看得出年度。
  - 參考試卷的檔案只屬於那一年的參考試卷；不是參考試卷的「起適用」檔案（考試說明）從那一年起屬於每一份考卷（含參考試卷），直到同一類的下一份；其他檔案屬於那一年的考卷（參考試卷除外）。
  - 同一類、同標題的 PDF 與 Word 只列一個（優先 PDF）。
- `exam_files`、`exam_references` 是從教材算出來的：瀏覽 `area=papers`／`reference`／管理清單、這個端點與 `material_exam` 讀取前先同步，沒有教材變動時只多一個查詢。

## 版型

| Method | Path | 請求 | 回應 |
|---|---|---|---|
| POST | `/api/worksheet-templates` | 多了選填 `category`（範本清單或空字串）、`tags: string[]` | 同前 |
| PUT／PATCH | `/api/worksheet-templates/:id` | 多了 `category?`（範本清單或 `""`）、`tags?`（陣列或逗號分隔字串）。讀取中也可以改分類與標籤（`title`、`content` 仍是 409） | `WsTemplateDetail`。平台範本 → 403（ManageKnowledge 除外） |
| POST | `/api/worksheet-templates/:id/copy` | – | 201 `WsTemplateDetail`：「另存成我的範本」。自己看得到的 `ready` 版型（平台的或自己的）複製成個人版型：`ready`、第 1 版是目前的內容（`origin = "teacher"`）、標題「<原標題>（我的版本）」、沿用範例教材（看原檔）、分類與標籤。還沒有內容（讀取中或失敗）→ 409；別人的個人版型 → 404 |

`GET /api/worksheet-templates`（清單）只列自己的個人版型。

**分類建議**：版型的分類是空的時，抽版型完成時由伺服器依 `worksheet_kind`（找不到再看標題）的關鍵字填上：單字／字彙／vocab → 字彙；文法／句型／grammar／sentence → 文法句型；閱讀／reading → 閱讀理解；自學 → 自學講義；課文／講義 → 課文講義；寫作／writing → 寫作；反思 → 學習反思；其他 → 其他（不分大小寫；「自學」比「講義」先比，「自學講義」才不會變成課文講義）。教師或管理員選了分類就不會被改。0017 之前的版型維持空字串。

## 管理（`pi` 或 `kb_manager`，`manage_knowledge`；其他人 403）

| Method | Path | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/admin/library` | `kind=materials\|templates`（預設 materials）、`q`、`category`，另可用瀏覽的 `tag`、`file_type`、`lang`、`sort`、`cursor`、`limit` | `MaterialBrowse` 或 `TemplateBrowse`，卡片多 `uploaded_by`、`size_bytes`（範本另有 `error`）。教材是所有平台教材（不含範例），搜尋同上（也找內容相近的教材）；範本是所有平台範本（任何狀態） |
| POST | `/api/admin/library` | multipart：`file`（或 `text`，可配 `title`）、`title?`、`category`（平台教材清單，必填）、`tags?`（逗號分隔，`,`、`，`、`、` 都可以）、`source_note?` | `MaterialCard`（含管理欄位）。平台教材，`purpose = material`；擷取和教師上傳相同。回應之後在背景建立這份教材的語意索引 |
| POST | `/api/admin/library/templates` | multipart：`file`（或 `text`）、`title?`、`category?`（範本清單；空的 = 讀完後建議）、`tags?` | 202 `TemplateCard`（`status: "extracting"`，回應在抽取開始之前讀出）。建立平台範例教材（`purpose = worksheet_sample`）與平台範本，抽版型和 `POST /api/worksheet-templates` 相同 |
| PATCH | `/api/admin/library/:id` | `{ title?, category?, tags? }`（`tags` 是陣列或逗號分隔字串） | `MaterialCard`。分類依那份教材的用途檢查；標題不可空白。標題或分類變了就在背景重建這份教材的語意索引 |
| DELETE | `/api/admin/library/:id` | – | `{ deleted, annotations, lessons }`（同教師刪除，真的刪除）。用它做的版型繼續可用，`source_material` 變成 null |
| PATCH | `/api/admin/library/templates/:id` | `{ title?, category?, tags? }` | `TemplateCard`。分類送 `""` 而版型已有內容時，立刻依內容建議 |
| DELETE | `/api/admin/library/templates/:id` | – | `{ ok: true }`。真的刪除；它的平台範例教材（沒有其他版型在用時）與原檔一起刪 |
| POST | `/api/admin/library/templates/:id/retry` | – | 202 `TemplateCard`（`status: "extracting"`）。只有 `failed` 可以（其他 → 409） |

- 上傳的檢查與教師相同（副檔名、檔頭、單檔大小、同時最多 2 個）。重複的檔案（平台教材裡已有相同 SHA-256）→ 409「這個檔案已經在平台教材庫裡了（…）」；教師個人的教材庫不算重複。
- **容量**：教師的 1 GB／300 份不適用；所有平台原檔合計以 `PLATFORM_LIBRARY_BYTES`（預設 5 GB）為上限，超過 → 400「平台教材庫的空間不夠…」。原檔存在 `platform/` 之下。
- **範本上傳**：檔案要讀得到文字、不超過 30000 字（和 `POST /api/worksheet-templates` 同樣的 400 訊息）；不合格時什麼都不存（檔案與教材列都沒有）。
- 非管理員經過這些端點一律 403（在讀取上傳內容之前）。

## usage_logs 新事件

`worksheet_template_copied`（`template_id`、`from_template_id`、`from_scope`）、`library_material_updated`、`library_template_updated`。`material_created` 多了 `scope`、`purpose`；`material_deleted`、`worksheet_template_deleted` 多了 `scope`；平台範本的 `worksheet_template_created` 多了 `scope`。

## 程式進入點

範圍與分類規則 `materials::catalog`；瀏覽與管理清單的查詢、卡片 `materials::browse`；存取 `materials::store::{readable, owned, writable}` 與 `worksheet::template::store::{readable, writable}`；端點 `routes::browse`、`routes::library_admin`、`routes::templates::copy`。
# Phase 2.10：掃描檔與 OCR

以下為**新增**；既有端點只多了回應欄位與 409。Migration `0018_ocr.sql`。

老師和管理員會上傳掃描的 PDF、手機拍的課本頁面、掃描的舊學習單。以前這些只會得到「讀不到文字（可能是掃描檔）」；有些 PDF 有文字層但內容是亂的（滿是零寬字元、表格被拆散）。現在用國網中心的 `chandra-ocr-2` 逐頁辨識：它回傳**有版面標籤的 HTML**（`<div data-bbox="x0 y0 x1 y1" data-label="Section-Header|Text|List-Group|Table|Picture|Page-Header|Page-Footer|…">`）。

## 設定（環境變數，README「掃描檔文字辨識」）

| 變數 | 說明 |
|---|---|
| `OCR_PROVIDER` | `none`（後端程式沒設時的預設：什麼都不變）、`openai_compatible`（`docker-compose.yml` 也就是正式環境的預設；要關掉就在 Coolify 設 `none` 再重新部署）、`fake`（測試；`AI_PROVIDER=fake` 且沒設這個變數時的預設） |
| `OCR_BASE_URL`、`OCR_API_KEY` | 沒設時沿用 `EMBEDDING_BASE_URL`、`EMBEDDING_API_KEY` |
| `OCR_MODEL` | 預設 `chandra-ocr-2` |
| `OCR_PICTURE_MODEL` | 描述 PDF、DOCX 和圖片檔裡的圖的模型，用同一個閘道與金鑰，預設 `gemma-4-31B-it`（`docs/SEARCH.md`「圖片內容」） |
| `OCR_TIMEOUT_SECS` | 每一頁請求的時限，預設 120 |
| `OCR_MAX_PAGES` | 每個檔案最多辨識幾頁，預設 40；其餘略過並註明 |
| `OCR_CONCURRENCY` | 全站同時辨識的頁數（全域 semaphore），預設 2；同時處理的檔案數也以此為上限 |

設定有誤只會關掉 OCR 並在啟動日誌警告。Docker 映像安裝 `poppler-utils`（`pdftoppm`、`pdfinfo`）和 `poppler-data`（沒有內嵌中文字型的 PDF 靠它畫出中文）。

## 什麼時候辨識

上傳後在背景自動辨識（上傳的回應先回來，`ocr.status = "queued"`）：

1. **圖片**（`kind = "image"`：png、jpg、webp、gif 第一格）：一律。
2. **沒有文字層的 PDF**（`text_status = "no_text"`），以及**文字層讀不出來的 PDF**（`failed`：例如 Word 轉出、用 CID 字型的考卷，解析器放棄但頁面照樣能轉成圖；真正加密或損壞的檔案在轉圖時失敗，記為 OCR 失敗）：一律。
3. **文字層看起來壞掉的 PDF**：程式依擷取出的原始逐頁文字判斷（`materials::ocr::poor_text`，不呼叫模型），**任一條件成立**就辨識：
   - 零寬或格式字元（U+200B–U+200F、U+FEFF、U+2060）**超過**全部字元的 2%；
   - 平均每頁可見字元（不含空白、控制與格式字元）**少於** 80；
   - 非空白行中，長度 1–2 字（去掉頭尾空白與格式字元）的行**超過** 40%；
   - 取代字元 U+FFFD **超過** 5 個；
   - **沒有行結構**（`materials::ocr::unbroken_text`）：有些匯出程式（例如用文字方塊排版的 Word、Canva 學習單）放字的方式解析器跟不上，整頁變成一行、照畫的順序排、跨行的字黏在一起，上面各條都量不出來（字元本身沒壞）。一頁有**至少** 400 個可見字元、而且平均每個非空白行**超過** 300 字，算這一頁沒有行結構；這樣的頁占全份可見字元**至少** 25% 就辨識。印刷的一行約 100 字，橫式小字或被併成一行的雙欄約 200 字，所以一般 PDF 不會觸發；一本長書裡偶爾一頁這樣也不觸發。頁數**超過** `OCR_MAX_PAGES` 的 PDF 不因這一條辨識：OCR 只讀前 `OCR_MAX_PAGES` 頁，換掉文字反而會少內容（字元本身是對的，只是順序亂）；字元壞掉的（上面幾條）照樣辨識。一行一題的考卷不會觸發，考卷重建（`materials::exam`）照舊。
4. **初稿檢核的上傳**（`read_layout=true`）：PDF 一律辨識，不看文字層，用來讀版面（見「初稿檢核：上傳的初稿怎麼分區塊」）。上傳表單寫明「上傳的 PDF 會先用文字辨識服務讀取版面，再由 Manna 分成區塊。」。辨識過（`done`／`failed`，例如重新上傳同一份已有 OCR 文字的檔案）的不重跑。**不辨識**、回應帶 `draft_note` 的情況（`prep::draft_review::upload::read_layout`）：初稿文字已超過檢核上限（辨識完也會被拒）；頁數超過 `OCR_MAX_PAGES`（只讀得到前幾頁，檢核會因內容不完整被拒，文字層卻是完整的）；同一份檔案已在教材庫、而且有東西建立在它的段落上（註記、連到的課例、引用它的 SOP、對話、範本、以它為課文的學習單或初稿檢核，`materials::store::in_use`）：辨識會換掉它的文字與段落 id。後兩種照文字層分區塊，和以前一樣。
5. **手動**：`POST /api/materials/:id/ocr`（「用 OCR 重新讀取」，文字看起來不對時）。
6. **啟動時補跑（知識庫）**：每次啟動（接手未完成的工作之後），`scope = "platform"`、從沒跑過 OCR（`ocr.status = "none"`）、而且今天上傳會自動辨識的檔案——`no_text`／`failed` 的 PDF 與圖片——各開一次辨識（`materials::ocr::backfill_platform`），例如 OCR 上線前已上傳的知識庫考卷。老師自己的檔案不補跑，用「用 OCR 重新讀取」。辨識過（`done`／`failed`）的不會再跑。

DOCX 與 TXT 從不辨識。`OCR_PROVIDER=none` 時以上都不發生（手動 → 503）。

## 流程

- **PDF → 圖**：`pdftoppm -png -f n -l n -scale-to-x 1400 -scale-to-y -1 -singlefile`，一次一頁，寬 1400 px（A4 約 170 dpi，就是實測讀得乾淨、一頁約 10 秒的大小），放在暫存資料夾，工作結束即刪除。頁數用擷取時數到的，數不到時用 `pdfinfo`。
- **圖片**：解碼（GIF 取第一格）、依 EXIF 方向轉正、長邊縮到 1600 px 以內；不需要轉正也不需要縮小的 PNG／JPEG（≤ 4 MB）原樣送出。PNG／GIF 重新編碼成 PNG，JPG／WebP 成 JPEG（品質 90）。解不開的圖 ≤ 4 MB 時原樣送，否則失敗。
- **請求**：`POST {base}/chat/completions`，`{"model":"chandra-ocr-2","max_tokens":4000,"messages":[{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,…"}},{"type":"text","text":"OCR this page to markdown."}]}]}`，一頁一個請求，取 `choices[0].message.content`（輸出被 `max_tokens` 截斷時也照用）。逾時、5xx 或連線中斷重試一次；仍失敗的頁記下來，其他頁繼續。
- **HTML → 段落**（`materials::ocr::html`，純函式）：依 chandra 回傳的順序（不依 bbox 重排）；去標籤、解 HTML entity、去零寬字元、合併空白（兩個中日韓字元之間不補空格）。

  | 標籤 | 變成 |
  |---|---|
  | `Section-Header` | 自己一段（區塊保留標籤，所以仍知道它是標題） |
  | `Text`、`Caption`、`Footnote`，以及其他未列出的標籤 | 一段 |
  | `List-Group` | 每個 `<li>` 一段（巢狀項目各自一段，依閱讀順序；`<li>` 外的文字自成一段） |
  | `Table` | 每個 `<tr>` 一段，儲存格以 ` \| ` 相接（空儲存格保留位置，全空的列略過） |
  | `Page-Header`、`Page-Footer`、`Picture`（以及 `Image`、`Figure`） | 不進文字；圖片計數 |

  `List-Group`／`Table` 裡找不到 `<li>`／`<tr>` 時當一般文字。整頁沒有任何有標籤的元素（純 HTML 或 markdown）時，每一行一段（`#` 開頭的行視為標題）。
- **結果**：教材的 `text`、`paragraphs`（每段有 `page`，圖片是第 1 頁）換成辨識結果，`text_status = "ready"`、`text_source = "ocr"`；文字和原本相同的段落沿用原 id，文字有變時 `revision` 加 1。字數上限與上傳相同（300,000 字，超過截斷並 `text_truncated = true`；因頁數上限略過頁時也是 `true`）。`looks_like_worksheet` 依辨識後的文字重算。舊的註記照常重新定位（多半變成「需要重新確認位置」）。
- 原始逐頁區塊存在 `materials.ocr_pages`（不在 API 回應裡；初稿檢核依它分區塊，之後也給依 `Section-Header` 切分考卷用）：`[{ page, blocks: [{ label, text, bbox: [x0,y0,x1,y1] | null }], pictures, error? }]`。表格與清單的區塊文字一列／一項一行。`pictures` 是該頁圖片數（「此頁有 n 張圖」只放在這裡，不寫進文字）。
- **沒有一頁成功**：`ocr.status = "failed"`，`ocr.error` 說明，教材文字不變。**部分頁失敗或略過**：`done`，`ocr.error` 是附註，例如「第 2 頁沒有辨識成功。」「這份檔案有 52 頁，只辨識了前 40 頁。」。**都讀了但沒有字**：`done`，附註「辨識完成，但沒有找到文字。」，教材文字不變。
- **紀錄**：每一頁的每一次呼叫一筆 `ai_interactions`（`module = "material_ocr"`，重試是 `attempt = 2`、`retry_of`）；`input_snapshot` 只有教材 id、頁碼、圖的位元組數、SHA-256 與 content type、prompt 與 `max_tokens`；`output` 只有 `{ chars }`（輸出長度）。**從不記圖或文字。** `usage_logs`：`material_ocr_requested`（手動）、`material_ocr_finished`（狀態、頁數、失敗頁、略過頁、字數）。

## 型別變更

```ts
interface Material {            // 清單、單一教材、上傳回應（以及之後 browse 的 MaterialCard）
  /* …既有欄位… */
  ocr: {
    status: "none" | "queued" | "running" | "done" | "failed";
    done_pages: number;         // 已處理的頁（成功或失敗）
    total_pages: number;        // 要辨識的頁數（PDF 頁數不明時先是 0）
    error: string | null;       // failed：原因；done：附註（失敗或略過的頁）或 null
  };
  text_source: "file" | "ocr";
}

interface PrepTurn {
  /* …既有欄位… */
  phase?: "ocr";                // 這一輪在等範本的 OCR（「Manna 正在辨識掃描檔（3／8 頁）」）；其他時候沒有這個欄位
  ocr?: { done_pages: number; total_pages: number };   // 與 phase 一起出現
}
```

- **OCR 進行中**（`queued`／`running`），`text_status` 維持原狀（例如 `no_text`、`not_applicable`，文字層壞掉的 PDF 是 `ready` 但文字是舊的）。

## 端點

| Method | Path | 請求 | 回應 |
|---|---|---|---|
| POST | `/api/materials/:id/ocr` | – | 202 `MaterialDetail`（`ocr.status = "queued"`，`done_pages = 0`）。只限自己上傳的 PDF 與圖片，其他 400「只有上傳的 PDF 與圖片可以用 OCR 重新讀取。」；已在辨識 → 409；OCR 未開啟 → 503；別人的 → 404 |

**OCR 進行中的教材**：建立學習單（`POST /api/worksheets` 的 `material_id`，備課對話做學習單的輪次也是）、建立備課對話（`material_id`）、建立版型（`POST /api/worksheet-templates`，以及對話裡重試版型）→ 409「這份檔案正在辨識文字（第 n／m 頁），完成後再試一次。」（`n` 是正在辨識的頁 = 已完成頁數＋1，不超過 `m`；頁數還不知道時是「這份檔案正在辨識文字，完成後再試一次。」）。

**唯一的例外：`POST /api/prep-sessions` 的 `template_material_id`（照我的學習單做）。** 範本還在辨識時不擋：建立一個新版型（已有一個由這份範本、還在 `extracting` 的版型時沿用它），第一輪照 Phase 2.8 等版型（`running`、`worksheet: null`），回應的這一輪多 `phase: "ocr"`、`ocr: { done_pages, total_pages }`。OCR 完成後版型才開始讀取（範本的其他檢查此時才做，不合格時版型 `failed`、訊息照 Phase 2.8），讀好後照舊建立學習單。OCR 失敗時版型 `failed`（「這份學習單的文字辨識（OCR）沒有成功，所以沒有讀出版型…」），這一輪跟著 `failed`。201 的回應在任何背景工作開始前讀出。

等 OCR 期間，版型每 5 秒更新 `extract_started_at`，所以版型與這一輪都不會被當成中斷；這一輪的中斷計時改為從「建立時間」與「版型開始讀取時間」較晚的一個起算。

## 重啟

- 啟動時（應用程式只跑一個實例），上一個程序留下的 `queued`／`running` 一律**接手續做**：換一個新的 `ocr_started_at`（每一次寫入都以它為條件，所以舊容器若還在跑，下一次寫入就停），已在 `ocr_pages` 的頁不再辨識。OCR 或檔案儲存現在沒有開啟、或沒有原檔時改成 `failed`（「系統更新後無法繼續這次文字辨識…」）。
- 讀取教材清單、單一教材與手動辨識時，這個程序沒有在做、而且開始超過 `OCR_TIMEOUT_SECS × 頁數 + 120` 秒的辨識改成 `failed`（「文字辨識中斷了…」），可以再按「用 OCR 重新讀取」。
- 等 OCR 的版型工作不跨重啟：重啟後版型照 Phase 2.5 的規則逾時變成 `failed`，這一輪跟著 `failed`；按「再試一次」會用辨識好的文字重新讀取。

## 測試用假 OCR（`OCR_PROVIDER=fake`）

每頁回傳固定的 HTML：`Section-Header`「Page n」、兩個 `Text`（第一個是「Scanned text on page n」加上檔名裡的大寫標記，例如 `scan LESSON9.pdf` → `LESSON9`；第二個含 HTML entity）、一個 `Picture`、一個 `Page-Footer`。檔名標記：`FAKE_OCR_FAIL` 第 2 頁失敗（兩次都失敗）、`FAKE_OCR_DOWN` 每頁都失敗、`FAKE_OCR_SLOW` 每頁 2 秒、`FAKE_OCR_WORKSHEET` 每頁改回傳一份虛構的學習單（`Page-Header`、標題、姓名欄、內容目標、❶ 與 ❷ 開頭的大題和一個沒有編號的 `Section-Header`，含 `List-Group`、`Table`、`Picture`、`Page-Footer`），裡面有三個 OCR 常見的錯字（`earIy`、網址裡的 `vide0`、頁碼 `4O`）給初稿檢核校正。

## 其他

- 資料（`0018_ocr.sql`）：`materials.text_source`、`ocr_status`、`ocr_done_pages`、`ocr_total_pages`、`ocr_error`、`ocr_pages`、`ocr_started_at`，以及開放中工作的部分索引。
- 程式進入點：`materials::ocr`（`poor_text`、`unbroken_text`、`wants_auto`、`check_idle`、`start_manual`、`open_layout_run`、`recover`、`backfill_platform`）、`materials::ocr::job`（背景工作；`in_order` 依頁排好逐頁區塊）、`materials::ocr::html`（HTML → 區塊／段落）、`materials::ocr::render`（`pdftoppm`、圖片）；範本等 OCR：`worksheet::template::extract::spawn_after_ocr`。

# 知識庫：教材牆與預覽圖

以下為**新增**；沒有新的資料表或 migration。

`/knowledge`（只有 `manage_knowledge`：`pi`、`kb_manager`）改名為「知識庫」，分兩個分頁：

- **教材**（預設）：所有平台教材（即 `GET /api/browse/materials?area=reference` 的列）排成一面像 Pinterest 的牆：卡片依內容有各自的高度（PDF 第 1 頁、圖片、或文字的前幾行），用 CSS columns 排成數欄，手機上一欄。上面是瀏覽的搜尋框、分類籤（facets）、只看籤與標籤。點卡片打開預覽視窗：PDF 的第 1 頁在左、擷取的文字與段落在右（教材檢視的唯讀版，不載入註記），圖片與影音在檢視裡直接顯示，可下載原檔。頁首「上傳教材」連到「教材與範本管理」（`/admin/library`）。
- **課綱條目與詞彙**（`?tab=curriculum`）：原本的目前內容、語意索引、CSV 匯入、查看條目與詞彙表，功能不變。

## 預覽圖

| Method | Path | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/materials/:id/thumbnail` | Bearer 權杖（`If-None-Match` 選填） | 200 `image/jpeg`；304（`If-None-Match` 相符） |

- **權限**同原檔（`GET /api/materials/:id/file`）：`use_materials`，而且這位教師讀得到這份教材（自己的，或平台的）；別人的個人教材 → 404。沒登入 → 401。
- **有預覽圖的教材**：上傳的 PDF 與圖片（有原檔）。其他（DOCX、TXT、貼上的文字、網址、影音）→ 404「這份教材沒有預覽圖（只有上傳的 PDF 與圖片有）。」，前端改顯示文字的前幾行。
- **怎麼做**：PDF 用 `pdftoppm` 把第 1 頁轉成寬 480 px 的圖（與 OCR 同一個轉圖程式）；圖片依 EXIF 方向轉正、縮到寬 480 px、高 1440 px 以內（只縮小不放大）。一律輸出 JPEG（品質 80），透明的地方變白色。全站同時最多轉 2 份（semaphore）。
- **保存**：第一次轉好後存進檔案儲存空間 `thumbs/w480/<原檔 SHA-256>.jpg`，之後直接讀出。同一個檔案（相同 SHA-256）的教材共用一張；讀得到其中任一份教材的人本來就有這個檔案。存不進去時照樣回應，下次再轉。
- **刪除**：硬刪除教材時（`DELETE /api/materials/:id`、`DELETE /api/admin/library/:id`），沒有其他教材持有同一個檔案就一併刪除預覽圖；刪不掉時整個不刪（503），和原檔相同。
- **HTTP 快取**：`Cache-Control: private, max-age=3600`、`ETag: "<SHA-256>-w480"`（教材的原檔不會被換掉）、`Vary: Authorization`（共用電腦換帳號登入時不會拿到上一個帳號的快取）；另有 `X-Content-Type-Options: nosniff`、`Content-Security-Policy: default-src 'none'; sandbox`。
- **錯誤**：儲存空間沒有設定 → 503；原檔不在儲存空間 → 404；原檔暫時讀不到 → 503；沒有安裝 `pdftoppm` → 503「這個環境沒有安裝 PDF 轉圖工具（pdftoppm），無法產生預覽圖。」；PDF 加密或損壞、圖片解不開 → 404「這份檔案轉不成預覽圖（可能已加密或損壞）。」。前端遇到任何錯誤都改顯示文字卡片。
- 前端用帶權杖的 `fetch` 取圖（轉成 blob URL），卡片接近畫面時才要。
- 程式進入點：`materials::thumbnail`（`preview`、`shrink`、`forget`）、`routes::library::thumbnail`。

# 長教材、斷行的貼上文字與「回上一步」

來源：老師從 PDF 複製一篇文章貼上，每一個折斷的行都成了一段（一篇 10–20 段的文章變成 132 段），產生被「超過 40 段」擋下，而且找不到改課文的地方。

## 貼上文字的分段

見「教材與段落」。貼上與 TXT 沒有空行時，一行一行折斷的文字會接回段落（沿用 PDF 的規則）；有疑問就每行一段。

## 不再有段數上限

以前 `MAX_AI_PARAGRAPHS = 40`：學習單產生（`POST /api/worksheets/:id/generate`、單一區塊重新產生、備課對話的學習單輪次）與 SOP 分析回 400，目標草擬與備課活動只讀前 40 段。現在**都不擋、不截斷**：

- 學習單：`worksheet::ai::check_material` 只要求至少一段。「完整學習單」的出題步驟的 `max_tokens` = `1500 + 600 × 段數`，最少 3000、最多 12000（`tasks_max_tokens`）；分層練習與閱讀理解的預算依題數，不依段數。
- SOP 分析：`analysis_max_tokens`（`1000 + 200 × 段數`，6000–12000）。
- 目標草擬（`objective_draft`）、備課活動／問答（`prep_activity`、`prep_ask`）：全部段落都標 `[第 n 段]` 送出。
- 教材庫瀏覽 `fits_lesson=true`：有文字、至少 1 段。
- 輸出被截斷或某段沒被涵蓋時，照原本的檢查與看得見的錯誤處理（缺段重做一次、仍缺的列出；`failed` 的輪次顯示訊息），不會默默少掉。
- 網頁的常數 `LONG_MATERIAL_PARAGRAPHS = 40`（`web/src/lib/longMaterial.ts`）只決定「比一般一節課長」的提醒。

## 提醒：這份課文比較長

教材超過 40 段、而且沒有「只選要用的段落」時，網頁在產生**之前**顯示（不擋、可以關）：

> 這份課文有 N 段，比一般一節課長；產生會比較久，後面的段落也比較可能寫得簡略。

三個動作：「修改課文」、「只選要用的段落」、「照樣產生」（照原樣送出；對話頁與學習單頁的「照樣產生」＝知道了，學習單頁的會同時開始產生）。出現的地方：

- 首頁快速框：附上文章後、送出前（貼上的文字用 `POST /api/materials/split-preview` 問段數；教材庫的教材用 `paragraph_count`）。
- 備課對話頁：教材的 `material_paragraphs` > 40 且沒有選段落時，顯示在「接下來可以」上面。
- 學習單頁：選項頁的產生鈕上面。

## 修改課文

- 貼上的教材（`origin = "paste"`）和網址教材（`origin = "url"`，#583：網址只收藏連結，老師貼上內文後就地存進同一份教材，網址、`kind = "link"` 都不變，之後就能出題）：`PUT /api/materials/:id` `{ title?, text, edit_from? }`（`edit_from`：`home`／`prep_session`／`worksheet`／`library`，只寫進研究紀錄，其他值忽略）。就地修改並重新分段，沒變的段落沿用 `id`。上傳的檔案不能改文字（原本的 400 訊息）：網頁改提供「只選要用的段落」或「換一份教材」／「回上一步」。
- 首頁：貼上的文字還沒存進教材庫，「修改課文」重新開啟貼上視窗（文字還在）；已在教材庫的用文字編輯視窗。
- 備課對話：編輯視窗存好後，對話讀的是教材庫的最新文字；選過的段落若有被改掉，只留還在的（全沒了就改回全部）。失敗的輪次的按鈕變成「重新產生」。
- 學習單頁：學習單的教材是一份複本，編輯後網頁再呼叫 `PUT /api/worksheets/:id/material-selection` 重新取一次複本（保留還在的選段）。

## 只選要用的段落

選的是這一次備課對話或這一份學習單要用的段落，**教材本身不變**。

| 位置 | 儲存 | 讀取 |
|---|---|---|
| 備課對話 | `PrepSession.options.paragraph_ids`（`PUT /api/prep-sessions/:id/material-selection`；也可在 `POST /api/prep-sessions` 的 `options.paragraph_ids` 一開始就給，教材要是教材庫的教材） | 之後每一輪都讀選的段落（含「重新產生」）；對話做出的學習單的教材複本也只有這些段落（`material.source.selected_ids`） |
| 學習單 | `WorksheetState.material.source.selected_ids`／`total_paragraphs`（`PUT /api/worksheets/:id/material-selection`；`POST /api/worksheets` 也可帶 `paragraph_ids` 配 `material_id`） | 產生、重新產生、檢查都只用這些段落 |
| 目標草擬 | `POST /api/objective-drafts` 的 `paragraph_ids`（配 `material_id`） | 只讀這些段落 |

- `paragraph_ids` 是教材庫那份教材的段落 `id`（`MaterialDetail.paragraphs[].id`），照教材的順序使用；`null` 或空陣列＝全部（考卷的 `front` 封面段落除外，除非整份都是封面；要用就明確選它）。最多 1000 個；不在教材裡的 `id` → 400「選的段落不在這份教材裡。請重新選一次。」
- 課例 SOP 也可以只用一部分（`PUT /api/lessons/:id/sop/material` 的 `paragraph_ids`，見 `lessons.md`「端點」）。
- `PrepSession` 多兩欄：`material_paragraphs`（教材有幾段，沒有教材是 `null`）與 `material_selected`（選的段落還在教材裡的有幾段；全部都用是 `null`）。
- 備課對話的 `PATCH` 送 `options` 時，已存的 `paragraph_ids` 保留（選段落只用上面的 `PUT`）。
- 學習單是唯一一份「複本」：沒有教材庫來源（`source.material_id` 是 `null`，例如空白教材）→ 400，請用「換教材」貼上要用的部分。學習單產生中 → 409。
- 選了之後，學習單的建議（`suggested`）與標題照新的教材重算；教師自己改過的設定保留（和「換教材」相同）。

## 失敗或提醒時的路：回上一步

任何一個因為教材而失敗或提醒的地方（長教材提醒、教材沒有文字、失敗的輪次、學習單產生失敗）都有**回上一步**，而且輸入不會不見：

- 首頁：快速框（文字、附的教材、範本、選的卡片、選的段落）每次改動都存進 `sessionStorage`（以瀏覽器歷史這一筆的 `location.key` 為鍵），所以送出後按瀏覽器的「上一頁」，回到的是填好的快速框。建立對話成功時另存一份給那個對話（`manna:prep-origin:<id>`）。
- 備課對話頁，失敗的輪次的按鈕：**回上一步**（回首頁，快速框照送出時的樣子填好；沒有那份暫存時——換了瀏覽器——用對話的第一個要求與教材重建）、**修改課文**、**只選要用的段落**、**再試一次**（教材改過之後叫**重新產生**）。對話標頭也有「修改課文」「只選要用的段落」。
- 首頁在建立對話之前失敗（例如教材沒有文字）：快速框原樣保留，錯誤下面有「修改課文」「換一份教材」「再試一次」。
- 學習單頁：產生失敗的訊息旁有「修改課文」「只選要用的段落」「再試一次」，從備課對話來的另有「回上一步」（回對話）。選項頁的設定沒有任何改變。教材欄也常駐「修改課文」「只選要用的段落」。
- 不在這個範圍：`/create/:tool` 的完整表單不暫存（它的「回上一步」是瀏覽器的上一頁）。

## 研究紀錄

不記錄任何文字，只記大小。

| 事件 | 時機 | 內容 |
|---|---|---|
| `material_text_edited` | `PUT /api/materials/:id` 且文字真的變了 | `material_id`、`from`（`home`／`prep_session`／`worksheet`／`library` 或 `null`）、`paragraphs_before`、`paragraphs_after`、`chars` |
| `prep_material_selection` | `PUT /api/prep-sessions/:id/material-selection` | `session_id`、`material_id`、`total`、`selected`、`all` |
| `worksheet_material_selection` | `PUT /api/worksheets/:id/material-selection` | `worksheet_id`、`material_id`、`total`、`selected`、`all` |
| `objectives_drafted` | （既有）多一欄 `selected`：是否只讀選的段落 | |

## 社群（Migration `0052_community.sql`、`0072_community_posts.sql`）

設計、隱私與研究紀錄見 [COMMUNITY.md](../COMMUNITY.md)。全部需要登入。主持人的研究開關 `community_enabled` 預設關閉：
關閉時下列教師端點（包括分享與取消分享）一律回 **503**「社群功能目前沒有開放。」，什麼都不讀不寫。
`GET /api/config` 多一欄 `community_enabled`。

第二個開關 `community_resources_enabled`（PI；**預設開啟**）管所有自由文字：說明文字、連結、圖片和資源貼文。
關閉時：標 ★ 的端點與所有圖片端點回 **503**「說明文字與資源分享目前沒有開放。」；分享學習單時帶非空的
`note` 或 `links` 被拒絕（503），空的視為沒有改動；學習單的回應 `note` 為 `""`、`links`／`images` 為 `[]`、
`has_note` 為 false。已存的內容不會刪除，再開啟就回來。`GET /api/config` 的 `community_resources_enabled`
在 `community_enabled` 關閉時一律是 false。

貼文共用的限制：說明／內容 ≤ 2000 字（去頭尾空白、`\r\n` 轉 `\n`）；資源標題 1–80 字；連結最多 5 個，
`url` 要能解析、只收 `http`／`https`、要有主機、不能含帳號密碼、≤ 500 字元，`label` ≤ 80 字（可空），
`kind` = `video`／`article`／`other`（預設 `other`）；請求的 `links` 整份取代原有的。
圖片最多 4 張、PNG／JPEG／WebP、每張 ≤ 5 MB；伺服器重新編碼成 JPEG（長邊 ≤ 1568 px），不留 EXIF／GPS 等中繼資料，
存在 `community/` 底下。上傳的圖片是**未發佈**的：只有擁有者讀得到，任何清單都不列；分享／儲存的請求帶
`images: [image_id…]`（要留下的圖片，依序，≤ 4、不重複、都要是這則貼文的，否則 400）時，伺服器在同一個交易裡發佈它們，
並刪掉這則貼文其他所有圖片（未發佈的上傳、擁有者移除的舊圖）與檔案；沒帶＝不變。所以按「取消」牆上什麼都不變
（細節與清掃見 COMMUNITY.md「圖片」）。回應裡的 `images` 都是已發佈的。

`link` = `{url, label, kind}`；`image` = `{id, width, height}`（用 `GET /api/community/post-images/{id}` 讀）。

| 方法／路徑 | 說明 |
|---|---|
| `GET`／`PUT /api/admin/community-settings` | PI。`GET` → `{enabled, resources_enabled}`（開關本身的值）。`PUT {enabled?, resources_enabled?}`（至少一個，否則 400）→ 同樣兩欄。`enabled` 預設 false、`resources_enabled` 預設 true；每個改動寫 `usage_logs`（`setting_changed`）。其他人 403 |
| `GET /api/worksheets/{id}/share` | 只有擁有者；別人的、已刪除的或還沒有內容的學習單 404。→ 這份學習單在「我的分享」的那一列（形狀同 `GET /api/community/mine` 的 `items[]`，不含 `match`）。「我的備課」的「分享」用它打開分享視窗 |
| `PUT /api/worksheets/{id}/share` | 只有擁有者（別人 404）。`{shared: true, name: "name"｜"anonymous", allow_remix?: bool}` 分享或改選項（第一次分享 `name` 必填，沒有預設；沒有內容的學習單 409；`allow_remix` 沒給：新分享為 true、改選項時維持原值）。`{shared: false}` 取消分享（立即生效，重複取消無害；貼文、說明、連結、圖片和收藏都留著）。另可帶 `note?`（≤ 2000 字）、`links?: [{url, label?, kind?}]`、`images?: [image_id…]`（沒帶＝不變；非空時需要第二個開關），以及 `process?: [ref…]`（一起分享的教師歷程，整份取代；沒帶：分享中＝不變，現在沒有在分享（第一次或撤回之後）＝不分享歷程；`shared: false` 時忽略；有不認得的 `ref` 400「有幾筆歷程已經不在了，請重新打開分享視窗再選一次。」，整個請求都不存）。→ `{id, post_id, shared, shared_at, name, allow_remix, hidden, note, links, images}`（`id` 是學習單；`post_id` 在還沒有貼文時是 `null`；`hidden`＝主持人已隱藏，仍是 `shared` 但沒有人看得到） |
| `GET /api/worksheets/{id}/share/process` | 可以一起分享的教師歷程（#713），只有擁有者（別人 404）。→ `{items: [{ref, kind, group, label, own, shared, parts: [{block_id, heading, text}]}]}`，依視窗的順序。`kind` = `core`／`chat`／`version`／`bookmark`／`followup`／`reflection`；`own`＝她自己寫的字；`shared`＝目前已分享（紀錄已刪除的仍列出，文字是分享時存下的）；`block_id` 為 `null`＝講整份學習單 |
| `GET /api/worksheets/{id}/blocks/{block_id}/explanation` | 副本裡一個大題的原作者紀錄；只有副本的擁有者（別人 404）。→ `{own, items: [{kind, group, label, own, parts}]}`：採用當時有、作者現在仍分享的項目，只含講這一區或整份的段落（`block_id` 是副本的區塊）；外層 `own`＝至少一筆是作者自己寫的。沒有東西可看（從來沒有、已撤回、被隱藏、刪除、取消勾選，或社群關閉）404「原作者已經不再分享這段說明。」。讀取不算打開 |
| `POST /api/worksheets/{id}/blocks/{block_id}/explanation/opened` | 說明已經顯示在畫面上 → `{first_opened_at}`。條件同上，而且 `own` 要是 true（否則 404）。只記第一次，之後都回第一次的時間 |
| ★ `POST /api/worksheets/{id}/share/images` | multipart 欄位 `file`；只有擁有者（別人 404）。替這份學習單的貼文上傳一張**未發佈**的圖（分享請求的 `images` 列了才上牆），還沒有貼文時先建立一筆沒有分享的貼文。→ 201 `image`；這則貼文已有 8 張未發佈的 409；格式不對／太大／壞檔 400 |
| `GET /api/community/worksheets` | 探索：所有分享中、未刪除的學習單（含自己的，`is_mine`）。查詢：`q`（搜尋字，≤ 100 字，規則見 `docs/SEARCH.md`；比對標題 5、學生任務 `labels` 3、內容／語言目標 `objectives` 2，不搜學習單內文；`%`、`_` 當一般字元）、`sort` = `relevance`（有 `q` 時的預設，相關程度高到低再依分享時間新到舊）／`newest`（沒有 `q` 時的預設）／`remixed`／`saved`（明確指定的排序優先；`relevance` 沒有搜尋字時等同 `newest`）、`output` = `worksheet`／`comprehension`／`tiered`／`vocabulary`／`pattern`、`level` = `basic`／`standard`／`advanced`（有這個版本）、`since_days`（1–366，只留最近 N 天內**分享**〔`shared_at`〕的，超出範圍 400）、`limit`（預設 24，最多 60）、`offset`。→ `{items: [Card], total, limit, offset}`。有搜尋字時每張 Card 多 `match: {fields: ("title"\|"labels"\|"objectives")[], snippet: null}`，沒有搜尋字時沒有 `match` |
| `GET /api/community/saves` | 我的收藏，最新收藏在前；同樣的查詢；有搜尋字時先依相關程度（其他 `sort` 值照舊被忽略）。→ 同上（含 `match`），每項多 `saved_at`，另有 `unavailable`（已取消分享或刪除、現在看不到的收藏數） |
| `GET /api/community/mine` | 我的分享：自己有內容的學習單，最近修改在前（`q`、`shared_only=true` 只列分享中且沒被隱藏的、`sort=remixed` 被借用最多的在前〔其次最近修改〕、`limit`、`offset`；`q` 規則與欄位同探索，有搜尋字時先依相關程度）。→ `{items: [{id, title, updated_at, shared, shared_at, name, allow_remix, saves, remixes, stickers, sticker_kinds, output, levels, cover, hidden, note, links, images, match?}], total, limit, offset}`（`sticker_kinds`＝`[{sticker, count}]`，這份學習單收到哪幾種貼紙各幾張，依預設順序、0 張的不列，算法和 `stickers` 相同所以加起來等於它，沒有誰送的；`hidden`＝主持人隱藏了；`note`／`links`／`images` 是自己的貼文內容，第二個開關關閉時為空） |
| `GET /api/community/mine/summary` | 我的分享的合計：`{remixes, stickers}`＝自己分享中的學習單被借用（拿來改）的總次數，與自己目前在牆上（分享中、沒被隱藏、未刪除）的學習單收到的貼紙總數（`stickers_received`）。社群關閉時同其他社群端點（503） |
| `GET /api/community/worksheets/{id}` | 預覽（唯讀）：`?level=` 選版本（預設第一個）。→ 下面的 `Meta` 加 `level`、`sheet`（學生版 `WsSheet`，含它印的圖）與 `note`、`links`、`images`（擁有者的說明、連結、圖片）。不在分享中、已刪除、被主持人隱藏 404。記 `community_view` |
| `GET /api/community/worksheets/{id}/images/{image_id}` | 預覽裡的一張圖（JPEG）；只有分享中、該位置目前的圖 |
| `POST`／`DELETE /api/community/worksheets/{id}/save` | 收藏／取消收藏 → `{id, saved}`。不能收藏自己的（400）；不在分享中 404（取消收藏不受限）；重複無害 |
| `POST /api/community/worksheets/{id}/remix` | 拿來改會一併收藏原版，已收藏時不重複寫入 → 201 `{worksheet_id}`（副本：內容含參考答案，但區塊的 `teacher_notes` 清空、`message` 為 `null`）。`allow_remix` 為 false 403；自己的 400；不在分享中 404 |
| `PUT /api/community/worksheets/{id}/sticker` | 送貼紙（或換一張）：`{sticker}`，只能是預設的 `perfect_for_class`、`thank_you`、`students_loved_it`、`so_useful`、`clever_idea`（沒有自由文字）→ `{id, my_sticker, stickers}`。一人一份學習單一張；同一張再送不變、不再記錄。自己的 400；不在分享中（取消、被隱藏、不存在）404；不是預設貼紙 400；社群關閉 503 |
| `DELETE /api/community/worksheets/{id}/sticker` | 收回自己的貼紙 → `{id, my_sticker: null, stickers}`（學習單已不在牆上時 `stickers` 是 0）；沒送過也回 200（不記事件）；社群關閉 503 |
| `POST /api/community/compose` | 挑大題合成：`{title?: 1–80 字（沒給或空白：「組合學習單」）, parts: [{worksheet_id, block_ids: [id…]}]}` → 201 `{worksheet_id, adapting}`（呼叫者自己的私人學習單；`adapting` 為 true 時 Manna 接著配合新課文調整）。另可帶 `mode`（`as_is` 預設｜`adapt`）、`material_id`、`paragraph_ids`、`material: {title?, text}`：`adapt` 必須給 `material_id` 或 `material`（否則 400「請先選一篇課文，或貼上課文。」），`as_is` 帶這些欄位 400；細節見 COMMUNITY.md「來源、逐區來源與「配合新課文調整」」。`parts` 與 `block_ids` 的順序就是新學習單裡區塊的順序，同一份學習單可以出現在不同的 part；最多 6 份不同的學習單、共 20 個區塊、同一區塊不能挑兩次、每個 part 至少一個區塊（違反 400）。來源要在牆上（貼文分享中、沒被主持人隱藏、學習單沒刪）且開放改編；**自己的學習單不論有沒有分享都可以挑**（已刪除 404、還沒有內容 400「這份學習單還沒有內容，不能挑大題。」）。別人的不在牆上、已刪除、不存在 404；沒開放改編 403，訊息都不帶標題。挑到不存在、已關閉或不印在學生版的區塊 400，訊息帶學習單標題；挑的區塊在新學習單的版本裡沒有任何內容可印也是 400。版本不同不算錯誤：新學習單的版本以第一份為準，其他來源的區塊改成對應的版本（見 COMMUNITY.md）。別人的區塊不帶 `teacher_notes`／`message`（自己的保留）。記 `community_compose`；`worksheets.entry = 'community_compose'` |
| `POST /api/community/compose/availability` | `{worksheet_ids: [id…]}`（最多 100）→ `{available: [id…], unavailable: [id…]}`：現在還能取用的（在牆上且開放改編，或是自己沒刪、有內容的）與不能的（取消分享、被隱藏、刪除、不開放、不存在），順序同請求。不記錄。網頁用它在合成失敗時找出要從組合籃拿掉的學習單 |
| `POST /api/community/worksheets/{id}/template` | 把「我的收藏」中仍在分享的學習單做成自己的 ready 版型 → 201（`WsTemplateDetail`）。未收藏、已取消分享或已刪除皆 404；只從公開的學習單內容重建版型，不讀原作者的私人版型或教材庫資料 |

`Meta`（探索、收藏、預覽的標頭，**沒有任何人的編號**）：
`{id, title, owner_name, shared_at, saves, remixes, stickers, my_sticker, is_mine, saved, allow_remix, output, levels}`（`stickers`＝貼紙數，`my_sticker`＝呼叫者自己送的那一張或 `null`；沒有誰送的）。
`owner_name` 依 `share_name`：`name` 是擁有者**現在**的公開名稱（清掉後顯示「一位老師」；沒有公開名稱時選 `name` 分享 400），`anonymous` 是「一位老師」。研究代號從不回給其他老師。學習單與資源都一樣（`code`、`surname` 在 `0098` 之後被拒絕，舊貼文已轉成 `name` 或 `anonymous`）。
每個有 `owner_name` 的地方（`Meta`、`ResourceCard`、`remixed_from`、`composed_from`、`block_sources`）另有 `owner_key`：她的名片代碼（#313，見下面「名片」），`owner_name` 是「一位老師」時為 `null`。`Meta` 與 `ResourceCard` 另有 `owner_avatar: {preset} | {image} | null`（匿名、沒有大頭貼或名片被主持人隱藏時 `null`；圖用 `GET /api/community/teachers/{owner_key}/avatar` 讀）。
`Preview`（預覽）另有 `blocks: [{id, label, title}]`：所選版本會印的區塊（學生版，依序；`label` 是印出的 A、B…，結語卡是 `""`），給「挑大題」用。
`Card` = `Meta` + `has_note`（有說明文字；第二個開關關閉時 false）+ `cover`（學生版 `WsSheet` 的開頭：最多 2 區、每區 3 題、沒有圖，沒有內容時 `null`）。

`WorksheetState`（`GET /api/worksheets/{id}` 等）多一欄 `remixed_from: {id, title, owner_name} | null`：
這份是拿社群的學習單改的，且原件仍在牆上（分享中、沒被主持人隱藏）、開關開著；否則 `null`。另有 `composed_from: [{id, title, owner_name}]`：
挑大題合成的學習單，列出仍在牆上的來源（依合成時第一次出現的順序；開關關著、沒有來源或都已取消分享／被隱藏時是 `[]`）。
`block_sources: [{block_id, id, title, owner_name?, is_mine}]`：合成的學習單各區塊的來源（只列最新版本裡還有的區塊；別人的來源只在仍在牆上、開關開著時列，
`owner_name` 是公開名稱或「一位老師」；自己的來源 `is_mine: true`、沒有 `owner_name`，已刪除不列；其他學習單是 `[]`）。
兩者的 `owner_name` 和 `Meta` 同一條規則，依來源貼文**現在**的 `share_name`。
`remixed_from` 與 `composed_from` 每一項另有 `version_no: number | null`：採用時複製的是原件的第幾版（`0141` 之前的副本與自己的來源是 `null`）。
`explanations: [{block_id, own}]`：副本裡**現在**打得開原作者紀錄的區塊（只列最新版本裡還有的；`own`＝裡面有作者自己寫的說明）；其他學習單是 `[]`。
合成的學習單 `remixed_from` 是 `null`。來源的 `remixes`（改編數）也算合成的學習單，每份合成一次，但只算別的老師合成的
（擁有者從自己的學習單合成不算）。

### 資源與貼文圖片（★ 需要兩個開關）

資源是不屬於學習單的貼文（影片、文章、圖片，加上老師自己的話）。`id` 是貼文編號。

| 方法／路徑 | 說明 |
|---|---|
| ★ `GET /api/community/resources` | 資源牆（含自己的，`is_mine`）。查詢：`q`（≤ 100 字；比對標題 5、連結名稱 `labels` 3、內容 `body` 1）、`sort` = `relevance`（有 `q` 時的預設）／`newest`／`saved`（`remixed` 當 `newest`）、`limit`（預設 24，最多 60）、`offset`（`cursor` 是 `offset` 的別名）。→ `{items: [ResourceCard], total, limit, offset}` |
| ★ `GET /api/community/resources/saves` | 我的收藏（仍在牆上的），最新收藏在前；同樣的查詢。→ 同上，每項多 `saved_at`，另有 `unavailable`（已取消分享或被隱藏的收藏數；貼文刪除時收藏跟著消失） |
| ★ `GET /api/community/resources/mine` | 自己的資源（草稿、分享中、已取消、被隱藏），最近修改在前；`q`、`limit`、`offset`。→ `{items: [{id, title, body, links, images, name, shared, shared_at, hidden, saves, updated_at}], total, limit, offset}` |
| ★ `POST /api/community/resources` | `{title, body?, links?, name?, shared?}` → 201 `ResourceDetail`。`shared` 預設 false；`shared: true` 需要 `name`（`code`／`anonymous`）而且 `body`、`links` 至少一項（圖片要先有貼文才能上傳，所以帶圖片的貼文先以 `shared: false` 建立再分享）。草稿可以只有標題 |
| ★ `GET /api/community/resources/{id}` | `ResourceDetail`：分享中的（沒被隱藏），或擁有者自己的任何狀態；其他 404。記 `community_resource_view` |
| ★ `PUT /api/community/resources/{id}` | 擁有者：`{title?, body?, links?, name?, shared?, images?}` → `ResourceDetail`。`images` 同上（發佈列出的、刪掉其他的）。分享（或維持分享）時需要 `name` 與內容（文字、連結或已發佈的圖片；400）；`shared: false` 取消分享。被隱藏的貼文編輯、再分享都不會解除隱藏 |
| ★ `DELETE /api/community/resources/{id}` | 擁有者：刪掉貼文、連結、圖片（含儲存的檔案）與收藏 → `{id, deleted: true}` |
| ★ `POST`／`DELETE /api/community/resources/{id}/save` | 收藏／取消收藏 → `{id, saved}`；自己的 400；不在牆上 404（取消收藏不受限） |
| ★ `POST /api/community/resources/{id}/images` | multipart 欄位 `file`，擁有者 → 201 `image`（未發佈；規則同學習單的圖片） |
| ★ `GET /api/community/post-images/{image_id}` | 圖片（JPEG，`Cache-Control: private, no-cache` 加 ETag：每次都重新確認，304 不傳內容）。擁有者隨時可讀（含未發佈的）；其他人只有已發佈、而且貼文在牆上時（學習單貼文還要學習單沒被刪），否則 404。先檢查權限再比對 ETag：讀不到的人帶 `If-None-Match` 也是 404 |
| ★ `DELETE /api/community/post-images/{image_id}` | 擁有者丟掉一張**未發佈**的上傳（視窗裡移除新圖、按取消）→ `{id, deleted: true}`。已發佈的圖 409：要在分享／儲存的 `images` 裡拿掉 |

`ResourceCard` = `{id, title, owner_name, owner_key, shared_at, saves, is_mine, saved, excerpt, links, images, match?}`
（`excerpt` 是內容的前 140 字；`match` 只在搜尋時有，內容命中時 `snippet` 是片段；`shared_at` 在自己的草稿是 `null`）。
`ResourceDetail` = `ResourceCard` + `{body, shared, hidden, name?}`（`name` 只有擁有者看得到）。
任何回應都沒有研究代號或任何人的內部編號。

#### 資源的關聯、搭配學習單（★ 需要兩個開關）

- `POST`／`PUT /api/community/resources` 多 `link`：`{kind: "lesson"|"worksheet", id}` 或 `null`（只有 `PUT`：不帶＝不變，`null`＝取消關聯）。
  只能連自己的、沒刪除的課例或學習單，其他一律 404（「找不到這個課例。」／「找不到這份學習單。」）；未知欄位或 `kind` 被拒絕。
- 擁有者的 `ResourceDetail`、`mine` 的每一項多 `link?: {kind, id, title, unit_title?, shown_to_others}`（`shown_to_others`：其他老師現在看不看得到）。
- `ResourceCard`（所有人都有）多 `related_lesson: {title, unit_title?} | null` 與 `related_worksheet: {id, title} | null`：
  - `related_lesson` 只有名稱字串（課名，加上單元名稱），**沒有課例編號、內容或連結**；匿名資源照樣回課名，不回作者的名字。只在資源在牆上時回。
  - `related_worksheet` 要同時：資源在牆上、那份學習單在牆上且沒被刪、兩者的 `share_name` 相同；否則 `null`。
- `GET /api/community/worksheets/{id}`（預覽）多 `resources: [{id, title, links?}]`：連到這份學習單、在牆上、名稱模式相同的資源（最多 20，新的在前；第二個開關關著時 `[]`）。
- 研究事件 `community_resource_shared` 多 `link`（`none`／`lesson`／`worksheet`）、`linked_lesson_id`、`linked_worksheet_id`。

| 方法／路徑 | 說明 |
|---|---|
| ★ `GET /api/worksheets/{id}/resources` | 這份學習單上掛的資源（教師端參考），先掛的在前。→ `{items: [{post_id, block_id, resource: ResourceCard}], unavailable, original_links?}`。改編版的 `original_links` 為原版分享與其公開關聯資源目前可見的連結，沒有時省略。`block_id` 是 `null`＝整份。已取消分享或被隱藏、且不是自己的資源不回內容，只計入 `unavailable`；自己的資源任何狀態都回。別人的學習單 404 |
| ★ `POST /api/worksheets/{id}/resources` | `{post_id, block_id?}` → 201 `{post_id, block_id, resource}`。資源要是在牆上的資源或自己的，否則 404「找不到這則資源，它可能已經取消分享。」；`block_id` 要在最新版本裡，否則 400；每份最多 10 則，超過 409；已經掛上的再呼叫只改 `block_id` |
| ★ `DELETE /api/worksheets/{id}/resources/{post_id}` | 拿掉 → `{post_id, used: false}`（沒有掛也是 200；資源已下架照樣拿得掉） |

掛上的資源是活的參照：不複製進學習單、版本、學生版、匯出、分享預覽、拿來改或挑大題的結果。研究事件 `community_resource_used`
`{post_id, worksheet_id, own, saved, block, block_kind}`（新掛上或換區塊時才記）與 `community_resource_unused {post_id, worksheet_id}`，沒有任何文字。

### 主持人隱藏貼文（PI；需要主開關）

| 方法／路徑 | 說明 |
|---|---|
| `GET /api/admin/community/posts` | 分享中的貼文（學習單與資源）和已隱藏的貼文，新到舊。`?hidden=true` 只列隱藏的、`?hidden=false` 只列沒隱藏的、不帶＝全部；`limit`、`offset`。→ `{items: [{post_id, kind, worksheet_id, title, research_id, name, shared_at, hidden, hidden_at, reports_open, report_reasons: {broken_link, inappropriate, copyright}, last_reported_at}], total, limit, offset}`（`worksheet_id` 只有學習單貼文有，資源是 null；`reports_open` 等是未處理的回報數；`?reported=true` 只列有未處理回報的、最近回報的在前）（`research_id` 是擁有者的研究代號，匿名貼文也列，兩個分享視窗都告訴老師主持人看得到；學習單貼文的 `title` 是學習單標題；不列圖片）。其他人 403 |
| `PUT /api/admin/community/posts/{post_id}/hidden` | `{hidden: bool}` → `{id, hidden}`。隱藏的貼文對所有人（包括圖片）都下架，擁有者在「我的分享」看到 `hidden: true`，也無法自行再上架；不存在 404；其他人 403。狀態改變時記 `community_post_hidden` |

### 回報（需要主開關；資源另需第二個開關）

| 方法／路徑 | 說明 |
|---|---|
| `POST /api/community/worksheets/{id}/report` | `{reason: "broken_link"｜"inappropriate"｜"copyright", note?: string(≤300 字)}` → `{reported: true, already: bool}`。學習單要在牆上，否則 404；自己的 400；超過 300 字 400；同一人對同一則只存一筆，再回報時 `already: true`（不寫列、不記事件）；每人 24 小時最多 10 筆，超過 409。不會自動下架，作者與其他老師的任何回應都沒有回報資訊。記 `community_report`（只有 `has_note`，不記說明） |
| `POST /api/community/resources/{id}/report` | 同上，對牆上的資源（需要第二個開關，關著 503） |
| `GET /api/admin/community/posts/{post_id}/reports` | （PI）→ `{items: [{id, reason, note, research_id, status, created_at}]}`，未處理的在前，再新到舊；`research_id` 是回報者的；貼文不存在 404；其他人 403 |
| `PUT /api/admin/community/posts/{post_id}/reports` | （PI）`{action: "dismiss"}` → `{id, dismissed: n}`（把未處理的回報結案為 `dismissed`；沒有未處理的是 0，不記事件）。隱藏貼文（`…/hidden`）會在同一交易把未處理的回報標成 `hidden`。有結案時記 `community_report_resolved`（`action`、`reports`） |

### 名片（#313；需要主開關）

一位老師一張名片，名字是她的公開名稱，用隨機的 `key`（32 個十六進位字元）打開，**不是**老師編號或研究代號。
匿名的作品不列在名片上。設計與隱私見 COMMUNITY.md「名片」。

| 方法／路徑 | 說明 |
|---|---|
| `GET /api/community/teachers/{key}` | → `{key, name, avatar, is_mine, profile, worksheets, resources}`。`name` 是她現在的公開名稱；`avatar` 是大頭貼（`{preset}`／`{image}`，主持人隱藏時 `null`）；`profile` 在老師至少公開一項、主持人沒有隱藏時才有：`{intro, stage, subject, years, tags}`（沒公開的項目是 `null`／`[]`；`intro`、`stage`、`subject`、`tags` 在第二個開關關閉時不回；`years` 是年資區間如「4–7 年」，從不回學年度）。`worksheets`／`resources` 是用這個名字在牆上的件數（第二個開關關閉時 `resources` 是 0）。不存在的代碼、擁有者已清掉公開名稱的名片 404「找不到這張名片。」。記 `community_card_view`；選填 `?preview=true` 讀自己的名片時不記（個人設定的頁首每次打開都會讀，不算打開名片；讀別人的名片照記） |
| `GET /api/community/teachers/{key}/avatar` | 她上傳的大頭貼（JPEG，`private, no-cache` 加 ETag）：她有公開名稱、主持人沒有隱藏時；主持人隱藏後只有主持人讀得到；其他情況 404 |
| `GET /api/community/teachers/{key}/worksheets` | 她用公開名稱分享、在牆上的學習單：查詢與回應同 `GET /api/community/worksheets`（`q`、`sort`、`output`、`level`、`since_days`、`limit`、`offset`） |
| ★ `GET /api/community/teachers/{key}/resources` | 她用公開名稱分享、在牆上的資源：查詢與回應同 `GET /api/community/resources` |
| `POST /api/community/teachers/{key}/report` | 回報名片的個人資訊：`{note?: string(≤300 字)}` → `{reported: true, already: bool}`。只有現在看得到個人資訊或上傳的大頭貼的名片能回報（否則 404）；自己的 400；同一人對同一張只存一筆；每人 24 小時最多 10 筆，和貼文的回報合計（超過 409）。記 `community_card_report`（`card_id`、`has_note`） |
| `GET /api/community/my-card` | 我的名片的設定 → `{research_id, public_name, card_key, avatar, intro, show_intro, stage, show_stage, subject, show_subject, show_years, years, tags: [{id, label, on_card}], hidden, text_shown}`。`public_name` 沒有時其他老師看不到名片；`years` 是會顯示的年資區間（沒填開始任教學年度是 `null`）；`hidden`＝主持人隱藏了個人資訊；`text_shown`＝第二個開關（關閉時文字項目不顯示）。第一次讀取時替老師建立名片 |
| `PUT /api/community/my-card` | `{intro, show_intro, stage, show_stage, subject, show_subject, show_years, card_tags: [tag_id…]}`（整份取代，全部必填）→ 同 `GET`。`intro` ≤ 60 字、`stage`／`subject` ≤ 20 字，去頭尾空白，不能換行或含看不見的字元（400）；`card_tags` 要是自己現有的「我的關鍵字」（否則 400）。主持人隱藏的狀態不會因此解除。其他老師看到的內容有變時記 `community_card_settings_changed` |
| `GET /api/admin/community/cards` | （PI）有公開個人資訊、上傳了大頭貼、被隱藏過或有未處理回報的名片：`?hidden=`、`?reported=true`（最近回報的在前）、`limit`、`offset` → `{items: [{key, research_id, name, avatar, intro, stage, subject, years, tags, hidden, hidden_at, reports_open, last_reported_at, reports: [{id, note, research_id, status, created_at}]}], total, limit, offset}`。`research_id` 是名片主人的；`reports[].research_id` 是回報者的。其他人 403 |
| `PUT /api/admin/community/cards/{key}/hidden` | （PI）`{hidden: bool}` → `{key, hidden}`：隱藏或恢復名片的個人資訊與大頭貼（作品照常顯示）。隱藏時同一交易把未處理的回報標成 `hidden`。狀態改變時記 `community_card_hidden` |
| `PUT /api/admin/community/cards/{key}/reports` | （PI）`{action: "dismiss"}` → `{key, dismissed: n}` |

`usage_logs` 新事件：`community_share`（多 `post_id`、`note`、`links`、`images`＝上牆的張數、`process`＝分享幾筆教師歷程）、`community_explanation_opened`、`community_unshare`（多 `post_id`）、
`community_view`、`community_save`、`community_unsave`（兩者多 `post_id`）、`community_remix`、`community_compose`、`community_sticker_given`、`community_sticker_removed`、
`community_resource_shared`、`community_resource_unshared`、`community_resource_deleted`、`community_resource_view`、
`community_resource_save`、`community_resource_unsave`、`community_post_hidden`、
`community_card_view`、`community_card_settings_changed`、`community_card_report`、`community_card_hidden`、`community_card_report_resolved`
（只記編號、布林值、數量與固定標籤，欄位見 COMMUNITY.md）。


## 通知（Migration `0083_notifications.sql`）

右上角鈴鐺和首頁「最近動態」讀的清單。只能讀自己的。`notifications` 資料表沿用 `0001` 的預留表：
新增 `payload`（JSONB）、`read_at`、`dedupe_key`；移除從沒用過的 `state`、`email_on`（沒有寄信，已讀與否只剩 `read_at`）。
`UNIQUE (teacher_id, dedupe_key)` 讓同一件事只寫一次（鍵為空時不受限）。`kind` 限八種：`borrowed`、`sticker`、`reflection_due`、`core_revision_due`、`cards_launched`、`share_names_changed`、`worksheet_ready`（`0110_worksheet_ready.sql`）、`announcement`（`0118_announcements.sql`）。

| 方法／路徑 | 說明 |
|---|---|
| `GET /api/notifications?limit=` | → `{items: [{id, kind, payload, created_at, read_at}], unread}`，新到舊，`limit` 預設 30、上限 100，`unread` 是全部未讀數。讀取時順便補寫到期的提醒（見下） |
| `POST /api/notifications/read` | `{ids?: number[], up_to_id?: number}` → `{marked, unread}`：有 `ids` 標那幾則；否則有 `up_to_id` 標編號 ≤ 它的未讀（鈴鐺打開時看到的那些，之後才到的不會被順手標掉）；兩者都省略＝全部未讀。`unread` 是標完後剩下的未讀數。別人的編號忽略不算，已經不顯示的通知（見下）不會被標記。有標記時記 `notification_read`：`{count, kinds}`（不記內容） |

`payload` 只放畫面需要的編號和標題，**從不含另一位老師的身分**（借用者、送貼紙的人一律匿名）：

| `kind` | 何時寫入 | `payload` |
|---|---|---|
| `borrowed` | 別人「拿來改」你分享的學習單（`POST /api/community/worksheets/{id}/remix` 的交易內；`dedupe_key = borrowed:{副本編號}`）；或別人「挑大題合成」（`POST /api/community/compose` 的交易內，照原樣與配合新課文調整都算；`dedupe_key = borrowed:{新學習單編號}:{來源學習單編號}`，只存在伺服器、不回傳），每份被挑的來源學習單各一則，同一位老師的兩份來源就是兩則；挑自己的學習單不通知（與被改編數同一條規則） | `worksheet_id`、`title` |
| `sticker` | 別人第一次送你這份學習單貼紙（`PUT /api/community/worksheets/{id}/sticker` 的同一交易；`dedupe_key = sticker:{貼文編號}:{送的人}`，只存在伺服器、不回傳）。換一張、收回再送都不再通知，但這一則的 `sticker` 會改成對方現在送的那一張（#346） | `worksheet_id`、`title`、`sticker`（預設代號；#346 之前的通知沒有） |
| `reflection_due` | 讀清單時：課堂已結束 ≥ 1 天（30 天內）且沒有課後補寫，每個 run 一則（`reflection_due:{run_id}`）；`created_at` 是寫入的時間（不往回填，鈴鐺依編號標已讀才不會漏掉）；補寫後就不再列出、不計入未讀 | `run_id`、`unit_id`、`unit_title`、`lesson_title` |
| `cards_launched` | 只有一次：migration `0096` 上線時，替每位有作品用代號或「王老師」在牆上的老師寫一則（`dedupe_key = cards_launched`），告訴她這些作品從此會出現在名片上，可以在「我的分享」改顯示名稱或取消分享（#313 已決定 2）。點了開 `/community?tab=mine` | `{}` |
| `share_names_changed` | 只有一次：migration `0098` 把用代號或姓氏分享的貼文改成公開名稱（她有的話）或匿名時，替每位這樣的老師寫一則（`dedupe_key = share_names_changed`）。點了開 `/community?tab=mine` | `public_name`（她的公開名稱或 `null`） |
| `worksheet_ready` | 整份學習單產生完成（`save_generated`，三種產生路徑都經過；單區重新產生不算），老師有沒有在看都寫（#547、#631）；每次產生一則（`dedupe_key = worksheet_ready:{學習單編號}:{run_no}`），寫入失敗只記 log、不影響產生。打開這份學習單（`GET /api/worksheets/:id`）就標為已讀；學習單刪掉後不列出。點了開這份學習單（`/worksheets/{worksheet_id}`，會開那則備課對話並顯示這一份），沒有學習單編號時開 `/prep/{prep_session_id}` | `worksheet_id`、`title`（沒有標題時是檔名）、`prep_session_id`（或 `null`） |
| `core_revision_due` | 讀清單時：單元的課前 CoRe 已完成、這個單元最近一次上課結束 ≥ 3 天（30 天內），且那次之後沒有完成單元後修訂；每個（單元, 那次上課）一則（`core_revision_due:{unit_id}:{run_id}`），同一單元又教了新的一堂時只顯示最新那則；`created_at` 是寫入的時間；`ended_at` 為 RFC 3339。點了開 `/units/{unit_id}/core?revise=1` | `unit_id`、`unit_title`、`run_id`、`ended_at` |
| `announcement` | 主持人發布更新公告時（同一交易），替當下每個未刪除的帳號各寫一則（`dedupe_key = announcement:{公告編號}`）；之後才建立的帳號沒有，收回後重新發布也不再寫。改標題時這裡的 `title` 跟著改（見下「更新公告」） | `announcement_id`、`title` |

清單、未讀數和標記已讀套用同一組隱藏規則：事情已經做完或東西已經刪掉的通知不列出、不計入未讀、也不會被標記——
已補寫課後（或課、單元已刪）的 `reflection_due`；學習單已刪的 `borrowed`、`sticker`；公告已收回的 `announcement`；單元已刪、在 `ended_at` 之後完成了單元後修訂（略過「這次你多想到了什麼？」也算完成），或同一單元已有較新一則的 `core_revision_due`。

程式在 `api/src/notifications.rs`（`notify(tx, teacher_id, kind, payload, dedupe_key)` 在事件自己的交易內寫入）；
前端 `NotificationBell`（上方工具列）、`useNotifications`（鈴鐺和首頁最近動態共用一份資料）、`useActivityItems`（借用與貼紙，最多 2 則）。
「學習單做好了」另有彈出通知（#631，`WorksheetNotices`、`lib/worksheetNotices.ts`）：清單裡出現比 `manna.noticeSeen`（localStorage，各分頁共用）新的 `worksheet_ready` 就跳出，最多 3 則、看得到時停留 20 秒（打開或按 × 就把那一則標為已讀，自己消失的維持未讀），點了開那份學習單（備課對話頁本來就有它時原地切換）；第一次使用不補跳舊的，剛開頁只跳未讀的，分頁隱藏時等回來再跳，課堂進行頁（`/runs/:id`）不顯示。清單平常每 2 分鐘讀一次，有學習單在產生時每 10 秒（最多 10 分鐘），做完立刻讀一次。

### 更新公告（Migration `0118_announcements.sql`）

主持人在後台管理「公告」分頁（`/admin?tab=announcements`，`AnnouncementsAdmin`）寫標題和內容，不必改程式就能告訴老師新功能或要注意的事。

- `announcements`：`title`（去頭尾空白後 1–60 字，單行）、`body`（1–2000 字，保留換行，`\r\n` 存成 `\n`）、`popup`（`true`＝跳出視窗，`false`＝只放鈴鐺）、`created_by`、`created_at`、`updated_at`、`published_at`（空值＝草稿）、`withdrawn_at`（只有發布過的才能有）。字數按字元算。
- `announcement_views`：`(announcement_id, teacher_id)` 主鍵與 `seen_at`，誰看過哪一則。寄給誰看的是通知那一列，不另外記。

老師（任何已登入帳號，只看得到寄給自己的）：

| 方法／路徑 | 說明 |
|---|---|
| `GET /api/announcements` | → `{items: [{id, title, body, popup, published_at, seen}]}`，新到舊、最多 20 則：已發布、沒收回，而且自己有那一則通知 |
| `POST /api/announcements/seen` | `{ids: number[]}`（1–50 個，不收其他欄位）→ `{ok: true}`：記下看過並把那幾則通知標為已讀；沒寄給自己的編號忽略 |

後台（`Capability::Administer`，其他角色 403）。項目是 `{id, title, body, popup, status: "draft"|"published"|"withdrawn", created_at, updated_at, published_at, recipients, seen}`；`recipients` 是寫了幾則通知，`seen` 是其中幾個帳號看過（草稿都是 0）。

| 方法／路徑 | 說明 |
|---|---|
| `GET /api/admin/announcements` | → `{items}`，新到舊 |
| `POST /api/admin/announcements` | `{title, body, popup, publish}` → 201 項目；`publish: false` 存成草稿 |
| `PATCH /api/admin/announcements/{id}` | `{title?, body?, popup?}` → 項目。已發布的也能改，不會再通知；鈴鐺的標題同一交易跟著改 |
| `POST /api/admin/announcements/{id}/publish` | → 項目。草稿：寫通知給當下所有帳號；已收回：重新顯示，`published_at` 不變、不再寫通知；已經發布 → 409 `這則公告已經發布了。` |
| `POST /api/admin/announcements/{id}/withdraw` | → 項目。老師的清單和鈴鐺都不再顯示、不計入未讀；草稿或已收回 → 409 |
| `DELETE /api/admin/announcements/{id}` | → `{ok: true}`。只能刪草稿，否則 409 `已經發布的公告不能刪除，請改用「收回」。` |

錯誤：400 `請填標題。`、`標題最多 60 個字。`、`請填內容。`、`內容最多 2000 個字。`；404 `找不到這則公告。`。`usage_logs` 記 `announcement_published`（`popup`、`again`、`sent`）、`announcement_updated`、`announcement_withdrawn`、`announcement_deleted`，只記編號、開關和數量。程式在 `api/src/announcements.rs`。

老師看到的（`components/announcements/`）：

- 鈴鐺留一行「更新公告：{title}」，點了開 `/?announcement={announcement_id}`。
- 「跳出視窗」的只在首頁（`/`）跳出：每次進首頁讀一次清單（讀不到就不顯示），把沒看過的全部放在同一個「更新公告」視窗，新的在上面。「關於蔓娜」自己打開時先讓它，關掉之後才輪到公告。
- 帶 `?announcement=` 進首頁時只開那一則（看過沒看過、跳不跳出都開），清單裡沒有（收回了，或比最新 20 則更舊）就寫「找不到這則公告，可能已經收回了。」，關掉後拿掉網址上的參數；這次進首頁不另外自己跳。
- 視窗用任何方式關掉，都把顯示過的編號送到 `seen`，成功後重讀通知。送失敗不提示，下次打開網站再跳；這次不會再開。
- 內容是純文字（保留換行，不解讀 HTML）。首頁最近動態和「學習單做好了」的彈出通知都不含公告。

## 有名字的版本

介面上只有「版本」：工具列的「第 N 版 ▾」選單有「為這一版命名…」與「版本紀錄」（類似 Google 文件的「為目前版本命名」）。資料表、端點與研究事件沿用最早的名稱 snapshot。

`worksheet_snapshots (id, worksheet_id, version_no, name, created_at)`，每個版本最多一個（`UNIQUE (worksheet_id, version_no)`），學習單刪除時一起刪（migration 0058）。名字只是版本上的標記：自動儲存每次都寫一版，老師把「現在這一版」取個名字，之後在版本紀錄找得回來。端點見上方 `…/snapshots`。

- 研究紀錄：`worksheet_snapshot_saved`／`_renamed`／`_removed`，內容只有 `{ worksheet_id, version_no, named: boolean }`（`named`：存的時候老師有自己取名；不記名稱文字）。
- 網頁：版本紀錄的每一版顯示它的名字、可「只看有名字的版本」、可改名或移除名稱；連續、沒有名字的「手動編輯」收合成一組。

## 版本紀錄與還原整份學習單

「修改歷程」是一區一區的；**版本紀錄**是整份學習單：列出每一版、唯讀預覽任何一版、「還原成這一版」。

- 列表用 `GET /api/worksheets/:id/versions`（新到舊；每項 `version_no`、`cause`、`source`、`created_at`）。網頁依 `source.cause`（沒有時用 `cause`）取一句話：`generate` 第一版＝Manna 產生，之後＝整份重新產生；`regenerate`＝重新產生一區；`block_proposal`／`block_proposal_pictures`＝Manna 修改一區；`prep_turn`／`revise`＝對話修改；`edit`＝手動編輯；`undo`＝復原；`vocabulary`＝字詞；`pictures`＝圖片；`restore`＝還原成第 n 版（`source.adopted_kind = "worksheet"`）或採用一區的過往版本。
- 還原**不刪除、不覆寫**任何東西：新的一版內容＝那一版的內容；那一版當時用的圖片重新成為目前的圖（不會重畫，圖片列都還在）。`source` 為 `{ cause: "restore", adopted_kind: "worksheet", adopted_version_no, from_version_no（還原前的最新版）, block_ids（內容改變的區塊） }`；一區的「採用」則是 `adopted_kind = "version" | "proposal"`，兩者分得開。
- 每個內容改變的區塊，都在 `worksheet_block_history` 記一列（還原前的樣子、`after_block`、新版本號），所以那一區的「修改歷程」多一步「還原」、「復原上一版」仍可用。
- 使用紀錄 `worksheet_version_restored`：`{ worksheet_id, from_version_no（還原的那一版）, previous_version_no（被取代的、還原前的最新版）, new_version_no }`（不含內容）。
- 網頁入口：備課頁學習單卡片的「版本紀錄」按鈕、備課對話的學習單工具列的「版本紀錄」；學習單正在產生或備課對話正在跑時按鈕是 `aria-disabled` 並說明原因。編輯器開啟前先存好手上的修改。

---

