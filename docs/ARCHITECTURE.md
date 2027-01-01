# Manna 程式模組與依賴邊界

HTTP 合約見 [API.md](API.md)（章節索引，內文在 `docs/api/`），部署、資料表與研究規格見 [BLUEPRINT.md](BLUEPRINT.md)。

## API 的七個階層

`api/src` 是一個 Rust crate。[架構測試](../api/tests/architecture.rs) 的 `ORDER` 從低到高排列頂層模組。
讀下表時由上往下，同一列由左往右。跨模組的 `crate::x` 只能指向排在來源之前的模組，
同一層也適用。例如 `prep` 可以用 `worksheet`，反向引用就會失敗。六組例外列在下方。

| 階層 | 模組（依序） | 責任 |
|---|---|---|
| 1. 基礎層 | `error`、`text`、`validation`、`teacher_names`、`serde_support`、`syllables`、`db`、`jobs`、`checks`、`lesson_text` | 錯誤、文字、驗證、資料庫連線與通用檢查 |
| 2. 平台層 | `auth`、`submissions`、`identity`、`storage`、`audit`、`settings`、`progress`、`search`、`prompts`、`prompt_registry`、`embedding`、`retrieval`、`google_login`、`ai`、`queue` | 身分、儲存、事件、檢索、模型執行與工作排程 |
| 3. 記憶與生成 | `memory`、`generation` | 挑選教師習慣、檢查及修復生成結果 |
| 4. 領域資料層 | `preferences`、`teaching_context`、`unit_core`、`unit_store`、`lesson_store`、`record`、`class_store`、`accounts`、`curriculum`、`vocabulary`、`kb_import`、`kb_embeddings`、`notifications`、`teacher_tags` | 各領域的資料存取與規則 |
| 5. 功能層 | `materials`、`material_embeddings`、`request_images`、`objectives`、`worksheet`、`sop`、`application`、`avatars`、`community`、`prep`、`home`、`global_search`、`prompt_try`、`setup` | 教師操作、跨文件協調與背景流程 |
| 6. 傳輸層 | `research`、`routes` | HTTP 路由、請求與回應 |
| 7. 組裝點 | `lib.rs`、`main.rs`、`config.rs`、`wiring/` | 接上設定和實作，列在 `EXEMPT`，不受排序限制 |

### 基礎層與平台層

- `text` 負責清理、截取與檢索斷詞，`lesson_text` 負責段落切分、編號、斷行修復及 `IcapLevel` 等課文詞彙。
  `teacher_names` 整理顯示名稱。`serde_support` 區分 PATCH 欄位未送、明確傳入 null 與傳入值。
- `prompts::latest_required` 取有效提示詞。`ai::execution` 執行一次模型呼叫、計時、記錄互動並分類供應商錯誤。
  只有 `ai::decisions` 寫入 `teacher_decisions`，只有 `audit` 寫入 `usage_logs`。
- `jobs::run` 隔離非同步工作，將執行錯誤與 panic 交還呼叫端。`queue` 負責排隊、領取、租約與取消，
  各功能仍管理自己的結果與進度。工作排入時固定模型設定，隔離的 task 沿用該設定，避免切換模型影響進行中的工作。

### 記憶與生成層的教師習慣

| 模組 | 責任 |
|---|---|
| `memory`（`mod.rs`） | 封閉類型與 canonical 句子、`Memory`、帶入習慣的上下文（`habit_context`、`augment`）與研究 snapshot |
| `memory::extraction` | `teacher_memory_extract` 的一次呼叫、紀錄與測試用 fixture |
| `memory::answer` | 這次呼叫的 schema，以及伺服器接受回覆裡的哪些習慣（封閉詞彙、自由句子、scope、取代哪一項） |
| `memory::statement`、`memory::scope` | 自由習慣句子的個資／格式檢查；適用範圍對應到 `HABIT_STEPS` |
| `memory::selection` | 帶入哪些習慣：scope 篩選、embedding 排序（pgvector）、最近確認備援，並產生 `selection` 紀錄 |
| `memory::candidates` | 候選（出處、顯示、確認、不用、修改、過期）與其研究事件；確認的交易（上限、取代、歷程、索引工作） |
| `memory::persistent` | 前置篩選：這段話像不像長期習慣（確定性規則與對照例句） |
| `memory::detect` | 背景偵測；只提議候選，從不儲存習慣 |

`memory::detect` 由備課對話、逐區修改與學習單建立的 route 在請求完成後呼叫；它不引用 `routes`，
與其他背景工作一樣在排入時固定模型（備課對話沿用該輪的 pin）。

#### Graphiti 邊界與可用性

`memory::graph` 是入口，內部分工如下：

| 模組 | 責任 |
|---|---|
| `config` | 驗證 URL、服務 token、代理 URL 的部署接線，不依啟動時文字模型刪掉設定 |
| `client` | sidecar 路徑、驗證、timeout、健康與版本相容檢查；沒有 SQL 或工作發布邏輯 |
| `runtime` | 健康快取、工作模型 pin 及目前 provider 能力判斷 |
| `worker` | 領取 lease；完整重建（正本快照、新 group、條件發布）或增量更新（已發布 group 的 `memory_index_ops`）、重試及垃圾群組回收 |
| `observation` | 查詢已發布索引，與教師有效習慣交集，異常時要求重建 |
| `forwarder` | 私有 HTTP 驗證、欄位白名單、呼叫配額、供應商轉發與研究追蹤 |
| `status` | 一般 Rust 型別的佇列／能力查詢；PI 驗證與 JSON 回應由 `routes::memory` 負責 |

部署接線完整時，內部 listener 與 worker 會啟動，正本修改持續排入 outbox。
每次同步會固定目前模型並重新判斷 provider 能力；沒有可用模型／embedding 時不領取
工作、不增加重試次數，生成回到 Postgres 習慣。切換至可用模型後下一次輪詢自動恢復。
管理頁分別顯示「有接線」、「provider 可用」與「sidecar 相容」，保留實際待同步數；
文字模型套用／恢復成功後，由管理頁通知記憶面板重讀狀態，不需要重新整理整頁。

### 領域資料與功能層的學習單流程

`teaching_context` 查詢教師擁有的單元、課例與可見班級特性。`unit_core::rules` 管理 CoRe 格子規則，
`record::runs` 管理自動下課。功能層的 `prep::kind::TurnKind` 表達備課輪次，`prep::draft_review`
將初稿檢核的操作放在 `service`、查詢放在 `store`。

HTTP 與備課流程共用 `application/worksheets.rs` 的 `WorksheetService`。
`create` 驗證權限、選取教材與版型、帶入 SOP，寫入第一版及研究事件。
`CreateWorksheet` 與 `CreateOverrides` 使用一般 Rust 型別，貼上的教材由 `materials::PastedMaterial` 表達。
兩個入口的 `paragraph_ids` 都交給 `chosen_material`，共用選段規則。

`prepare_generation` 委派給 `worksheet::ai::RunInput::load`，核對所有權並載入最新內容、課例與班級情境。
學習單背景工作直接呼叫 `RunInput::load`，因此無須向上引用 `application`。
`application/worksheets/` 下的 `editing` 管理儲存、換教材、選段、復原與刪除，
`synchronization` 管理同步預覽與確認、連結課例與另存新課例。

同步、連結與另存課例各由應用操作持有一筆 transaction。跨文件寫入以 worksheet → lesson
順序鎖定，於鎖內重讀所有權及預覽版本；課例、學習單、教材連結與研究事件一起提交。
預覽使用唯讀 repeatable-read 快照，新版確認同時帶入 worksheet 版本、更新時間與 lesson id，避免確認
期間課例連結變動。store 保留原本獨立操作，並提供 `*_in_tx` 讓應用操作共用同一連線；
課綱查詢也使用該連線，不在持有鎖時另外向 pool 要連線。

`worksheet::revise::rules` 管理 schema 與純合併，`persistence` 管理提案、採用、放棄與歷程。
`worksheet/model/`、`worksheet/words.rs` 與修改規則都要保持純粹，不讀資料庫或呼叫網路服務。

### 傳輸層與對外介面

`routes/` 處理身分、請求解析、上傳、串流與回應。路由之間只共用 `http`、`upload` 與 `worksheet_state`。
`WorksheetState` 是 HTTP 查詢視圖。應用服務和領域規則不引用 `crate::routes`。

`axum::` 限於 `routes/`、`research/` 以及 `AXUM_ALLOWED` 列出的 `error.rs`、`auth.rs`、
`lib.rs`、`main.rs`、`memory/graph/client.rs`、`memory/graph/forwarder.rs`、`submissions.rs`。
`lib.rs` 對外公開的頂層模組須與 `PUB_MODULES` 完全一致。只供 crate 內部使用的模組維持內部可見。

## 如何選擇 AI 呼叫策略

先判斷檢查未全數通過時，教師能否使用部分成果。兩種策略各有適用情境，保留各自的採用規則。

| 入口 | 適用情境 | 第一次檢查失敗後 |
|---|---|---|
| `generation::call_in` | 部分結果仍可用，例如備課初稿檢核、逐步設計的活動 | 帶入問題修復一次。優先採用修復後的可用結果，否則保留第一次可用的輸出。兩次都不可用才回報失敗。 |
| `ai::pipeline::run` | 所有檢查都必須通過，例如 CoRe 協助、舊版教材焦點 | 重新產生一次。第二次互動用 `retry_of` 連回第一次，只有通過檢查才顯示，仍未通過則標為 `blocked`。 |

`generation::attempt` 依功能與研究開關帶入已確認習慣，再交由 `ai::execution` 執行。
`generation::call_in` 在首次呼叫及修復期間固定同一模型，已有背景工作設定時沿用外層設定。
功能提供內容檢查與必填上下文，共用流程負責提示詞組裝、遮罩、進度及互動紀錄。

`sop::stages` 的英文修改及第 4–7 步使用共用生成流程，第 5–7 步沿用學習單的檢查與 schema。
`sop::ai` 的課文分析與目標草擬，以及一般學習單生成，各自保留合併與修復政策。
例如課文分析可只修缺漏的段落，修復失敗仍可顯示第一輪正確的部分。

## 組裝點如何交付功能函式

只有組裝點把功能函式交給較低階層，只有 `lib.rs` 與 `main.rs` 可以引用 `crate::wiring`。
這讓 `queue` 和 `ai` 能執行功能程式，又不必匯入功能模組。

- `wiring/job_handlers.rs` 的 `HANDLERS` 按工作種類登記執行、失敗與取消處理，並指定能否重播。
- `wiring/fakes.rs` 的 `SCRIPT` 將 fake provider 的任務與對話分派給各功能的測試回覆。AI 測試使用 fake provider。

## 允許的向上依賴

下表沿用 `BASELINE` 的理由。檔案相對於 `api/src/`，有指定檔案的例外只在該檔案有效。
`modules_follow_the_layer_order` 會拒絕新的向上引用，也會指出已經用不到的例外。

| 來源 | 目標 | 限定檔案 | 原因 |
|---|---|---|---|
| `kb_embeddings` | `material_embeddings` | — | Shares the vector index with teacher materials |
| `materials` | `material_embeddings` | — | Similar-material search |
| `materials` | `worksheet` | `materials/browse.rs` | 教材庫的版型卡片 |
| `materials` | `sop` | `materials/store/delete.rs` | 刪除教材時清掉 SOP 版本中的證據 |
| `objectives` | `worksheet` | — | Uses worksheet Objective, Origin, Settings, and Material types |
| `avatars` | `community` | — | Shares attachment upload checks, object cleanup, and teacher-card creation |

## 逐檔降低的額度

- [API 架構測試](../api/tests/architecture.rs) 的 `ROUTE_SQL` 記錄 `routes/` 各檔的 `sqlx::query` 呼叫上限。
  `route_sql_budget` 會指出超額、額度過高或應移除的項目。
- [前端架構測試](../web/src/__tests__/architecture.test.ts) 的 `LOADER_BASELINE` 記錄每檔手寫
  `let alive` 或 `let cancelled` 的數量。簡單載入改用 `useLoad`，單一動作可用 `useAction`。

兩份清單都以測試內的數字為準。未列出的檔案額度為零，減少時同步下調，歸零或移除檔案時刪除該列。

## 修改程式碼時的四條 PR 規則

1. 新增或改名頂層模組時，在同一個 PR 更新 `ORDER`。
2. 消除一組向上依賴時，在同一個 PR 刪除 `BASELINE` 對應的那一列。
3. 把 SQL 搬進或搬出路由時，在同一個 PR 更新該檔的 `ROUTE_SQL` 額度。
4. 搬移程式碼用腳本或編輯器依行號剪貼，在 PR 說明附上 [scripts/move-check.sh](../scripts/move-check.sh) 的輸出。若有差異，逐行說明。

## 新程式碼放哪裡

| 需求 | 放置位置 |
|---|---|
| 新 HTTP 入口 | 在 `routes/` 寫 handler，將資料查詢放在對應領域的 store。 |
| 新 AI 呼叫 | 可保留部分成果選 `generation::call_in`，必須全數通過選 `ai::pipeline::run`。 |
| 新佇列工作 | 在 `queue/handlers.rs` 定義種類，實作放在功能模組，到 `wiring/job_handlers.rs` 登記。 |
| 新作答方式 | 在 `worksheet/model/` 維護型別與規則。前後端共用標籤時一併檢查 `api/tests/fixtures/worksheet_rules.json`。 |
| 新 API client 方法 | 放入 `web/src/api/` 對應領域檔，經 `client.ts` 組合。`apiAreas.test.ts` 會檢查重複鍵。 |

## 前端的匯入方向

從使用者介面往下讀，`App.tsx` → `pages/` → `components/` → `context/` → `lib/` → `api/`。
可略過中間層直接引用更低層。架構測試的 `layers` 檢查這五個目錄，`App.tsx` 是組裝入口。
`BASELINE` 為空。`ALLOWED` 唯一例外是 `api/http.ts` 讀取 `lib/storage.ts` 的登入狀態，
而 `lib/storage.ts` 只匯入型別。

`research/` 是獨立 bundle，主程式不可匯入它。研究端 `research/client.ts` 也使用共用的 `send`，
整個 `web/src` 只有 `api/http.ts` 可以呼叫 `fetch`。

### SOP 工作輪詢

`components/sop/useSop.ts` 以 job id 限制同時一筆輪詢請求；回應必須仍對應目前的 running 工作才可更新。
研究 show 事件只在有效 running → done/shown 轉換後送出，與 React state updater 的執行次數
無關。新增工作導致 effect 重建時，既有進行中的請求仍受相同限制。

## 驗證

### 架構測試檢查什麼

[API 架構測試](../api/tests/architecture.rs) 讀取 `api/src` 的原始碼文字，略過 `//` 註解與 `#[cfg(test)]` 測試模組。
這是輕量的依賴檢查，不取代 Rust 的型別檢查與功能整合測試。

| 測試 | 檢查內容 |
|---|---|
| `modules_follow_the_layer_order` | `lib.rs` 宣告的模組都在 `ORDER`；`crate::x` 不指向排在後面的模組，`BASELINE` 的例外除外，已用不到的例外也會報錯 |
| `application_and_domain_code_do_not_import_http_routes` | `routes/`、`lib.rs`、`main.rs` 以外的檔案不引用 `crate::routes` |
| `route_modules_do_not_import_other_route_modules` | 路由檔只引用自己，以及 `http`、`upload`、`worksheet_state` |
| `axum_stays_in_the_transport_layer` | `axum::` 只出現在 `routes/`、`research/` 與 `AXUM_ALLOWED` |
| `only_listed_modules_are_pub` | `lib.rs` 的 `pub mod` 與 `PUB_MODULES` 完全相同 |
| `only_application_entry_points_reference_wiring` | 只有 `lib.rs`、`main.rs` 引用 `crate::wiring` |
| `provider_execution_has_no_application_or_feature_dependencies` | `ai/execution.rs` 不引用 `application`、`memory`、`prep`、`sop`、`worksheet`、`objectives` |
| `worksheet_revision_rules_do_not_depend_on_io_or_persistence` | `worksheet/revise/rules/` 不引用 `persistence` 與 store；`worksheet/model/`、`worksheet/words.rs` 不引用 `ai`、`generation` 與 `AppState`；三者都不用 `sqlx`、`reqwest`、`axum`，也不引用 `prep`、`routes` |
| `route_sql_budget` | `routes/` 各檔的 `sqlx::query` 數等於 `ROUTE_SQL` 的額度，未列出的檔案為零 |
| `run_auto_end_rule_lives_in_record_runs` | 自動下課的時間條件只寫在 `record/runs.rs` |
| `teacher_decisions_are_written_only_by_decisions`、`usage_logs_are_written_only_by_audit` | `teacher_decisions` 只由 `ai/decisions.rs`、`usage_logs` 只由 `audit.rs` 寫入 |

[前端架構測試](../web/src/__tests__/architecture.test.ts) 檢查四件事：匯入方向只有 `ALLOWED` 與 `BASELINE` 列出的例外、
主程式不匯入 `research/`、只有 `api/http.ts` 呼叫 `fetch`，以及 `LOADER_BASELINE` 只減不增。

### 行為測試

`api/tests/worksheet/worksheet_application.rs` 比較直接服務與 HTTP 建立及產生情境，並直接驗證編輯、清除
request、連結與另存課例的所有權；既有 API 測試保護輸入輸出、版本衝突、SOP 同步與復原。
`api/tests/admin_ai/teacher_memory.rs` 驗證環境預設關閉時載入管理員覆蓋、工作中途切換模型、停用時保留
待同步工作，以及重新啟用後發布／搜尋的完整路徑。`api/src/jobs.rs` 的單元測試確保錯誤／panic 回到呼叫端，
並驗證隔離 task 內的模型啟用判斷遵守 pin。

跨文件儲存的回滾與並行版本檢查由 `api/tests/worksheet/worksheet_transactions.rs` 驗證，包括注入學習單寫入／
研究事件失敗、相同預覽同時確認、鎖等待期間的 SOP 修改，以及只有一條 pool 連線的成功路徑。
`api/tests/admin_ai/generation_model_pin.rs` 使用本機供應商 fixture，驗證修復重試期間切換模型仍沿用原模型，
下一次請求才使用新設定。前端 `web/src/__tests__/sopPolling.test.tsx` 驗證慢回應與 effect 重建的請求／事件去重。
