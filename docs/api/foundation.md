# Manna DLS API 合約（Phase 1）

前後端都以這份為準。所有路徑前綴 `/api`，JSON UTF-8。時間為 RFC 3339 字串。

## 共通

- 驗證：`Authorization: Bearer <token>`（登入取得）。未帶或失效 → `401`。登入權杖 30 天有效，使用中會自動往後延，最長到登入後 180 天（見「安裝成 app 與離線」的「保持登入」）。
- 錯誤格式：`{ "error": { "code": "not_found", "message": "給人看的中文訊息" } }`
  - code 取值：`bad_request`、`unauthorized`、`forbidden`、`not_found`、`conflict`、`internal`
- 權限：教師只能存取自己的單元／課例；`/api/admin/*` 只限 `role = "pi"`（Phase 2.0 起，知識庫管理的端點也開放給 `kb_manager`，見「Phase 2.0：知識庫與詞彙」的「角色與權限」）。
- 送出編號：網頁每次 `POST` 都帶 `Idempotency-Key: <隨機編號>`（1–100 個可見 ASCII 字元，否則 `400`）。沒收到回應時，同樣的內容再送一次會沿用同一個編號；伺服器對「會新增東西」的端點（清單在 `api/src/submissions.rs` 的 `ONCE`）記住第一次成功的回應一天，同一位老師、同一個路徑、同一個編號再來就直接回那一份，不會多出第二份。
  - 第一次還沒做完：等它做完再回；等超過 20 秒回 `503`，稍後可用同一個編號再試。連線中斷不會讓做到一半的工作停下來。
  - 第一次被拒絕或失敗：不記住，改好再送照常處理。
  - 沒帶編號、或不在清單裡的端點：和以前一樣，每次都處理。
- 角色：用 Google 註冊的新帳號一律是 `teacher`（見「Google 登入」）；`PI-001` 由 `ADMIN_BOOTSTRAP_EMAIL` 建立，是 `pi`。之後主持人可以在後台變更（見文末「帳號與角色」）。每個請求都重新讀取角色，變更後不必重新登入。

### 型別

```ts
type SchoolTrack = "general" | "vocational";        // 普高 | 技高
type Role = "teacher" | "pi" | "ra" | "rater" | "engineer";
type QuestionId = "Q1" | "Q2" | "Q3" | "Q4" | "Q5" | "Q6" | "Q7" | "Q8";
type ResponseStatus = "filled" | "blank" | "no_idea";  // no_idea = 目前沒有想法
type ContentSource = "self" | "self_after_ai" | "modified_ai_example" | "adopted_ai_example";
type IcapLevel = "passive" | "active" | "constructive" | "interactive";

interface Teacher { id: number; research_id: string; school_track: SchoolTrack; role: Role; }

interface Unit {
  id: number; title: string; created_at: string;
  core_status: "none" | "draft" | "completed";
  lesson_count: number;
}

interface CoreResponse { answer: string; status: ResponseStatus; content_source: ContentSource; updated_at: string | null; }
interface CoreFocus { id: number; position: number; big_idea: string; responses: Record<QuestionId, CoreResponse>; }
interface CoreVersion {
  id: number; unit_id: number; phase: "pre" | "post"; version_no: number;
  completed_at: string | null; saw_ai_assist: boolean;
  focuses: CoreFocus[];            // 0–3 個，依 position 排序
}

interface CoreQuestion { id: QuestionId; prompt: string; help: string; }

interface LessonStep { position: number; activity_type: string; icap_level: IcapLevel | null; content: string; }
interface LessonVersion { id: number; version_no: number; objective: string; steps: LessonStep[]; created_at: string; }
interface Lesson { id: number; unit_id: number; title: string; lesson_date: string | null; class_description: string; created_at: string; }
interface LessonDetail extends Lesson {
  latest_version: LessonVersion | null;
  versions_count: number;
  core_focus_ids: number[];        // 本課連結的 CoRe 重點（0–3）
  siop_feature_ids: number[];
  previous_next_change: string | null;   // 前一課的「下次要改」（Phase 2 才有值，先回 null）
}

interface Source { item_code: string; title: string; category: string; source_doc: string; source_page: string; }

// AI 呼叫的共同回傳
interface AiResult<T> {
  interaction_id: number | null;   // AI 停用時為 null
  status: "shown" | "blocked" | "timeout" | "error" | "disabled";
  message: string | null;          // status 不是 shown 時給教師看的中文說明，例如「目前暫無建議，你可以繼續手動完成。」
  output: T | null;                // 只有 shown 時有值
  sources: Source[];               // 本次引用到的知識庫條目（shown 時）
}

interface CoreAssistOutput { level: 1 | 2 | 3; text: string; }
```

`/api/core/assist` 每次請求最多呼叫模型兩次：輸出沒通過檢查、模型拒答、輸出讀不懂，或寫到 `max_tokens`（記成 `blocked`，`output` 留下失控的摘錄，見「輸出失控」）時重新產生一次；第 2 次是另一筆 `ai_interactions`（`attempt = 2`，`retry_of` 指向第 1 筆）。逾時與供應商錯誤不重試。每一筆都記 token 用量與自動重試的次數（`usage.transport_retries`，成功與失敗的呼叫都記）。

## 端點

### 公開
| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/health` | – | `{ ok: boolean, db: boolean, commit: string }`（`commit`：映像建置時的 commit，沒有時為 `"unknown"`；見 README「`/api/health` 的 commit」） |
| GET | `/api/config` | – | `{ demo_mode: boolean, ai_enabled: boolean }`（模型名稱只在後台（`/api/admin/ai-model`）給 PI 看，不給老師（盲測，#612）） |
| POST | `/api/auth/logout` | – | `{ ok: true }` |
| GET | `/api/auth/config` | – | `{ google: boolean, registration_open: boolean }`（見「Google 登入」） |
| GET | `/api/auth/google/start`、`/api/auth/google/callback` | – | 整頁導向（見「Google 登入」） |
| POST | `/api/auth/google/finish`、`/api/auth/google/register` | 見「Google 登入」 | `{ token, teacher }` 或 `{ needs_registration: true }` |
| GET | `/api/research-statement` | – | `{ statement: ResearchStatement \| null }`（見「研究說明與研究同意」） |

### 教師
| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/me` | – | `Teacher`（含 `display_name`，見「首頁」） |
| GET | `/api/units` | – | `Unit[]` |
| POST | `/api/units` | `{ title: string }` | `Unit` |
| GET | `/api/units/:id` | – | `Unit` |
| GET | `/api/core/questions` | – | `CoreQuestion[]`（Q1–Q8 畫面短題目與第一層題意說明） |
| GET | `/api/units/:id/core` | – | `CoreVersion`（第一次呼叫自動建立空白的單元前版本） |
| PUT | `/api/units/:id/core/draft` | `{ focuses: Array<{ id?: number; position: number; big_idea: string; responses: Partial<Record<QuestionId, { answer: string; status: ResponseStatus; content_source: ContentSource }>> }> }` | `CoreVersion`。最多 3 個重點；沒帶 id 的是新增；請求中沒有的既有重點視為移除（軟刪除）。每格變更寫入修訂紀錄。已完成的版本仍可存草稿（教師可回頭修改），不阻擋。`content_source` 前台不再讓老師選（#286）：單元想法頁原樣送回讀到的值，只有修訂頁採用或修改 AI 範例時會改。 |
| POST | `/api/units/:id/core/complete` | – | `CoreVersion`（允許留白） |
| GET | `/api/units/:id/core/revision` | – | `CoreRevision`：`{ status: "none" \| "draft" \| "completed", version: (CoreVersion ＋ headline、headline_skipped) \| null, before: { [focus_id]: { Qn: string } }, bookmarks: Array<{ event_id, run_id, run_date, lesson_title, note }>, links: Array<{ focus_id, question_id, record_event_id }> }`。`version` 是最新的 `phase = 'post'` 版本；`before` 是每格教之前的答案；`bookmarks` 是這個單元課堂紀錄裡 ⚠️（卡住）的書籤；`links` 是老師目前勾選、而且書籤仍有效的（書籤被刪、改成順利或課例／單元被刪的勾選不列出）。完成的修訂讀完成時存下的前後文字（見下）。只限自己、未刪除的單元，否則 404。 |
| POST | `/api/units/:id/core/revision` | – | `CoreRevision`。開始教完後的修訂：複製最新的單元前版本（已有完成的修訂則複製它，讓第二輪接著改），各重點記下對應的教學前重點（`core_focuses.copied_from_id`）；已有未完成的修訂就直接回傳它（重複按不會多建）。單元前版本尚未完成 → 409。教學前版本與 `unit_core` 讀的資料完全不動。 |
| PUT | `/api/units/:id/core/revision/draft` | 同 `core/draft`，加 `links: Array<{ focus_id, question_id, record_event_id }>` | `CoreRevision`。`links` 是完整的勾選集合：新的寫入、沒帶的視為取消勾選（只寫 `removed_at`，勾選與取消兩個動作都留作研究資料）。只有這個單元自己、仍有效的 ⚠️ 書籤會被存下；別人的、別的單元的、順利（good）的或已刪除的書籤**直接略過**（不存、不報錯），原本勾著的就視為取消勾選——書籤在勾選後被刪，老師仍能存檔與完成。`focus_id` 不屬於這次修訂 → 400。沒有進行中的修訂 → 409。存草稿與完成都先鎖住單元，兩個分頁同時存與完成不會交錯。 |
| POST | `/api/units/:id/core/revision/complete` | `{ headline?: string; skipped?: boolean }` | `CoreRevision`。完成修訂並問「這次你多想到了什麼？」：`headline` 去頭尾空白後最多 80 字（超過 400）；空白或 `skipped: true` 記為略過（`headline_skipped = true`）。同時存下每格新增／刪除字數與**當時的前後文字**（`core_revision_cells.before_text`／`after_text`；教學前版本之後仍可修改，比對不會跟著變）。已完成的再呼叫一次不改任何東西，也不檢查 `headline`（超過 80 字也回 200）。還沒開始修訂 → 409。 |
| GET | `/api/units/:id/core/changes` | – | `{ version_id, completed_at, headline, cells: ChangedCell[] }`：最新一次**完成的**修訂中有改動的每一格（進行中的第二輪不算）（`question_id`、`prompt`、`before`、`after`、`added_chars`、`removed_chars`、`before_segments`、`after_segments`：`[{ text, kind: "same" \| "added" \| "removed" }]`、`link`：老師勾選的書籤 `{ run_id, event_id, run_date }` 或 null）。供「看其他改動」。沒有完成的修訂 → 404。 |
| POST | `/api/core/assist` | `{ unit_id: number; focus_id: number; question_id: QuestionId; level: 1 \| 2 \| 3 }` | `AiResult<CoreAssistOutput>`。「需要協助」只有第 1 層（重新說明題意）和第 2 層（提供思考面向）：這兩層只帶題目、學校類型、班級特性和偏好，**不帶**單元名稱、重要概念或老師寫的答案，`context` 也只列班級特性和偏好（#286，提示詞 `0092_core_help_two_layers.sql`）。第 3 層（根據老師的內容提出一個問題）不在「需要協助」裡：老師寫完一格、離開後點「Manna 有個問題想問你」才叫用，帶入重要概念和答案（見「Manna 有個問題想問你」）。只有第 2 層會把同一格最近一筆第 1 層標成 `continued`；第 3 層不算第 2 層的「繼續」。 |
| GET | `/api/units/:id/lessons` | – | `UnitLesson[]`：`Lesson` 加上 `worksheets`（連結到這節課例、還在的自己的學習單 `{ id, title }[]`）與 `planned`（在逐步設計裡：`lessons.stepwise` 或已有 SOP 版本） |
| POST | `/api/units/:id/lessons` | `{ title: string; lesson_date?: string; class_description?: string }` | `Lesson` |
| POST | `/api/units/:id/worksheets` | `{ worksheet_id: number }` | `201 UnitLesson`。「加入已做好的學習單」：在這個單元建立以學習單命名的新課例並連結，不寫逐步設計的內容。學習單還沒做好，或已經在還存在的課例裡 → 409；不是自己的學習單或單元 → 404 |
| GET | `/api/lessons/:id` | – | `LessonDetail` |
| POST | `/api/lessons/:id/versions` | `{ objective: string; steps: LessonStep[] }` | `LessonVersion`（每次存檔產生新版本） |
| PUT | `/api/lessons/:id/core-links` | `{ focus_ids: number[] }`（0–3 個，必須屬於同單元） | `{ focus_ids: number[] }` |
| GET | `/api/siop` | – | `Array<{ id: number; internal_id: string; component: string; summary: string }>`（只回已核准） |
| PUT | `/api/lessons/:id/siop` | `{ siop_feature_ids: number[] }` | `{ siop_feature_ids: number[] }` |
| POST | `/api/ai/:interaction_id/decision` | `{ item_index?: number; decision: "adopt" \| "revise" \| "reject" \| "answer" \| "skip"; revised_content?: string; reason?: "source_problem" \| "curriculum_mismatch" \| "not_feasible" \| "unclear" \| "better_idea" \| "other"; reason_note?: string; thumbs?: "up" \| "down" }` | `{ ok: true }` |
| POST | `/api/scaffold-events` | `{ scaffold_code: string; action: "show" \| "expand" \| "use" \| "skip"; trigger?: string; dwell_ms?: number }` | `{ ok: true }` |
| GET | `/api/teacher-cases` | query：`q?`（搜尋字，規則見 `docs/SEARCH.md`：以空白或 `、，,；;。` 分詞，每個詞都要出現在某個欄位；英文單字要完整、其餘照片段比對） | `Array<{ case_code: string; school_track: "general" \| "vocational" \| "both"; grade: string; topic: string; summary: string; details: string; match?: { fields: string[]; snippet: string \| null } }>`（只回已核准；依教師學校類型過濾，含 both）。搜尋欄位與權重：`code`＝case_code 8、`topic` 5、`grade` 3、`summary` 2、`details` 1。有搜尋字時依相關程度（高到低）再依 `case_code` 排；沒有時依 `case_code`。`match` 只在有搜尋字時出現：`{ fields: string[]; snippet: string \| null }`，`fields` 是有詞出現的欄位名，`snippet` 是 `details` 第一個命中處前後約 110 字（沒有命中為 null） |

### 主持人（role = pi）
| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/admin/prompts` | – | `{ prompts: PromptRow[]; groups: string[]; registry: PromptInfo[] }`：每個 key 的最新版（含還沒登記的 key）；`registry`（`api/src/prompt_registry.rs`）是每個 key 的中文名稱、分組、說明、`uses_user_template` 與變數（`required` 必要、`auto` 缺少時程式自動補在訊息最後） |
| GET | `/api/admin/prompts/{key}/versions` | – | `PromptRow[]`：這個 key 的所有版本，新的在前；沒有這個 key → 404 |
| POST | `/api/admin/prompts` | `{ prompt_key; system_text; user_template; note?: string（≤200 字，這次改了什麼）; restored_from?: number（還原自哪一版）}` | 新版本（version_no + 1；從不修改或刪除舊版）＋ `unknown_variables: string[]`（程式不會填的 `{{名稱}}`，只警告、照樣儲存）。系統提示詞空白、使用者範本空白（`uses_user_template = false` 的 key 除外）、note 太長、`restored_from` 不存在 → 400；少了 registry 標為 `required` 的變數 → 400（訊息列出變數）。寫入 `usage_logs` 事件 `prompt_version_created`（`prompt_key`、`version_no`、`restored_from`） |

| POST | `/api/admin/prompts/{key}/try` | `{ system_text; user_template; sample: { passage; question?; class_profile?; unit_core? } }` | **試產生**（預覽）：用還沒儲存的草稿對貼上的短文跑一次真的模型呼叫，回 `{ run_id; preview: true; status: ok｜disabled｜timeout｜refused｜error; message; system; user（實際送出的訊息）; output（模型原始 JSON，未經修補）; checks: [{ name; passed; detail? }]; notes; unknown_variables }`。只支援 `try_keys`（`GET /api/admin/prompts` 回傳）：`prep_ask`、`objective_draft`、`worksheet_warmup`，其他 key → 400；`unit_core`（只有 `worksheet_warmup` 用，最多 3600 字）代替單元的單元想法（CoRe），照正式產生的方式附在訊息裡；草稿少了必要變數、空白、教材空白 → 400；每位主持人每小時最多 30 次 → 409。**不寫 `ai_interactions`、學習單、`prompt_versions`**，只在 `prompt_try_runs`（`preview` 恆為 true；範例教材只存字數與雜湊） |
`PromptRow` = `{ id; prompt_key; version_no; system_text; user_template; created_at; note; restored_from; created_by_research_id（只給研究編號，不給姓名）; by_me }`。
| POST | `/api/admin/knowledge/import` | `Content-Type: text/csv`，欄位：`item_code,category,school_track,title,content,source_doc,source_version,source_page` | `{ imported: number; sha256: string }`（Phase 2.0 起多了選填欄位、`dry_run` 與更多回應欄位，並開放給 `kb_manager`） |
| POST | `/api/admin/teacher-cases/import` | `Content-Type: text/csv`，欄位：`case_code,school_track,grade,topic,summary,details,approved` | `{ imported: number; sha256: string }` |

## 鷹架編號（scaffold_code）

| code | 名稱 | 類別 |
|---|---|---|
| `SC-CORE-HELP` | CoRe 需要協助（三層） | teacher_control_fading |
| `SC-CORE` | CoRe 八題 | pck_externalisation |
| `SC-CORE-REVISE` | 教完後修訂單元想法 | evidence_based_reflection |
| `SC-RAG` | 備課 RAG 建議 | content_design_support |
| `SC-SIOP` | SIOP 提示 | content_design_support |
| `SC-CASES` | 其他老師怎麼教 | content_design_support |

---

# Phase 1.1：初次使用設定與備課菜單（設計見 [ONBOARDING.md](../ONBOARDING.md)）

以下為**新增或變更**；未提到的端點維持原樣。所有新欄位都可空，舊資料不需搬遷。

## 型別變更

```ts
type PrepRoute = "goal" | "material" | "student" | "activity";   // 目標／教材／學生／活動優先
// 題組第 2 版（#282）多了 timing、assessment、other
type Hardest = "goal" | "material" | "activity" | "differentiation" | "timing" | "worksheet" | "assessment" | "ai_communication" | "other";

interface PreferenceAnswers {
  experience: "0-2" | "3-9" | "10+" | null;          // 舊版 P1（題組第 1 版的分級）；有 teaching_start_year 時伺服器存成 null
  teaching_start_year: number | null;                 // P1：開始任教的民國學年度（#287）
  teaching_break_years: number;                       // P1：中間離開教職的年數，預設 0；沒有起始學年度時存成 0
  start_from: PrepRoute | null;                       // P2
  hardest: Hardest[];                                 // P3（可空陣列）
  hardest_other: string;                              // P3「其它」的文字，最多 100 字；hardest 沒有 other 時存成空字串
  ai_experience: "none" | "sometimes" | "often" | null; // P4
  detail: "concise" | "medium" | "detailed" | null;   // P5
  class_profile: string;                              // P6（可空字串，不含學生個資）
}
interface Preferences {
  version_no: number; question_set_version: number;
  answers: PreferenceAnswers;
  skipped: boolean;                                   // 初次設定按「略過」
  source: "onboarding" | "settings";
  created_at: string;
}
interface PreferenceQuestion { id: "P1"|"P2"|"P3"|"P4"|"P5"|"P6"; prompt: string; hint: string; options: Array<{ value: string; label: string }>; multi: boolean; }  // hint：題目下的說明（沒有時為空字串）；P1、P6 沒有 options

// Unit 新增
interface Unit { /* 原欄位… */ prep_route: PrepRoute; class_profile: string; }

// Lesson / LessonDetail 新增
interface Lesson { /* 原欄位… */ my_example: string; }        // 我的範例（自己的舊教案或學習單文字）
interface LessonDetail { /* 原欄位… */ effective_class_profile: string; }  // 課例 class_description 非空時用它，否則用單元 class_profile

// LessonStep 新增（皆可空）
interface LessonStep { /* 原欄位… */ duration_min: number | null; support_note: string; extension_note: string; }

// AiContext：每次 AI 回應附上「Manna 已帶入的資訊」，給 P3 選了 ai_communication 的教師看
interface AiContextItem { label: string; preview: string; }   // 例：{label:"班級特性", preview:"高一普通班，…"}
// AiResult<T> 新增欄位：context: AiContextItem[]
```

## 端點

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/config` | – | 原欄位＋`route_choice_enabled: boolean` |
| GET | `/api/preferences/questions` | – | `{ question_set_version: number; questions: PreferenceQuestion[]; current_academic_year: number }`（目前的民國學年度，8/1 換年，台北時間） |
| GET | `/api/me/preferences` | – | `Preferences \| null`（null＝尚未做初次設定 → 前端顯示設定精靈） |
| PUT | `/api/me/preferences` | `{ answers: PreferenceAnswers; skipped: boolean; source: "onboarding" \| "settings" }` | `Preferences`（新版本，version_no + 1；不覆蓋舊版）。400：`teaching_start_year` 不在 60 到目前學年度之間、`teaching_break_years` 小於 0 或大於（目前學年度 − 起始學年度）、`hardest_other` 超過 100 字 |
| POST | `/api/units` | `{ title; prep_route?; class_profile? }` | `Unit`。未帶時：prep_route 取偏好 start_from（無則 `goal`），class_profile 依文末「班級特性沿用（R3）」（上一個單元，第一個單元才取偏好 class_profile）。`route_choice_enabled=false` 時一律 `goal` |
| PUT | `/api/units/:id` | `{ title?; prep_route?; class_profile? }` | `Unit`。prep_route 變更寫入 usage_logs（event=`prep_route_changed`）；`route_choice_enabled=false` 時改 prep_route 回 409 |
| PUT | `/api/lessons/:id` | `{ title?; lesson_date?; class_description?; my_example? }` | `LessonDetail` |
| POST | `/api/lessons/:id/versions` | steps 帶新欄位 | 同原本 |
| POST | `/api/scaffold-events` | 原欄位；`trigger` 可帶 `preference:hardest=differentiation` 這類值 | 同原本 |
| GET | `/api/admin/settings` | – | `{ route_choice_enabled: boolean }` |
| PUT | `/api/admin/settings` | `{ route_choice_enabled: boolean }` | 同上 |

## AI 行為變更（提示詞 v2，舊版保留）

- 所有 AI 呼叫帶入：有效班級特性、教師偏好的 `detail`（concise＝每項正文兩句內；medium＝三句內；detailed＝五句內）。
- CoRe 第二層：偏好 `hardest` 含 `goal` 時，思考面向強調選文理由、語言以外的內容目標、與課綱及考點的連結。仍只給面向、不給答案。
- 教學年資（#287）：AI 呼叫的 `input_snapshot.preferences` 記 `experience_band`（有起始學年度時是四級 `0-3`／`4-7`／`8-15`／`16+`，`experience_from: "start_year"`；還沒補填時沿用舊答案 `0-2`／`3-9`／`10+`，`experience_from: "legacy"`；都沒有時 null）。目前的提示詞沒有依年資改寫內容，這個欄位是之後依年資調整建議時要用的分級。
- 新鷹架：`SC-MATERIAL`（教材優先候選重點，content_design_support；#400 移除端點後不再使用，資料列保留）、`SC-PREF`（偏好驅動的預設展開，teacher_control_fading）、`SC-CONTEXT`（Manna 已帶入的資訊，teacher_control_fading）。

---

# UX 審查 R1–R3（`docs/UX_REVIEW.md`，`docs/ux-review` 分支；已核准的三項）

以下為**新增或變更**；未提到的端點維持原樣。

## 班級特性沿用（R3／決定 D2）

新單元的班級特性預設沿用教師**上一個單元**，第一個單元才用偏好問卷 P6。`POST /api/units` 沒帶 `class_profile` 時：

1. 該教師**最近建立**、未刪除（`deleted_at IS NULL`）、班級特性不是空白的單元 → 沿用它的 `class_profile`（來源 `previous_unit`）。
2. 沒有這樣的單元 → 偏好最新版的 P6 `class_profile`（不是空白時為 `preference`）。
3. 都沒有 → 空字串（`none`）。

有帶 `class_profile` 時一律以請求為準，空字串也是（來源 `teacher`）。只看同一位教師自己的單元；只是複製教師自己寫過的文字，不經 AI。

```ts
type ClassProfileSource = "teacher" | "previous_unit" | "preference" | "none";

// Unit 新增
interface Unit { /* 原欄位… */ class_profile_source: ClassProfileSource | null; }
// 建立單元時班級特性的來源；此功能之前建立的單元為 null。之後用 PUT 修改班級特性不會改變它
```

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| POST | `/api/units` | 同原本 | `Unit`。依上方規則決定預設；來源記在 `units.class_profile_source`，沿用的單元記在 `units.class_profile_source_unit_id`，供研究追溯 |

前端建立單元時不帶 `class_profile`（由後端套用預設並記錄來源）；帶了就記為 `teacher`。

## 課例頁首屏與收合（R1）

課例頁首屏只有「今天要教什麼？」（教案的 `objective`）與正下方的「開始本節課」。CoRe 連結、教學步驟（含時間與差異化欄位）、課堂紀錄、本課背景、SIOP 提示、其他老師怎麼教都收合，標題帶數量（例如「教學步驟（3）」「連結的 CoRe 重點（2）」）；課例已有步驟時「教學步驟」預設展開。沒有新增端點。

`POST /api/scaffold-events` 新的 trigger 值：

| scaffold_code | action | trigger | 時機 |
|---|---|---|---|
| `SC-SIOP` | `show` | `collapsed` | 課例頁載入、有 SIOP 提示：收合的「SIOP 提示（n）」出現（原本是內容直接顯示，沒有 trigger） |
| `SC-SIOP` | `expand`／`skip` | `section` | 教師展開／收合該區 |
| `SC-CASES` | `show` | `collapsed` | 同上，「其他老師怎麼教（n）」 |
| `SC-CASES` | `expand`／`skip` | `section` | 同上 |
| `SC-PREF` | `show` | `preference:hardest=differentiation` | 改為在「教學步驟」展開、差異化欄位真的出現時才記（原本在頁面載入時記） |

其他既有紀錄（`SC-RAG` 的 request／show／use／skip、`SC-SIOP` 的 use 與 `more`、`SC-CASES` 的個別案例與 `search`、`SC-PREF` 的 `manual:differentiation` 與 `preference:hardest=material`）不變。

## 不會默默丟掉沒存的內容（R2）

- 「開始本節課」：教案有未儲存的修改時，先 `POST /api/lessons/:id/versions` 存成新版本，再 `POST /api/lessons/:id/runs`（課堂紀錄因此記到正確的教案版本）；存檔失敗就不開始，並顯示原因。本課背景有未儲存的修改時一併先 `PUT /api/lessons/:id`。
- 「完成課後補寫」：有改過但沒按「儲存這張書籤」的書籤，先逐張 `PUT …/review`，全部成功才 `POST /api/runs/:id/review/complete`；任何一張失敗就不完成。
- 課例頁與課後補寫頁有未儲存的內容時，站內換頁先在頁面上確認（儲存後離開／留在這頁／不儲存，直接離開），關閉或重新整理分頁由瀏覽器提醒（`beforeunload`）。
- 仍是教師按鈕觸發的存檔，「每次存檔產生新版本」不變；沒有改動時不會多存一個版本。

---

# 帳號與角色

以下為**新增**；沒有新的資料表或 migration（`teachers.role` 本來就有，`0007` 的 CHECK 已含六種角色）。issue #267 加上 Email、Google 綁定與停用（`0085_google_login.sql`），見本節的「Google 綁定與停用」。

主持人可以在後台變更已經存在的帳號的角色，例如把一位已在使用平台的教師改成知識庫管理員。

## 型別

```ts
interface Account {
  id: number;
  research_id: string;        // 研究編號（假名）
  school_track: SchoolTrack;
  role: Role;
  created_at: string;         // 建立帳號的時間（用 Google 註冊；issue #267 之前的帳號是第一次用邀請碼登入）
  is_self: boolean;           // 目前登入的主持人自己
  email: string | null;       // 已綁定的 Google 帳戶 Email（解密後；沒綁或 IDENTITY_KEY 讀不出來時 null）
  assigned_email: string | null; // 主持人指定、還沒有人用來登入的 Email
  google_linked: boolean;     // 是否已綁 Google
  disabled: boolean;          // 是否已停用
}
```

## 端點（`administer`：只有 `pi`；其他角色 403，未登入 401）

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/admin/accounts` | – | `Account[]`：未刪除（`deleted_at IS NULL`）的帳號，最早加入的在前 |
| PATCH | `/api/admin/accounts/:id` | `{ role: Role }`（不接受其他欄位） | 變更後的 `Account` |
| PUT | `/api/admin/accounts/:id/google-email` | `{ email: string }` | 變更後的 `Account`（見「Google 綁定與停用」） |
| DELETE | `/api/admin/accounts/:id/google` | – | 變更後的 `Account` |
| PUT | `/api/admin/accounts/:id/disabled` | `{ disabled: boolean }` | 變更後的 `Account` |

`PATCH` 的錯誤：

- `400`：角色不是六種之一、缺 `role` 或帶了其他欄位。
- `404`：沒有這個帳號，或帳號已刪除。
- `409`：變更自己的角色（「不能變更自己的角色：請另一位主持人幫你變更…」，避免主持人把自己鎖在後台外）；或變更後平台上不再有任何未刪除的 `pi`（「平台至少要有一位主持人…」）。
- 角色和現在相同時不算變更：回 `200` 與帳號，什麼都不改、不記錄（自己的帳號也一樣）。

## 規則

- **立即生效，不必重新登入**：每個請求都從 `teachers` 重新讀角色（`sessions` JOIN `teachers`），所以對方的下一個請求就依新角色檢查，`GET /api/me` 的 `capabilities` 也跟著變。前端只在載入網站時讀 `/api/me`，所以對方重新整理網頁後才會看到（或不再看到）對應的入口。
- **主持人可以變更另一位主持人**（例如有第二位主持人後，把原本的主持人改成知識庫管理員），但不能變更自己。
- **一次一個變更**：在交易裡用 advisory lock 排隊，並在鎖內重新讀取呼叫者自己的角色（也要沒被停用）。兩位主持人同時把對方改掉或停用，不會兩個都成功；剛被拿掉主持人角色或被停用的人，也不能接著變更別人（403）。角色、Google 綁定與停用共用同一個鎖。
- 「最後一位主持人」只算沒被停用的 `pi`。
- **紀錄**：伺服器日誌記一行 `account role changed`，只有 `actor_id`、`account_id`、`from`、`to`（id 與角色，沒有研究編號或其他個資）。不寫 `usage_logs`（那是研究資料）。

## Google 綁定與停用（issue #267）

- **帳號列表**的 `email`、`assigned_email` 是 `identity_map` 解密後的值，只有這個主持人端點回傳；`/api/me`、研究儀表板、`usage_logs` 都沒有 Email。伺服器沒設 `IDENTITY_KEY` 時一律 `null`。
- **指定 Google Email**（`PUT …/google-email`）：給還沒綁 Google 的帳號指定一個 Email（去頭尾空白、轉小寫後存，加密）。這個 Email 的 Google 帳戶第一次登入時就綁到這個帳號，`assigned_email` 清掉、`email` 換成 Google 回的 Email（見「Google 登入」的「找帳號」）。用途：現有帳號改用 Google、老師換了 Google 帳戶。再指定一次就換掉前一個。
  - `400`：Email 格式不對。`409`：帳號已綁 Google（先解除綁定）；或同一個 Email 已經指定給另一個帳號、或已經是另一個帳號綁定的 Email（比對不分大小寫）。`503`：伺服器沒設 `IDENTITY_KEY`。
- **解除 Google 綁定**（`DELETE …/google`）：清掉 `google_sub_hash`、`email` 和 `assigned_email`；原本有綁的話撤銷這個帳號所有 session。之後可以再指定新的 Email。不能對自己做（409）。沒綁的帳號也可以呼叫（只清掉指定的 Email）。
- **停用／恢復**（`PUT …/disabled`）：`teachers.disabled_at`。停用時撤銷這個帳號所有 session，之後 `authenticate`、Google 登入（`/login?error=disabled`）都拒絕；帳號的內容不刪。恢復後可以再登入。不能停用自己（409）。狀態和現在相同時回 200、什麼都不改。
- 三個操作都在伺服器日誌寫一行，只有 `actor_id`、`account_id` 和動作（`account Google Email assigned`、`account Google sign-in unbound`、`account disabled state changed` 加 `action`），沒有 Email；不寫 `usage_logs`。
- 新帳號一律是 `teacher`，角色照舊在這頁改。

## 前端

後台管理 `/admin`（只有 `administer`）新增「帳號與角色」：每列是研究編號、學校類型、加入日期與角色下拉選單（`ROLE_LABELS`；issue #267 起還有 Google 狀態與指定、解除、停用，見「Google 登入」的「前端」）。選了新角色後，先在該列下方確認（寫出帳號、原角色與新角色，以及新角色代表什麼），按「確定變更」才送出；成功或失敗的訊息顯示在該列。自己的那列只顯示角色並標示「你」，不能變更。區塊上方一行說明知識庫管理員能做與不能做的事（管理知識庫的教材、學習單範本、課綱條目與詞彙；不能管理帳號、變更平台設定，也看不到其他教師的資料）。

## 程式進入點

`routes::admin::accounts`（`list_accounts`、`update_account_role`、`role_change_conflict`、`assign_google_email`、`unbind_google`、`set_disabled`）、`auth::require_role`；測試 `api/tests/accounts_home_misc/accounts.rs`、`api/tests/accounts_home_misc/google_login.rs`、`web/src/__tests__/admin.test.tsx`。

---

# Google 登入（issue #267）

任何 Google 帳戶都能自己建立帳號（**開放註冊**，研究編號自動產生），只用 Google 登入。邀請碼在現有帳號都綁好 Google 之後移除（issue #267 第 3 部分：`POST /api/auth/login`、`POST /api/admin/invites`、`ADMIN_BOOTSTRAP_CODE` 都拿掉，migration `0086_drop_invite_codes.sql` 刪掉 `invite_codes`）。Migration `0085_google_login.sql`；程式在 `api/src/routes/google_login.rs`（流程）、`api/src/google_login.rs`（Google 協定：交換 code、檢查 ID token）、`api/src/identity.rs`（加密與雜湊）。

## 流程

整個流程在伺服器端完成，前端最後拿到的是原本的 bearer session（`{ token, teacher }`，和以前的邀請碼登入相同），其他 API 都不用改。

1. 登入頁的「使用 Google 帳戶繼續」整頁導向 `GET /api/auth/google/start?next=<站內路徑>`。
2. API 產生 state、nonce 和 PKCE（S256），放進 HMAC 簽章的 cookie `manna_google_state`（HttpOnly、Secure、SameSite=Lax、`Path=/api/auth/google`、10 分鐘；簽章金鑰由 `IDENTITY_KEY` 衍生），然後導向 Google：scope `openid email`、`prompt=select_account`。
3. Google 導回 `GET /api/auth/google/callback`（每次都清掉 state cookie）：
   - 先核對 state，再用 client secret＋PKCE verifier 向 `https://oauth2.googleapis.com/token` 換 token（10 秒逾時）。
   - ID token 直接從 Google 的 token 端點經 TLS 取得，所以不再驗簽章（OpenID Connect Core §3.1.3.7）；檢查 `iss`（`https://accounts.google.com` 或 `accounts.google.com`）、`aud`（`GOOGLE_CLIENT_ID`）、`exp`、`nonce`，`email_verified` 必須是 true。
   - 認人用 `sub`（Google 帳戶編號），不用 Email。
4. 依「找帳號」的結果發一張一次性的票：隨機值放在 HttpOnly cookie `manna_google_ticket`（`Path=/api/auth/google/`），資料庫 `login_tickets` 只存雜湊，用過就失效，過期一天後刪除。再導回前端 `/login/google?next=…`。
   - 已有帳號：**登入票**，2 分鐘。
   - 要註冊：**註冊票**，30 分鐘，票上記著 `sub` 雜湊和加密的 Email。
5. 前端呼叫 `POST /api/auth/google/finish`（不帶 body）：
   - 登入票：回 `{ token, teacher }` 並清掉 cookie。帳號在發票之後被停用 → 403。
   - 註冊票：回 `{ needs_registration: true }`（票不作廢），前端改顯示「完成註冊」畫面。
   - 沒有票、票已用過或過期 → 401（「登入已逾時或已使用過，請重新用 Google 登入。」）並清掉 cookie。
6. 前端照原本的方式存 token。

**`next`**：只接受站內路徑——以 `/` 開頭、但不是 `//` 或 `/\`，沒有控制字元，最長 1024 字。其他一律回首頁 `/`。`next` 存在簽章的 state cookie 裡，callback 之後無法竄改。

**失敗時**導回 `/login?error=<代碼>`（`next` 不是首頁時一併帶回 `&next=…`），網址只帶代碼。Google 的 code、token、Email 都不會出現在網址或伺服器日誌：請求日誌對 `/api/auth/google/*` 只記路徑、不記 query。

| 代碼 | 情況 |
|---|---|
| `unavailable` | 伺服器沒設定 Google 登入 |
| `cancelled` | 使用者在 Google 按取消（`error=access_denied`） |
| `state` | state cookie 不在、過期、簽章不符，或 state 不符 |
| `google_unavailable` | 連不上 Google（或 Google 回 5xx、其他 `error`） |
| `token` | Google 拒絕這個 code，或 ID token 的 `iss`、`aud`、`exp`、`nonce` 不符 |
| `email_unverified` | Google 沒驗證這個 Email |
| `disabled` | 帳號已停用 |
| `registration_closed` | 新的 Google 帳戶，但「開放註冊」關著 |
| `server` | 其他錯誤（細節在伺服器日誌） |

## 找帳號

callback 拿到 `sub` 後依序判斷：

1. **`sub` 已綁某個帳號**（`identity_map.google_sub_hash`）：帳號被停用（或已刪除）就拒絕（`disabled`），否則發登入票。Google 回的 Email 和存的不同（或用現在的 `IDENTITY_KEY` 解不開）就更新。
2. **沒見過的 `sub`，但主持人替某個帳號「指定」了這個 Email**（`assigned_email_enc`，比對不分大小寫；只看還沒綁 Google、沒刪除的帳號）：帳號停用就拒絕；否則綁上去（寫入 `google_sub_hash` 與 Email、清掉指定的 Email）並發登入票，不另建帳號。
3. **`ADMIN_BOOTSTRAP_EMAIL` 且資料庫裡還沒有 `PI-001`**：直接建成 `PI-001`（角色 pi、學校類型 general），發登入票，不經過「完成註冊」，也不看「開放註冊」。`PI-001` 存在之後這個變數沒有作用；已在運作的站，現有帳號改用「指定 Google Email」。
4. **「開放註冊」開著**：發註冊票。
5. **「開放註冊」關著**：拒絕（`registration_closed`，登入頁顯示「目前不開放註冊，請聯絡計畫團隊」）。

## 註冊

`POST /api/auth/google/register`，body `{ school_track: "general" | "vocational" | "comprehensive"; terms_version: "YYYY-MM-DD"; display_name?: string; public_name?: string; research_consent?: { agreed: boolean; version_no: number } }`，要帶註冊票 cookie（`public_name` 規則同 `PUT /api/me/public-name`）。

- `school_track` 必填（一般、技職、綜高三選一），之後要改得找主持人；沒帶或值不對 → 400。`display_name`（稱呼）選填，規則和 `PUT /api/me/display-name` 相同（最多 20 字，不能有換行或控制字元）→ 400。
- `terms_version` 必填，是她同意的服務條款的日期（issue #710）；沒帶或不是日期 → 400「請先同意服務條款。」。
- `research_consent` 是研究同意那一格有沒有勾（`agreed`）和她看到的是哪一版研究說明；還沒發布研究說明、畫面上沒有這一格時不送，帳號就是「還沒回答」。沒有這一版 → 400（見「研究說明與研究同意」）。
- **表單填錯都不會用掉票**：前面幾項在用票之前檢查，研究說明的版本不對時整個交易取消，票還能再用。
- 票已用過、過期、不是註冊票 → 401。「開放註冊」在發票之後被關掉 → 403（票不作廢，重新開放後還能用）。這個 Google 帳戶同時已在另一個分頁註冊完成 → 409。
- 建帳號：`role = teacher`、`terms_version` 與 `terms_accepted_at`、`identity_map` 一列（`google_sub_hash`、加密的 Email），有回答研究同意時再加 `research_consents` 一列（`source = 'register'`）。研究編號沿用 `T-{西元年}-{流水號}`，年份用台灣時間，流水號三位數起（`T-2026-001`），取同一年現有最大號＋1；在交易裡用 advisory lock，同時註冊不會撞號。
- 帳號只在這一步建立，和 session 同一個交易：不會留下半途而廢的帳號。成功回 `{ token, teacher }`，票作廢並清掉 cookie。

## 存什麼

| 欄位 | 內容 |
|---|---|
| `identity_map.google_sub_hash` | `sub` 的 SHA-256（hex），UNIQUE。不用金鑰，所以加密金鑰出問題時登入照常 |
| `identity_map.email_enc` | Google 回的 Email（轉小寫），AES-256-GCM（`IDENTITY_KEY`，每筆隨機 nonce；格式：版本位元組＋12 位元組 nonce＋密文） |
| `identity_map.assigned_email_enc` | 主持人指定、還沒有人用來登入的 Email，同樣加密；綁定成功就清掉 |
| `teachers.disabled_at` | 停用時間 |
| `teachers.terms_version`、`terms_accepted_at` | 註冊時同意的服務條款是哪一版、什麼時候同意；#710 之前的帳號和 `PI-001` 是 null |
| `login_tickets` | 一次性票的雜湊、種類、帳號或（註冊票）`sub` 雜湊與加密的 Email、到期與使用時間 |

- 移除沒用到的 `identity_map.google_sub_enc`、`name_enc`。
- 不存 Google 給的姓名和頭像，也不自動拿 Google 的名字當稱呼。
- Email 不進 `usage_logs`、研究事件、伺服器日誌和研究儀表板。研究資料庫的唯讀角色讀不到 `identity_map`、`login_tickets`（public schema，見「研究儀表板」）。

## 設定

| 變數 | 說明 |
|---|---|
| `GOOGLE_CLIENT_ID`、`GOOGLE_CLIENT_SECRET` | Google Cloud 的 OAuth 用戶端（網頁應用程式） |
| `GOOGLE_REDIRECT_URI` | `https://<網站>/api/auth/google/callback`，要和 OAuth 用戶端設定的「已授權的重新導向 URI」完全相同 |
| `IDENTITY_KEY` | 32 位元組，base64（`openssl rand -base64 32`）或 64 個 hex。**要另外備份**：換了金鑰，存著的 Email 就讀不出來（登入不受影響，下次登入時用新金鑰重新加密） |
| `ADMIN_BOOTSTRAP_EMAIL` | 空資料庫用：這個 Email 的 Google 帳戶第一次登入就成為 `PI-001` |

- 三個 `GOOGLE_*` 要嘛都設、要嘛都不設；只設一部分時伺服器啟動失敗並指出缺哪一個。設了 Google、沒設 `IDENTITY_KEY` 時啟動失敗並說明。都不設時 Google 登入關閉（`/api/auth/config` 的 `google: false`，`start` 導回 `/login?error=unavailable`），**沒有人能登入**：正式站一定要設。
- 這些變數都列在 `docker-compose.yml`，值只填在 Coolify。
- **開放註冊**：平台設定 `registration_open`，預設開。`GET /api/admin/settings` 多回 `registration_open`；`PUT /api/admin/settings` 的兩個開關都改成選填（只改帶了的，都沒帶 → 400），回傳兩個開關現在的值。「開放註冊」不是研究資料：改的時候只在伺服器日誌寫一行（`actor_id`、`registration_open`），不寫 `usage_logs`。
- `GET /api/auth/config`（不需登入）：`{ google: boolean, registration_open: boolean }`，給登入頁判斷要顯示什麼。

## 前端

- **登入頁 `/login`**：先讀 `GET /api/auth/config`。`google: true` 時主按鈕是依 Google 品牌規範的「使用 Google 帳戶繼續」（白底、灰框、四色 G，`web/src/components/GoogleButton.tsx`），開放註冊時不顯示任何說明，關閉註冊時顯示「目前不開放註冊，只有已經有帳號的老師可以登入。」，之後只放「隱私說明」連結（issue #589）。`google: false` 時顯示「目前無法登入：這個站還沒有設定 Google 登入。請聯絡計畫團隊。」；讀不到這個端點時顯示「連不上伺服器，請稍後重新整理再試。」。`?error=` 依上表顯示中文說明（`web/src/lib/googleLogin.ts`）；`?next=` 照伺服器的規則檢查後帶給 Google 登入。標題下「第一次來？先看看蔓娜是什麼。」的「蔓娜是什麼」打開「關於蔓娜」彈出視窗；這個瀏覽器沒看過時，視窗自己打開，但網址帶 `?error=` 或有登入過期等訊息時不自己打開。
- **`/login/google`**：呼叫一次 `finish`（React 重跑 effect 也只呼叫一次，票只能用一次）。已有帳號：存 token 後進 `next`（`/dashboard` 是獨立頁面，整頁導過去）。新帳號：「完成註冊」畫面——學校類型（普高／技高／綜高，必選）、稱呼（選填）、同意服務條款（必勾）、研究同意（選填，預設不勾，發布過研究說明才顯示）、隱私說明摘要與完整說明的連結；送出後進首頁。票過期或被拒時顯示伺服器的訊息和「回到登入頁」。
- **隱私說明 `/privacy`**：不需登入，Google 的 OAuth 同意畫面也連到這頁。存了什麼（Email 加密、只有主持人看得到；Google 帳戶編號的雜湊；研究編號、學校類型、稱呼；備課內容，研究資料只用研究編號）、不存什麼（姓名、頭像、Google 密碼；只向 Google 要 Email 與帳戶編號）、聯絡與刪除方式（寫信給計畫聯絡窗口 `CONTACT_EMAIL`，`web/src/lib/contact.ts`；IRB 要求列出，issue #547）。
- **關於蔓娜 `/about`**：不需登入（issue #547），第一次來的老師先知道這是什麼平台。內容是主持人提供的介紹文字與聯絡方式（同 `web/src/lib/contact.ts`）；頁尾在未登入時放「用 Google 帳號登入」（Google 登入沒設定時改成「前往登入頁」），已登入時放「回到 Manna」，另有隱私說明的連結。隱私說明頁尾連到這頁。
- **「關於蔓娜」彈出視窗**（issue #631）：介紹文字與 `/about` 相同（`web/src/components/about/AboutText.tsx`），按「知道了」、「關閉」、Escape 或視窗外關掉。沒看過的瀏覽器在登入頁與首頁 `/`（已經登入的老師）自己打開一次，其他頁不會；關掉就在 `localStorage` 記 `manna.aboutSeen=1`（瀏覽器擋住儲存時只記到重新整理前）。之後可從登入頁的「蔓娜是什麼」或帳號選單的「關於蔓娜」再打開。
- **後台「帳號」**：每列多一行 Google 狀態（「Google：Email」「已指定 x，等對方第一次用 Google 登入」「尚未綁定 Google」）和「已停用」標籤；動作有「指定 Google Email」（沒綁時）、「解除綁定」／「取消指定」、「停用帳號」（先確認）／「恢復帳號」。自己的那列只能指定 Email（`AccountAccess.tsx`）。
- **後台「模型與研究設定」的平台設定**：多一個「開放註冊」開關（舊伺服器沒有 `registration_open` 時不顯示）。
- **研究儀表板 `/dashboard`**：用同一顆 Google 按鈕（`next=/dashboard`），登入後回到儀表板；伺服器沒有 Google 登入時說明目前無法登入。進入條件照舊（主持人、12 小時內建立的 session）。
- **已安裝的 app（主畫面版）**：導向 Google 再回來的流程要在 iOS 和 Android 實機測。

## 風險

- **AI 費用**：開放註冊後任何人都能用 AI 功能。除了「每人同時 2 個工作」，每個教師帳號每天的模型呼叫次數有上限（見「每日 AI 用量上限」，預設 200 次）；萬一被濫用，主持人先關掉「開放註冊」，再停用帳號。
- **學校的 Google Workspace 帳號**：學校管理員可能擋掉第三方應用程式，這時請老師改用個人 Google 帳戶。
- **關閉註冊時加不了新人**：邀請碼移除後，帳號只能由 Google 註冊建立；「指定 Google Email」只能指向已經存在的帳號。「開放註冊」關著時要加新的老師，得先暫時打開。
- **沒設 Google 就沒有人能登入**：本機開發也要有一個重新導向到 `http://localhost:5173/api/auth/google/callback` 的 OAuth 用戶端（見 README）。

---

# 研究說明與研究同意（issue #710）

主持人在後台發布「研究說明」，老師看過後決定要不要讓自己的資料用於研究。同不同意、有沒有回答，網站的功能都一樣，只影響研究資料的匯出（見 [worksheets.md](worksheets.md)「學習單製作歷程（研究儀表板）」）。Migration `0139_research_consent.sql`；規則在 `api/src/research_consent.rs`。

- **研究說明**（`research_statements`）：每發布一次就是新的一版，已發布的不能改也不能刪。第一版發布之前，不問任何人，匯出照舊。
- **研究同意**（`research_consents`）：每次回答加一列，不修改舊的，以最新一列為準：`agreed` 同意、`declined` 不同意；一列都沒有是 `pending`（還沒回答）。發布新的一版不會讓之前的回答失效。
- **在哪裡回答**（`source`）：註冊時（`register`，沒勾就記為不同意，之後不再問）、首頁的視窗（`prompt`，還沒回答的帳號；關掉不算回答）、個人設定（`settings`，隨時可以改）。
- view `teacher_research_consent` 是唯一算「目前狀態」和「能不能匯出」（`exportable`：最新的回答是同意，或還沒有任何一版研究說明）的地方。`teachers.consent_scope` 沒有用到。

型別：`ResearchStatement` = `{ version_no: number; body: string; published_at: string }`；`MyResearchConsent` = `{ status: "pending" | "agreed" | "declined"; decided_at: string | null; version_no: number | null; statement: ResearchStatement | null }`（`version_no` 是她回答的那一版，`statement` 是目前這一版）。

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/research-statement` | – | `{ statement: ResearchStatement \| null }`：目前這一版。不需登入（註冊畫面要用） |
| GET | `/api/me/research-consent` | – | `MyResearchConsent`；任何已登入的帳號 |
| PUT | `/api/me/research-consent` | `{ agreed: boolean; version_no: number; source: "prompt" \| "settings" }` | `MyResearchConsent`。`version_no` 是她看到的那一版，任何發布過的版本都收；沒有這一版 → 400「找不到這一版研究說明，請重新整理頁面再選一次。」。和最新的回答完全相同（同一版、同一個答案）時不多寫一列 |
| GET | `/api/admin/research-statements` | – | `{ items: Array<ResearchStatement & { published_by: string }>; counts: { agreed; declined; pending } }`：每一版，新的在前（`published_by` 是研究編號）；`counts` 算沒刪除、沒停用的帳號。只有主持人 |
| POST | `/api/admin/research-statements` | `{ body: string }` | 201，新的一版。去頭尾空白；空白 → 400，超過 10,000 字 → 400，和目前這一版相同 → 409。同時發布時一個一個來，版號不會重複。只有主持人 |

---

# 產生進度（進度表）

Migration `0027_generation_progress.sql`。產生東西時（學習單、閱讀理解題、差異化學習單、課堂活動、教學套件、評量、修改學習單、草擬學習目標），頁面顯示一個「進度」表：依序列出這次真正會做的步驟，做完的變灰、正在做的有橘點、還沒做的照常顯示；失敗的那一步附上原本就會顯示的錯誤文字。步驟由伺服器在工作進行時寫入（每換一步寫一次），不是前端的計時器。

## 型別

```ts
interface ProgressStep {
  key: string;      // 同一次產生裡不變：read、tasks、warmup、scaffolds、exit_ticket、template、words、word_extras、pattern、bloom:<level>、bloom_check、pictures、curriculum、plan、siop、sample、revise、save、draft、check…
  label: string;    // 給老師看的繁體中文（見下表）
  status: "pending" | "running" | "done" | "failed";
  note?: string;    // 進行中的補充：「重試中」（同一步的第二次呼叫）、「重出層次不符的題目」、「再判斷一次」、「辨識掃描檔」；配圖做完後的說明（見「配圖這一步」）
  count?: { done: number; total: number };  // 由好幾件組成的一步：配圖中（3／6）、照版型寫各區塊（2／8）、讀範本時的 OCR 頁數
  message?: string; // failed 的一步：原本的錯誤文字（例如工作的 message、這一輪的 error）
  preview?: string[]; // 這一步寫好的題目（英文，最多 12 行）：產生學習單時「出題」與逐層次的每一層完成就附上，整份還在做時頁面先給老師看（#547）
}
interface RunProgress {
  steps: ProgressStep[];       // 依執行順序；略過的步驟（沒勾暖身、圖片關閉…）不列出
  current: number | null;      // 正在做的那一步（教學套件兩部分同時進行時是第一個）；結束後是 null
  status: "running" | "done" | "failed";  // 還有步驟在做或還沒做 → running；之後有一步失敗 → failed，否則 done
  queue?: { job_id: number; ahead: number; eta_secs: number | null };  // 只在排隊中才有（見「AI 工作佇列」）
  estimate_secs?: number;      // 整份學習單通常要多久（秒）：同一種產出最近 30 天內最近 30 次整份產生的第 75 百分位數（從第一個工作建立到存檔；多數在這之內做好，#597），少於 3 次時沒有；只在學習單還在產生時才有（#547）
}
```

回傳的地方（都是頁面原本就在輪詢的回應）：

- `WorksheetState.progress`（`GET /api/worksheets/:id`、產生與重新產生的 202）與 `GET /api/worksheets/:id/jobs` 的 `progress`：這份學習單**最近一次**產生或單區重新產生的步驟。
- `PrepTurn.progress`（`GET /api/prep-sessions/:id` 等回傳整個對話的端點）：這一輪自己的步驟、它的學習單第一次產生的步驟、照版型的輪次在等的範本，以及 SIOP 自我檢核。**只有頁面還用得到的輪次才有**：還在進行的輪次、SIOP 自我檢核還在跑的輪次、結束不到 60 秒的輪次（頁面看得到結果：全部完成或失敗的那一步），以及做了學習單、結束時間還在圖片工作的逾時上限內（圖片開啟時約 8 分鐘：兩倍 `IMAGE_TIMEOUT_SECS` 加 120 秒）的輪次（配圖可能還在畫）。其他輪次一律 `null`，不為它們查資料庫；需要的那幾輪的學習單步驟與圖片張數各用一個查詢一起讀（`WHERE id = ANY(…)`），所以對話再長，每次輪詢多出的查詢最多兩個。頁面載入時已經結束的產生本來就不顯示進度表。
- `POST /api/objective-drafts` 多一個選填的 `progress_id`（頁面自己取，8–64 個英數、`-` 或 `_`；格式不對 400）；等待時 `GET /api/objective-drafts/progress/:progress_id` → `{ progress: RunProgress | null }`（只看得到自己的；還沒開始、別人的鍵或結束 15 分鐘後是 `null`）。

**等待時**（#547）：進度表在學習單還在產生時顯示「通常大約 N 分鐘做好」（`estimate_secs`）與「你可以先離開這一頁；做好時會跳出通知，點一下就能打開。」（做好時寫一則 `worksheet_ready` 通知，老師在平台的哪一頁都會跳出，見 knowledge.md「通知」）；已完成的步驟有 `preview` 時可以展開「先看看寫好的 N 題」。預估讀 `usage_logs` 的 `worksheet_generated`（部分索引 `usage_logs_worksheet_generated_idx`），每次輪詢一個查詢。

`null`：進度功能之前做的學習單與輪次（欄位是 NULL）、還沒產生過的學習單、找教學資源與直接問 AI。頁面這時照舊顯示原本的「Manna 正在…」與工作列表。

## 存在哪裡

- `worksheets.progress`（JSONB）：`{ run_no, steps, pictures, finished }`。`run_no` 對應 `worksheet_jobs.run_no`；不是最近一次的就不回傳。`pictures` 是這次排進去的 `worksheet_images` id，讀的時候算還在畫的張數（配圖那一步在文字完成後仍可能是 running，頁面繼續輪詢到畫完）。
- `prep_turns.progress`（JSONB）：`{ steps, finished }`，只有課堂活動、教學套件的活動規劃與修改學習單這三種自己跑的輪次。學習單類的輪次讀它的學習單（只取第一次產生，之後在編輯器裡的重新產生屬於學習單本身）；SIOP 自我檢核讀 `siop_checks`。
- 草擬學習目標是一個同步請求，進度只放在記憶體（伺服器重啟就沒有，請求本身也一起中斷）。
- 工作死在伺服器重啟裡（工作被 stale 規則關掉、步驟沒有結束）：讀取時把當時在做的那一步標成 failed（「這次產生中斷了…」或這一輪的錯誤）。讀取從不寫資料庫：開著太久（超過圖片工作的 stale 上限）的圖片算畫完了。
- 寫入：每換一步寫一次，沒有改變就不寫。完整學習單約 12 次（開始 1、讀教材完成 1、四步各開始與完成 8、記下排進去的圖 1、結束 1；修正呼叫的「重試中」每次多 1）；照版型約 7＋區塊數次（每完成一個區塊 1 次，最多 16 個區塊）。配圖進度從 `worksheet_images` 讀，不寫。

## 各種產出的步驟

| 產出 | 步驟 |
|---|---|
| 完整學習單 | 讀教材 → 寫逐段任務 → 寫暖身（有勾或沒有設定時）→ 寫鷹架 → 寫 Exit ticket → 配圖（圖片開啟時；見「配圖這一步」） |
| 照版型／照我的學習單做 | （備課對話：讀你的學習單範本，OCR 時附頁數）→ 讀教材 → 照版型寫各區塊（n／m，三個同時寫）→ 配圖 |
| 閱讀理解題 | 讀教材 → 每個層次一步「出『記憶』題」…（依 Bloom 順序，一層一次呼叫）→ 判斷 Bloom 層次（重出層次不符的題目、再判斷一次寫在 note）→ 配圖（老師指定了圖時） |
| 差異化學習單 | 讀教材 → 每個層次「出『X』題與三版支持」（三個版本的支持在同一次呼叫裡寫，沒有另外一步）→ 判斷 Bloom 層次 |
| 單字學習單 | 讀教材 → 準備每個字的練習 → 加上你選的活動（有加選時） |
| 句型學習單 | 讀教材 → 準備句型的例句和練習 |
| 單區重新產生 | 讀教材 → 重寫這一區的任務 → 寫鷹架 → 配圖；暖身：重寫暖身 → 寫鷹架（→ 配圖）；Exit ticket：重寫 Exit ticket（→ 配圖；括號裡的只在指定或提到圖時）；照版型：照版型重寫這一區 → 配圖；Bloom：重出『X』題 → 判斷 Bloom 層次 |
| 課堂活動 | 讀教材 → 找課綱條目 → 規劃教學活動（重試寫在 note）→ SIOP 自我檢核 |
| 教學套件 | 讀教材（兩部分共用一步）→ 找課綱條目 → 規劃教學活動 → 差異化學習單的各層次 → 判斷 Bloom 層次 → SIOP 自我檢核（活動規劃與學習單同時進行） |
| 評量、做學習單（備課對話） | 同完整學習單，最後加 SIOP 自我檢核（評量沒有） |
| 修改學習單 | 讀學習單 → 照你的指示修改 → 存成新版本 |
| 草擬學習目標（/create、首頁） | 讀教材 → 找課綱條目 → 草擬學習目標 → 檢查目標（第二輪時加「重新草擬沒通過的目標」「再檢查一次」） |

### 配圖這一步（`pictures`，#652）

| 時候 | `label` | `note` |
|---|---|---|
| 還沒開始 | 老師指定了圖：「配圖」；否則「配圖（有需要才畫）」 | – |
| 正在畫 | 「配圖中」（`count`） | – |
| 做完 | 「配圖」 | 有圖沒畫成功（目前仍是那個位置的 `failed`）：「N 張沒有畫成功」 |
| 成功的一輪、沒有排到任何圖 | 「配圖」（`done`，步驟保留） | 啟用的區塊都沒有圖片位置：「這次沒有安排圖片」；有位置但都沒畫（關閉、沒有儲存、上限）：「圖片沒有畫，原因寫在圖片的位置」 |

重新產生的區塊保留原本的圖、沒有新的要畫時，這一步拿掉。失敗的一輪沒有排到圖時也拿掉。圖片關閉時本來就不列。張數與失敗數用同一個查詢讀，查詢數不變。

失敗的輪次：失敗的那一步之後還沒做的步驟不列出；沒有任何一步失敗時（例如教學套件的學習單沒有題目）把原因放在最後一步或「做差異化學習單」。

## 前端

`RunProgressPanel`（`web/src/components/RunProgress.tsx`）：標題「進度」、× 關閉（只關這一次產生）、`<ol>` 每步一行、正在做的那一步 `aria-current="step"`、`role="status"` 的 polite live region 說「進行中：寫暖身（第 3 步，共 5 步）」「全部完成」「沒有成功：寫暖身」。全部完成後面板自己消失，不用老師關（live region 留在面板外面，仍會說「全部完成」；頁面還在等這次產生的學習單載入時傳 `hideDone={false}` 先留著步驟）；失敗會一直留著直到老師關掉。頁面載入時已經結束的產生不顯示（頁面本來就會說結果）。顯示在備課對話底部輸入列、學習單頁的產生進度處，以及 /create 與首頁的草擬目標面板。

## 測試用假模型

教材文字裡放 `FAKE_PACED`：每一次呼叫先等 400 ms（在 `ai::execution::call_recorded`），測試可以一步一步看到進度（`api/tests/prep_sop/progress.rs`）。

# AI 工作佇列

設計與取捨見 [AI_REQUEST_CONTROL.md](../AI_REQUEST_CONTROL.md)。Migration `0057_ai_jobs.sql`。環境變數 `AI_QUEUE_ENABLED`（**預設 `false`**）打開後，備課對話的輪次、整份學習單的產生、單區重新產生、逐區修改（提案）、課例 SOP 的各步驟、版型讀取與 SIOP 自我檢核不再當場開始，而是進資料庫的工作佇列（`ai_jobs`），由伺服器的分派器照規則分配；送出的端點照舊回 202（或 201），畫面照舊輪詢。關閉時一切照舊，下面的欄位與端點都不會出現。

## 進度裡的 `queue`

`RunProgress`（`WorksheetState.progress`、`GET /api/worksheets/:id/jobs` 的 `progress`、`PrepTurn.progress`）在這次產生的工作**還在排隊、還沒開始**時多一個欄位：

```ts
queue?: {
  job_id: number;          // 取消排隊用：DELETE /api/ai-jobs/{job_id}
  ahead: number;           // 會比這一個先開始的排隊中工作數（優先級、先來先到；老師之間輪流會讓實際順序略有出入，所以是估計）
  eta_secs: number | null; // ahead ÷ AI_MAX_RUNNING_JOBS × 最近一小時同類工作的平均執行秒數；沒有資料時 null
}
```

開始執行後欄位就消失（`progress.steps` 照常前進）。沒有自己的進度表的短輪次（直接問 AI）在排隊時回一個只有一步「等待處理」（`key: "wait"`）的進度，開始執行後恢復成 `null`。做學習單的輪次（`worksheet`／`assessment`／`comprehension`／`tiered`／`kit`）排隊時顯示的是它的學習單那一次產生的位置。

## 其他功能的 `queue`

和進度裡的 `queue` 同一個形狀（`{ job_id, ahead, eta_secs }`，只在還排隊時才有），出現在這些功能原本就在輪詢的回應：

- 單區重新產生：和整份學習單一樣，在 `progress.queue`。
- `Proposal.queue`（逐區修改的提案，`GET /api/worksheets/:id/proposals`、`…/proposals/:pid` 與 `POST …/revise` 的 202）：提案 `status = "running"` 而且還在排隊時。
- `SopJob.queue`（`GET /api/sop-jobs/:id`、`GET /api/lessons/:id/sop` 的 `jobs`，以及各 `POST /api/lessons/:id/sop/…` 的 202）：`status = "running"` 而且還在排隊時；這時 `phase` =「排隊中」。
- `SiopCheck.queue`（`PrepTurn.siop_check`、`GET/POST …/siop-check`）：`status = "running"` 而且還在排隊時；輪次的 `progress.queue` 同時帶同一個值。
- 版型讀取（`GET /api/worksheet-templates/:id`）：`status = "extracting"` 而且還在排隊時有 `queue`（建立、重讀的 202 與存檔的回應沒有，因為頁面是靠這個 GET 輪詢）。版型的 `queue.job_id` 同樣可以用 `DELETE /api/ai-jobs/:id` 取消；取消後版型 `status = "failed"`，`error` =「已取消排隊。」。

## `DELETE /api/ai-jobs/{id}`

取消排隊。只有工作的擁有者（別人的或不存在的：404 「找不到這個工作。」）；只有還在排隊的（已經開始或結束：409「這個工作已經開始或結束了，沒辦法取消排隊。」）。成功 204，沒有內容。同時：

- 備課對話的輪次 → `failed`，`error` =「已取消排隊。」；
- 單區重新產生 → 同學習單的產生（這一次的工作列結束為 `error`，進度 `failed`；不影響備課輪次）；
- 逐區修改 → 提案 `failed`，`error` =「已取消排隊。」；
- 課例 SOP 的步驟 → 工作 `done`、`result.status = "error"`、`result.message` =「已取消排隊。」；
- 版型讀取 → 範本 `failed`，`error` =「已取消排隊。」；
- SIOP 自我檢核 → 檢核 `failed`，`error` =「已取消排隊。」；
- 學習單的產生 → 這一次的工作列全部結束為 `error`（`message` =「已取消排隊。」），進度 `failed`，學習單可以再按產生；等著這份學習單的備課輪次也以「已取消排隊。」結束。

## 排隊太多：409

每位老師排隊中（`queued`）的工作最多 `AI_MAX_QUEUED_PER_TEACHER`（預設 10）個。再送一個（產生學習單、送備課對話）→ **409**「你排隊中的工作太多了，等前面的完成再送。」，什麼都沒建立（輪次、工作列、佇列項目是同一個交易；SIOP 檢核與版型讀取的項目是之後才排的，排不進去時該列直接 `failed`，訊息同上）。同一個對象（同一輪、同一份學習單）已經在排隊或執行中時，再排一次也是 409「這個工作已在排隊或執行中。」。這是唯一會被拒絕的情況：其他時候只是排隊，不回 429。

## 行為

- 排序：優先級（備課對話的輪次、單區重新產生、逐區修改 0；整份學習單、課例 SOP 的步驟、版型讀取 1；SIOP 自我檢核 2）→ 目前執行中工作少的老師先 → 先來先到。每位老師同時最多執行 `AI_MAX_RUNNING_PER_TEACHER`（預設 2）個，主持人不限；全站同時最多 `AI_MAX_RUNNING_JOBS`（預設 6，每台伺服器）。
- 排隊中的輪次與學習單不會因為等太久被 stale 規則判失敗；只看租約：執行中的工作每 1/3 個 `AI_JOB_LEASE_SECS` 延長租約，伺服器停了、租約過期後，可重跑的工作（上面所有種類）自動重新排隊（最多 `AI_JOB_MAX_ATTEMPTS` 次），其餘與超過次數的標 `failed`，並把對應的列（備課輪次、提案、SOP 工作、範本、檢核都是 `failed` 或錯誤結果，學習單工作列是 `error`，進度 `failed`；訊息都是「伺服器重新啟動，這次沒有完成。請按再試一次。」）一起結束。
- 重跑整份學習單是**從頭重做**（工作列全部設回排隊中、每一步重寫），不是只補沒做完的步驟；唯一會多出東西的情況是「存完新版本、還沒結束工作」之間當機，會留下兩個一樣的版本。
- 優雅關閉：收到 SIGTERM 後不再接新工作，最多等 `AI_SHUTDOWN_GRACE_SECS`（預設 60）秒讓執行中的工作做完，沒做完的立刻讓租約過期，下一次啟動馬上接手。
- `usage_logs`：`ai_job_finished` `{job_id, kind, wait_ms, run_ms, status, attempts}`（不含內容）；額度用完進入冷卻時記一次 `ai_quota_exhausted`。
- 還沒進佇列的背景工作（等 OCR 的版型讀取、等範本的輪次、找教學資源、偵測「要記住這個習慣嗎」）照舊直接執行。

# 首頁

首頁（`/`）的資料與右上角的稱呼。介面規則在 [`DESIGN.md`](../DESIGN.md)「Home」。

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/home` | – | `Home`（側欄的數字與首頁共用同一次讀取，前端在每次換頁與備課清單變動時重讀） |
| PUT | `/api/me/display-name` | `{ display_name: string \| null }` | `{ display_name: string \| null }` |

```ts
interface Home {
  nav: { prep_count: number; run_count: number; reflections_pending: number };
  recent_unit: null | {
    id: number; title: string; updated_at: string;
    done: number;                       // 五個步驟做完幾個
    steps: { key: "core" | "plan" | "record" | "reflect" | "revise"; done: boolean; at: string | null; note: string | null }[];
    next: { key: string; hint: string } | null;   // 第一個還沒做的步驟與一句提示
  };
  other_units_in_progress: number;      // 最近備課以外、開始動過還沒修訂的單元數
  growth: Growth | null;                // 「你多想到了這些」（型別見「教完後修訂單元想法」）；沒有完成的修訂，或最近一次什麼都沒改時是 null
  lookback: { unit_id: number; title: string; started_on: string } | null;   // 回顧
}
```

- `nav`：`prep_count` 是「備課」頁列出的東西數（備課對話、不屬於任何對話的有內容學習單、逐步設計或有七步內容的課例），`run_count` 是已結束的課堂紀錄數，`reflections_pending` 是其中還沒補寫（`review_completed_at` 為 null）的數目。
- `recent_unit`：最近動過的單元。「動過」取單元的 `last_activity_at`、與單元相連的備課對話（`prep_sessions.updated_at`）和初稿檢核（`draft_reviews.created_at`）中最新的一個；`other_units_in_progress` 用同一個時間判斷。五個步驟依資料判斷：`core`（單元想法的「前」版本**按下完成**〔`completed_at`〕，只存草稿不算）、`plan`（有課例、學習單、備課對話或初稿檢核）、`record`（有課堂紀錄，`note` 是「N 個標記」）、`reflect`（補寫完成）、`revise`（單元後修訂：單元有完成的修訂就算做完，`at` 是最近一次完成的時間；`hint` 是「教完後 3–7 天」）。`next` 是第一個沒做的步驟。沒有單元時是 `null`。
- `growth`：老師未刪除的單元中最近完成、而且至少改了一格的修訂（什麼都沒改的修訂跳過，退回更早一次），取其中改動最多的一題（`unit_core::revision::growth_for_teacher`）。前端放在「你多想到了這些」卡片；null 時卡片顯示「等待中」。「看其他改動 →」連到 `/units/:id/core?changes=1&from=home`，該頁讀 `GET /api/units/:id/core/changes?from=home` 時伺服器記 `usage_logs` 的 `home_growth_opened { unit_id, version_id }`（只有從首頁進來才記）。
- `other_units_in_progress`：其他「建立後又動過」且修訂尚未完成的單元數（有完成修訂的單元不算）。
- 首頁的「最近備課」（#566）不再用 `recent_unit` 與 `other_units_in_progress`：改用「我的備課」頁的三個清單（`GET /api/prep-sessions`、`GET /api/worksheets`、`GET /api/stepwise-lessons`，同樣去掉屬於備課對話的學習單），列最新的三份，和 `nav.prep_count` 一致。這兩個欄位仍在回應裡。
- `lookback`：先找台灣日期今天、在往年建立的單元（「那年今天」）；沒有就取 28 天前以上、最接近 91 天前建立的單元；都沒有是 `null`。
- `PUT /api/me/display-name`：去頭尾空白，1–20 字，不含控制字元；空字串或 `null` 清掉（回 `null`）；欄位缺少 → 400。超過 20 個字（以字元計）、含控制字元或 Unicode 格式字元（零寬、雙向控制）→ 400。記一筆 `usage_logs`（`event = display_name_changed`，`payload = {"set": true|false}`，**不記內容**）。
- `GET /api/me` 的 `Teacher` 多 `display_name: string | null`。稱呼只給本人看：不出現在社群的卡片與貼文、研究匯出與 `research.*` 視圖（`research.teachers` 不含它）。
- 完成設定（#313 B，migration `0097_setup_checklist.sql`）：`GET /api/me/setup` → `{dismissed, items: [{id, done}]}`，`id` 依序是
  `about`（稱呼與開始任教學年度都有）、`tags`（至少一個「我的關鍵字」）、`card`（社群開啟時才有：存過一次「我的名片」）、
  `preferences`（P2–P5 都答了）、`habits`（至少一個確認過的學習單設計習慣）；`done` 每次依老師自己的資料判斷。
  `PUT /api/me/setup { dismissed: bool }` →同上：「不用了」記在帳號上（`teachers.setup_dismissed_at`），`false` 讓首頁再顯示；
  狀態有變時記 `setup_checklist_dismissed`（`dismissed`、`done`、`total`，只有數量）。
- 公開名稱（migration `0098_public_names_avatars.sql`，取代 #281 的姓氏）：`Teacher.public_name: string | null`；`PUT /api/me/public-name { public_name }` 設定（`null` 或空白清掉）→ `{ public_name }`，註冊時也可以選填。1–20 個字，只能是文字（字母，加上名字裡的空白、連字號、撇號、間隔號），不能是「一位老師」；不合規則 400。只在用它分享的貼文和名片上給其他老師看到，不進通知、研究視圖與匯出；`usage_logs` 的 `public_name_changed` 只記有沒有設定。原本的 `PUT /api/me/surname` 已移除。
- 大頭貼（同一個 migration）：`Teacher.avatar_preset: string | null`（預設圖案代號：`leaf`、`sun`、`moon`、`star`、`cloud`、`wave`、`mountain`、`book`、`pencil`、`apple`、`flower`、`bird`）、`Teacher.avatar_image: string | null`（上傳的圖的版本，換圖就變）。`PUT /api/me/avatar { preset: string | null }` → `{ avatar }`（選圖案並刪掉上傳的圖；`null` 什麼都不留；沒有這個圖案 400）；`POST /api/me/avatar`（multipart `file`，PNG／JPEG／WebP ≤ 5 MB）→ `{ avatar }`（轉正、裁成 256×256 JPEG、不留 EXIF，清掉圖案；讀不出來 400）；`GET /api/me/avatar` → 自己上傳的 JPEG（`Cache-Control: private, no-cache` 加 ETag；沒有 404）。`avatar` ＝ `{ preset } | { image } | null`。記 `avatar_changed`（`kind`，不記圖）。
- `teachers.display_name`（`TEXT`，可空，`CHECK` 去空白後 1–20 字）與視圖 `research.teacher_usage`（`teacher_id`、`research_id`、`prompt_tokens`、`completion_tokens`、`model_calls`、`active_seconds`）由 migration `0080` 建立；視圖取代舊首頁統計的查詢條件（排除 `pending`、`admin_model_test`，以及 migration `0121` 起的 `material_pictures`），不含稱呼。
- 首頁「社群動態」的「最受歡迎」是所有分享中累計被借用次數最多的三份，不限分享時間；「最新」只列依**分享時間**（`shared_at`）算最近 7 天的分享，最多三份（#651）。
- 舊的 `GET /api/home-stats` 仍在，但網頁不再呼叫；`POST /api/home-stats/worksheet-activity`（接受 UTC 時戳 `{ started_at, ended_at }`，每次最多 30 秒，成功回 `204`，只記有互動的前景學習單工作頁，伺服器按教師與台灣日期合併重疊區間）仍由學習單工作頁使用。

首頁右欄（只在研究開關「社群」開啟時）用社群的三個讀取：`GET /api/community/worksheets?sort=remixed&limit=3`（社群動態的「最受歡迎」；「最新」是 `sort=newest&since_days=7&limit=3`）、`GET /api/community/mine?shared_only=true&sort=remixed&limit=5` 與 `GET /api/community/mine/summary`（我的分享）。社群關閉時前端完全不呼叫。

