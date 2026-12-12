# Manna DLS API 合約（Phase 1）

前後端都以這份為準。所有路徑前綴 `/api`，JSON UTF-8。時間為 RFC 3339 字串。

## 共通

- 驗證：`Authorization: Bearer <token>`（登入取得）。未帶或失效 → `401`。登入權杖 30 天有效，使用中會自動往後延，最長到登入後 180 天（見「安裝成 app 與離線」的「保持登入」）。
- 錯誤格式：`{ "error": { "code": "not_found", "message": "給人看的中文訊息" } }`
  - code 取值：`bad_request`、`unauthorized`、`forbidden`、`not_found`、`conflict`、`internal`
- 權限：教師只能存取自己的單元／課例；`/api/admin/*` 只限 `role = "pi"`（Phase 2.0 起，知識庫管理的端點也開放給 `kb_manager`，見「Phase 2.0：知識庫與詞彙」的「角色與權限」）。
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
interface PlanSuggestion {
  title: string; body: string;
  activity_type: string | null; icap_level: IcapLevel | null;
  citations: string[];             // item_code，至少一個
}
interface PlanSuggestOutput { kb_empty: boolean; suggestions: PlanSuggestion[]; }  // kb_empty=true 時 suggestions 為空，前端顯示「知識庫查無」
```

`/api/core/assist`、`/api/lessons/:id/suggestions`、`/api/units/:id/material-focuses` 每次請求最多呼叫模型兩次：輸出沒通過檢查、模型拒答、輸出讀不懂，或寫到 `max_tokens`（記成 `blocked`，`output` 留下失控的摘錄，見「輸出失控」）時重新產生一次；第 2 次是另一筆 `ai_interactions`（`attempt = 2`，`retry_of` 指向第 1 筆）。逾時與供應商錯誤不重試。每一筆都記 token 用量與自動重試的次數（`usage.transport_retries`，成功與失敗的呼叫都記）。

## 端點

### 公開
| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/health` | – | `{ ok: boolean, db: boolean, commit: string }`（`commit`：映像建置時的 commit，沒有時為 `"unknown"`；見 README「`/api/health` 的 commit」） |
| GET | `/api/config` | – | `{ demo_mode: boolean, ai_enabled: boolean, ai_provider: string, ai_model: string }`（`ai_provider`、`ai_model` 是目前生效的文字模型，見「文字模型設定」） |
| POST | `/api/auth/logout` | – | `{ ok: true }` |
| GET | `/api/auth/config` | – | `{ google: boolean, registration_open: boolean }`（見「Google 登入」） |
| GET | `/api/auth/google/start`、`/api/auth/google/callback` | – | 整頁導向（見「Google 登入」） |
| POST | `/api/auth/google/finish`、`/api/auth/google/register` | 見「Google 登入」 | `{ token, teacher }` 或 `{ needs_registration: true }` |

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
| GET | `/api/units/:id/lessons` | – | `Lesson[]` |
| POST | `/api/units/:id/lessons` | `{ title: string; lesson_date?: string; class_description?: string }` | `Lesson` |
| GET | `/api/lessons/:id` | – | `LessonDetail` |
| POST | `/api/lessons/:id/versions` | `{ objective: string; steps: LessonStep[] }` | `LessonVersion`（每次存檔產生新版本） |
| PUT | `/api/lessons/:id/core-links` | `{ focus_ids: number[] }`（0–3 個，必須屬於同單元） | `{ focus_ids: number[] }` |
| GET | `/api/siop` | – | `Array<{ id: number; internal_id: string; component: string; summary: string }>`（只回已核准） |
| PUT | `/api/lessons/:id/siop` | `{ siop_feature_ids: number[] }` | `{ siop_feature_ids: number[] }` |
| POST | `/api/lessons/:id/suggestions` | `{ request_note?: string }` | `AiResult<PlanSuggestOutput>` |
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

# Phase 1.1：初次使用設定與備課菜單（設計見 [ONBOARDING.md](ONBOARDING.md)）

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

// PlanSuggestion 新增
interface PlanSuggestion { /* 原欄位… */ duration_min: number | null; support_note: string | null; extension_note: string | null; }

// 教材優先：AI 從教材提出的候選學習重點
interface MaterialCandidate { big_idea: string; rationale: string; excerpt: string; }  // excerpt 必須逐字出自教師貼上的教材
interface MaterialFocusesOutput { candidates: MaterialCandidate[]; }  // 3–5 項；教材不足時可為空
interface UnitMaterial { id: number; filename: string; char_count: number; created_at: string; }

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
| GET | `/api/units/:id/materials` | – | `UnitMaterial[]` |
| POST | `/api/units/:id/materials` | `{ text: string; filename?: string }`（手動貼上的教材文字，上限 50,000 字） | `UnitMaterial` |
| DELETE | `/api/units/:id/materials/:mid` | – | `{ ok: true }`（**實際刪除**原文與切塊，規格 4.5） |
| POST | `/api/units/:id/material-focuses` | `{ material_id: number }` | `AiResult<MaterialFocusesOutput>`；檢核：每項 excerpt 必須是教材原文的子字串、big_idea 含中文 |
| POST | `/api/scaffold-events` | 原欄位；`trigger` 可帶 `preference:hardest=differentiation` 這類值 | 同原本 |
| GET | `/api/admin/settings` | – | `{ route_choice_enabled: boolean }` |
| PUT | `/api/admin/settings` | `{ route_choice_enabled: boolean }` | 同上 |

## AI 行為變更（提示詞 v2，舊版保留）

- 所有 AI 呼叫帶入：有效班級特性、（備課建議）我的範例、教師偏好的 `detail`（concise＝每項正文兩句內；medium＝三句內；detailed＝五句內）。
- CoRe 第二層：偏好 `hardest` 含 `goal` 時，思考面向強調選文理由、語言以外的內容目標、與課綱及考點的連結。仍只給面向、不給答案。
- 備課建議：偏好 `hardest` 含 `differentiation` 或 `timing`（第 1 版的「差異化與時間安排」拆成兩項，#282）時，每項建議必須填 `duration_min`、`support_note`、`extension_note`；其他情況可為 null。時間在前端標示「AI 估計，請依班級調整」。
- 教學年資（#287）：AI 呼叫的 `input_snapshot.preferences` 記 `experience_band`（有起始學年度時是四級 `0-3`／`4-7`／`8-15`／`16+`，`experience_from: "start_year"`；還沒補填時沿用舊答案 `0-2`／`3-9`／`10+`，`experience_from: "legacy"`；都沒有時 null）。目前的提示詞沒有依年資改寫內容，這個欄位是之後依年資調整建議時要用的分級。
- 新鷹架：`SC-MATERIAL`（教材優先候選重點，content_design_support）、`SC-PREF`（偏好驅動的預設展開，teacher_control_fading）、`SC-CONTEXT`（Manna 已帶入的資訊，teacher_control_fading）。

---

# Phase 1.2：Teach & Record（課中書籤與課後補寫）

規格 §4.3（課中書籤）、§4.4 表格中的「結束本節課並回顧」（課後補寫）、§3（`lesson_runs`、`record_events`、`record_event_revisions`）、§6.1、§6.4、§7.1。以下為**新增**；未提到的端點維持原樣。

原則：
- 課中不呼叫 AI；不提供錄音、拍照；補寫與「加一句話」旁提示「不要寫學生姓名」。
- 書籤先存裝置端、時間戳在裝置端產生，恢復連線立即同步；伺服器以 `(lesson_run_id, device_event_id)` upsert，重送不會重複；裝置時間原樣保存，另存伺服器收到時間 `received_at`。
- 原始書籤保留；復原、改 👍／⚠、改一句話、刪除、課後補寫都新增一筆 `record_event_revisions`；刪除一律軟刪除。教師端只看到最新狀態（已刪除的不回傳）。
- 沒有書籤、未補寫、全部留白都不阻擋完成（§6.4）。
- 新課堂以資料庫記錄的開始時間加 50 分鐘為截止。讀取或同步時若已到截止時間，會以該時間結束課堂。裝置離線時可用同一截止時間停止記錄，截止前按下的書籤在恢復連線後仍可補送。課後回顧按經過的分秒顯示時間軸與兩類次數。

## 型別

```ts
type Polarity = "good" | "stuck";                       // 有好事 | 有問題
type DeviceType = "phone" | "tablet" | "desktop";
type RecordVia = "console" | "pip" | "remote";          // 課堂紀錄頁 | 子母畫面小視窗 | 手機遙控器
// 學生可觀察行為：聆聽、筆記、回答、提問、解釋、討論、相互追問、共同完成任務、其他（可複選）
type StudentBehavior = "listening" | "note_taking" | "answering" | "asking" | "explaining"
                     | "discussing" | "probing" | "co_completing" | "other";
// 處理方式：重新解釋、補充例子、調整提問、改變活動、調整時間、稍後處理（單選，可不選）
type Handling = "re_explain" | "add_example" | "adjust_questions" | "change_activity" | "adjust_time" | "defer";

interface LessonRun {                 // 一次上課（lesson_runs）
  id: number; lesson_id: number; lesson_title: string; unit_id: number; unit_title: string;
  started_at: string; ended_at: string | null;        // ended_at = null：進行中
  auto_end_at: string | null;                        // 新課堂的 50 分鐘截止時間
  review_completed_at: string | null;                  // 按「完成課後補寫」的時間（可不按）
  good_count: number; stuck_count: number;             // 未刪除的書籤數
}

interface RecordEvent {               // 書籤的最新狀態
  id: number;
  device_event_id: string;            // 裝置端產生的 ID（UUID）
  device_ts: string;                  // 裝置端時間戳，原樣保存
  received_at: string;                // 伺服器第一次收到的時間
  polarity: Polarity; note: string;   // 一句話（可空）
  device_type: DeviceType; via: RecordVia;
  // 課後補寫（全部選填）
  activity_step_id: number | null;    // 活動歸屬：lesson_steps.id（同一課例的教案步驟）
  behaviors: StudentBehavior[]; handling: Handling | null;
  followup_text: string; followup_at: string | null;
  revision_count: number;             // 更正紀錄筆數
}

interface PlanStepRef extends LessonStep { id: number; }   // 帶 id 的教案步驟（給活動歸屬用）

interface RemoteDevice { id: number; device_type: DeviceType; paired_at: string; last_seen_at: string | null; }

interface RunDetail extends LessonRun {
  events: RecordEvent[];              // 不含已刪除；依 device_ts、id 排序
  plan: { lesson_version_id: number; version_no: number; objective: string; steps: PlanStepRef[] } | null;  // 課例最新教案
  remotes: RemoteDevice[];            // 目前有效的手機遙控器
}

// 裝置端操作紀錄（離線佇列）。每個操作帶 op_id（UUID），重送時伺服器依 op_id 判斷已處理過。
type RecordOp =
  | { op_id: string; kind: "create"; device_event_id: string; device_ts: string; polarity: Polarity;
      note?: string; device_type: DeviceType; via?: "console" | "pip" }
  | { op_id: string; kind: "edit"; device_event_id: string; polarity?: Polarity; note?: string; at?: string }
  | { op_id: string; kind: "undo"; device_event_id: string; at?: string }     // 當下復原誤按
  | { op_id: string; kind: "delete"; device_event_id: string; at?: string };  // 刪除誤按（課中或課後）

interface SyncOpResult {
  op_id: string;
  status: "applied" | "duplicate" | "rejected";   // duplicate＝之前已處理過（重送）；rejected＝不合法，裝置端丟棄
  code?: string; message?: string;                // rejected 時的原因
}
interface SyncResponse { results: SyncOpResult[]; events: RecordEvent[]; ended_at: string | null; }

interface Pairing { pairing_id: number; code: string; expires_at: string; }   // code 只回這一次
interface RemoteRun { run_id: number; lesson_title: string; started_at: string; ended_at: string | null; events: RecordEvent[]; }  // events 只含這支遙控器按的書籤
```

## 端點

### 教師（Bearer 登入權杖；只能存取自己課例的上課紀錄，其他人的回 404）

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/runs` | – | `LessonRun[]`（進行中的在前，其餘依開始時間新到舊；最多 100 筆） |
| GET | `/api/lessons/:id/runs` | – | `LessonRun[]`（該課例的所有上課紀錄，新到舊） |
| POST | `/api/lessons/:id/runs` | – | `LessonRun`。「開始本節課」：建立 lesson_runs（記下當時的最新教案版本）。同一課例已有進行中的上課 → 409 |
| GET | `/api/runs/:id` | – | `RunDetail` |
| POST | `/api/runs/:id/end` | – | `LessonRun`。「結束本節課並回顧」：設定 ended_at；重送不改變第一次的結束時間 |
| POST | `/api/runs/:id/events/sync` | `{ ops: RecordOp[] }`（依裝置端發生順序，最多 500 個） | `SyncResponse`。create 以 `(run, device_event_id)` upsert：已存在回 duplicate、不覆蓋原始內容；edit／undo／delete 以 op_id 去重。課程結束後仍可補送下課前按下的書籤，教師仍可更正 |
| PUT | `/api/runs/:id/events/:device_event_id/review` | `{ activity_step_id: number \| null; behaviors: StudentBehavior[]; handling: Handling \| null; followup_text: string }` | `RecordEvent`。課後補寫；內容有變才新增一筆 review 修訂；已刪除的書籤 → 409；步驟必須屬於同一課例 |
| POST | `/api/runs/:id/review/complete` | – | `LessonRun`。「完成課後補寫」：不檢查是否填寫（§6.4）；進行中 → 409 |
| POST | `/api/runs/:id/pairing` | `{}` | `Pairing`。產生手機遙控 QR 配對碼（10 分鐘、單次使用）；同時撤銷這節課還沒用過的舊配對碼；課程已結束 → 409 |
| DELETE | `/api/runs/:id/pairing` | – | `{ ok: true; revoked_pairings: number; revoked_remotes: number }`。撤銷未使用的配對碼與所有已配對的遙控器 |

### 手機遙控器（不需登入）

QR Code 內容為 `<網站>/remote#pair=<code>`：配對碼放在 `#` 之後，不會送到伺服器紀錄或 Referer。

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| POST | `/api/remote/pair` | `{ code: string; device_type: DeviceType }` | `{ token: string; run: RemoteRun }`。配對碼無效、已用過、已過期、已撤銷 → 401（訊息分別說明）；課程已結束 → 409 |
| GET | `/api/remote/run` | Bearer 遙控權杖 | `RemoteRun` |
| POST | `/api/remote/events/sync` | Bearer 遙控權杖；`{ ops: RecordOp[] }` | `SyncResponse`（events 只含這支遙控器的書籤） |

遙控權杖的範圍：
- 只限配對的那一節課；不能呼叫任何教師端點（回 401），教師的登入權杖也不能當遙控權杖。
- 只能 `create`（via 一律記為 `remote`）與 `undo` **自己按的**書籤；`edit`、`delete`、復原別的裝置按的書籤 → 該操作 rejected（code `forbidden`）。
- 課程結束後不能再新增或復原；但為了離線的手機，結束後 12 小時內仍收「結束前按下」的書籤（`device_ts` ≤ 結束時間＋5 分鐘時鐘誤差），其餘 rejected（code `run_ended`）。結束 12 小時後或被撤銷 → 401。

## 工程決定（規格 §7.1）

| 項目 | 決定 |
|---|---|
| 離線書籤：裝置端 ID | UUID v4（`crypto.randomUUID`；非 HTTPS 環境以 `crypto.getRandomValues` 產生）。每個修改操作另有 op_id |
| 重複同步防止 | `record_events` 唯一鍵 `(lesson_run_id, device_event_id)`；修訂以 `(record_event_id, client_op_id)` 唯一。重送只會得到 duplicate |
| 時間戳 | 裝置端產生，伺服器原樣保存；另存 `received_at`（伺服器第一次收到）。排序用裝置時間 |
| 重試 | 按下就先寫進裝置（localStorage，失敗時退回記憶體），立即同步；失敗時在恢復連線（`online` 事件）與 5→10→30→60 秒間隔重試；畫面顯示待同步筆數 |
| 衝突處理 | 依裝置端操作順序套用；同一書籤的後一個修改覆蓋前值，每次都留修訂；已刪除的書籤不能再修改（rejected） |
| 本機清除 | 只有伺服器回覆該操作（applied／duplicate／rejected）後才從裝置刪除；401／404 等錯誤時保留在裝置、停止自動重試並提示。Safari 會清除久未使用網站的暫存：上課畫面提示下課後連線同步，手機與平板另提示「加入主畫面」（見「安裝成 app 與離線」） |
| 開始本節課 | 需要連線（lesson_runs 由伺服器編號）；開始之後的書籤可離線，關掉再打開也在（見「安裝成 app 與離線」） |
| QR 配對 | 配對碼 256 位元隨機、只存 SHA-256；10 分鐘有效；單次使用；重新產生會撤銷舊碼；教師可一鍵撤銷配對碼與已配對的手機 |
| 跨裝置登入 | 手機不登入教師帳號；只拿到這節課的遙控權杖（只存雜湊），看不到其他資料 |
| 「加一句話」自動收起 | 8 秒未動作（前端常數 `NOTE_IDLE_SECONDS`，待主持人定案）；收起時已打的字照樣存；不擋下一次標記 |

## 安裝成 app 與離線

網站可以「加入主畫面」像 app 一樣打開（PWA，不做原生 app；issue #254）。目標只有一個：**上課中網路不穩或斷線時，進行中的那節課打得開、按得下去、按下的紀錄不遺失。** 其他頁面仍需要連線。

### 安裝

- `web/public/manifest.webmanifest`（`display: standalone`、起始頁 `/`、192／512 與 maskable 圖示）；`index.html` 另有 iOS 的 standalone meta 標籤。
- iPhone／iPad：Safari「分享」→「加入主畫面」。Android：Chrome 的安裝提示，或右上角「⋮」→「加到主畫面」。
- 手機與平板上、還沒裝成 app 時，上課畫面和班級的「開始上課」附近有一行提示，可按「不用提示」永久收起（只記在該瀏覽器）。
- iOS 主畫面 app 的儲存空間和 Safari 分開：**第一次從主畫面打開要再登入一次**，Safari 裡尚未上傳的書籤也不會帶過去。

### Service worker（`web/src/pwa/`）

手寫的 `sw.js`；`vitePlugin.ts` 在建置時把這一版的檔案清單與版本號寫在它前面（清單裡的 `public/` 檔案少任何一個，建置就失敗）。開發伺服器（`pnpm dev`）不註冊。

| 請求 | 做法 |
|---|---|
| 換頁（navigate） | 先走網路；失敗、伺服器回 5xx 或超過 4 秒就用這一版存下的 `index.html` |
| 這一版的 `index.html`、JS、CSS、manifest、圖示 | 安裝時一次存好（任何一個抓不到就整個不安裝） |
| 其他 `/assets/*`（字型） | 用到時才存，之後先用存下的；最多 300 個 |
| `/api/*`、研究儀表板的頁面（`/dashboard`） | **不經手、不快取**。儀表板的 JS／CSS 在 `/assets/` 下，和其他程式檔一樣經過 worker 並存下（只有程式，沒有資料） |

更新：部署後，下一次打開（或回到畫面時檢查到）就安裝新版並立即接手；前一版的檔案多留一輪（還開著的舊頁面可能還要用），更早的清掉。`/`、`/index.html`、`/sw.js`、`/manifest.webmanifest` 由 API 回 `Cache-Control: no-cache`，瀏覽器與代理每次都會回來確認，主機 nginx 不需要另外設定。

撤除：只把 `sw.js` 拿掉沒有用（404 時瀏覽器會留著舊的 worker）。所以前端建置裡沒有 `sw.js` 時，API 在 `/sw.js` 回一支內建的自毀 worker（`api/src/retire_sw.js`）：刪掉 `manna-*` 快取、取消註冊、重新載入頁面；尚未上傳的書籤在 localStorage，不受影響。連 `index.html` 都沒有（部署壞掉）時照樣回 404，已安裝的 app 保留存下的畫面。退回步驟見 README「部署」。

### 存在裝置上的資料

都在該瀏覽器的 localStorage，不分裝置型號、伺服器不認裝置：

| 內容 | 什麼時候清掉 |
|---|---|
| 登入權杖、帳號基本資料（研究編號、角色、學程別） | 登出或登入失效 |
| 進行中那節課的畫面資料（課名、班級、書籤；不含教案與已配對的手機）；最多最近兩節 | 下課、登出或登入失效、被較新的兩節擠掉，或儲存空間不夠寫書籤時 |
| 尚未上傳的書籤（離線佇列） | 只有伺服器回覆之後（登出也保留） |

- 開 app 時伺服器 4 秒內沒回應或連不上，就先用裝置上的帳號資料進入，之後每 30 秒和恢復連線時再問一次伺服器；伺服器回 401 才登出。
- 主畫面 app 重新打開會停在首頁：連不上伺服器或在已安裝的 app 裡，頁面上方出現「上課中：…／回到課堂」。
- 上課畫面連不上伺服器時用裝置上的資料打開並註明；新按的書籤照常進佇列。
- 留在裝置上的書籤，打開 Manna 的任何頁面都會上傳（開啟、恢復連線、回到畫面時，以及每 30 秒）；伺服器拒絕的操作留給該節課的上課畫面說明。回 4xx 的課（別的帳號的、已刪除的；401、408、429 除外）和被拒絕的操作，這次開著 app 期間不再重送。

限制：

- **開始本節課需要連線。** 斷網前沒開始的課，離線時無法開始。
- **app 關著的時候不會上傳**（iOS 沒有背景同步）。下課後要連上網路、打開 Manna。
- 上傳前清除瀏覽器資料、刪除主畫面圖示（iOS 會一起刪掉它的資料）或使用私密瀏覽，尚未上傳的書籤會遺失。

### 保持登入

登入權杖原本固定 30 天到期。現在使用中的權杖，距上次延長超過 24 小時就把到期時間改成「現在起 30 天」，但**最長到登入後 180 天**（`LEAST(現在 + 30 天, 登入時間 + 180 天)`；沒有資料表變動）：

- 連續 30 天完全沒用 → 到期，要重新登入。一直在用的，登入後第 180 天也要重新登入。
- 已到期或已登出的權杖不會復活。
- 續期的條件是「帳號沒被停用」（issue #267 之前是「帳號還有沒撤銷的邀請碼」）。停用的帳號每個請求都是 401，主持人停用帳號或解除 Google 綁定時，這個帳號所有權杖一併撤銷（見「帳號與角色」）。
- 研究儀表板要求「最近登入」的規則看的是登入時間，不受影響。

**讓一位老師的所有裝置立刻登出**：主持人在後台「停用」這個帳號（之後可以恢復），或解除它的 Google 綁定。只想登出、不想停用時，對資料庫執行：

```sql
UPDATE sessions SET revoked_at = now()
 WHERE revoked_at IS NULL
   AND teacher_id = (SELECT id FROM teachers WHERE research_id = '研究編號');
```

下一個請求就是 401。手機遙控器用的是另一種只限一節課的權杖，不在此列。

## 鷹架

| code | 名稱 | 類別 |
|---|---|---|
| `SC-RECORD` | 課中書籤與課後補寫 | low_burden_evidence |

前端記錄：課堂紀錄頁顯示（show）、第一次按書籤（use）、打開 QR 遙控或子母畫面（expand，trigger `qr`／`pip`）、課後補寫頁顯示（show，trigger `review`）、儲存補寫（use，trigger `review`）。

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

interface ClassProfileDefault {
  class_profile: string;
  source: Exclude<ClassProfileSource, "teacher">;
  source_unit: { id: number; title: string } | null;   // 只有 previous_unit 時有值
}
```

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/units/class-profile-default` | – | `ClassProfileDefault`：現在建立新單元、不帶 `class_profile` 時會用的班級特性與來源。建立表單用它顯示可修改的預填內容，例如「沿用上一個單元『L3 倒裝句』的班級特性，可修改」 |
| POST | `/api/units` | 同原本 | `Unit`。依上方規則決定預設；來源記在 `units.class_profile_source`，沿用的單元記在 `units.class_profile_source_unit_id`，供研究追溯 |

前端：教師沒有修改預填內容時不帶 `class_profile`（由後端套用預設並記錄來源）；修改過才帶上修改後的文字（記為 `teacher`）。

## 課例頁首屏與收合（R1）

課例頁首屏只有「今天要教什麼？」（教案的 `objective`）與正下方的「開始本節課」。CoRe 連結、教學步驟（含時間與差異化欄位）、上課紀錄、本課背景、SIOP 提示、其他老師怎麼教都收合，標題帶數量（例如「教學步驟（3）」「連結的 CoRe 重點（2）」）；課例已有步驟時「教學步驟」預設展開。沒有新增端點。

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

- 「開始本節課」：教案有未儲存的修改時，先 `POST /api/lessons/:id/versions` 存成新版本，再 `POST /api/lessons/:id/runs`（上課紀錄因此記到正確的教案版本）；存檔失敗就不開始，並顯示原因。本課背景有未儲存的修改時一併先 `PUT /api/lessons/:id`。
- 「完成課後補寫」：有改過但沒按「儲存這張書籤」的書籤，先逐張 `PUT …/review`，全部成功才 `POST /api/runs/:id/review/complete`；任何一張失敗就不完成。
- 課例頁與課後補寫頁有未儲存的內容時，站內換頁先在頁面上確認（儲存後離開／留在這頁／不儲存，直接離開），關閉或重新整理分頁由瀏覽器提醒（`beforeunload`）。
- 仍是教師按鈕觸發的存檔，「每次存檔產生新版本」不變；沒有改動時不會多存一個版本。

---

# Phase 1.4：班級與備課庫

以下為**新增或變更**；未提到的端點維持原樣。Migration `0006_classes.sql`。

## 模型

```
教師 ─┬─ 備課庫：單元設計（單元 ＋ 單元前 CoRe ＋ 課例與教案）   一份設計，可給多個班級用
      └─ 班級（高一 3 班、高一 7 班…）
            └─ 取用（class_units）：班級 ↔ 單元，多對多、班級內有順序、可附「這班的備註」
                  └─ 上課紀錄（lesson_runs.class_id）：同一個課例在 A 班、B 班各有各的紀錄、書籤與補寫
```

- **備課庫**是教師自己已經準備好的範本集合。單元設計只有一份：在 A 班修改教案，B 班看到的是同一份（不做各班分支；各班差異先用「這班的備註」記下）。
- **班級**只有名稱、年級、學校類型、課程名稱、班級特性、學年度與學期。**不存任何學生資料。** 班級只封存、不刪除。
- **取用**：班級從備課庫取用單元。從班級移除單元是軟移除（`class_units.removed_at`），單元設計留在備課庫、在該班上過的紀錄也保留；重新加入會新增一筆取用紀錄。
- **上課紀錄屬於班級**：`lesson_runs.class_id`。同一個課例、同一個班級同時只能有一節進行中的課；不同班級可以同時進行。
- 「不同的課」指同一科目的不同單元（L1、L2…）。教選修等其他課程的教師，可在班級填選填的課程名稱（`course_label`）。

## 型別

```ts
interface UnitClassRef { id: number; name: string; course_label: string; class_profile: string; note: string; }  // note＝這個取用的「這班的備註」

// Unit 新增（GET /api/units 即備課庫清單）
interface Unit { /* 原欄位… */ classes: UnitClassRef[]; }   // 取用這個單元、未封存的班級，依教師的班級順序

// Unit 再新增（首頁的「單元想法」）
interface Unit {
  /* 原欄位… */
  core_filled: number;       // 0–8：最新的單元前版本裡，第一個學習重點（依 position、id，不含已移除）有寫內容的題數。
                             // 同單元頁的算法：status = "filled" 且不是只有空白；「目前沒有想法」不算。
  last_activity_at: string;  // 這個單元最近一次動到的時間：建立單元、CoRe 回答、課例（建立、教案存檔、七步存檔、
                             // 課例的學習單、上課）。已刪除的課例與學習單、已移除學習重點裡的回答不算；
                             // 只改學習重點（名稱、順序、新增、移除）或按單元想法的「完成」也不算。
}

type ClassProfileOrigin = "teacher" | "preference" | "migration" | "none";
// teacher＝建立時教師填的；preference＝第一個班級沿用偏好 P6；migration＝0006 由舊單元帶入；none＝空白

type ClassNextAction =
  | { kind: "resume_run"; run_id: number; lesson_id: number; lesson_title: string; unit_id: number; unit_title: string }  // 這班有進行中的課
  | { kind: "start_lesson"; lesson_id: number; lesson_title: string; unit_id: number; unit_title: string }  // 依單元順序，這班第一個還沒上過的課例
  | { kind: "plan_unit"; unit_id: number; unit_title: string }   // 下一個單元還沒有課例
  | { kind: "add_unit" };                                         // 班級還沒有單元

interface SchoolClass {
  id: number; name: string;                 // 例：「高一 3 班」
  grade: string;                            // 例：「高一」（可空）
  school_track: SchoolTrack;                // 預設教師的學校類型
  course_label: string;                     // 選填，例：「英文閱讀選修」
  class_profile: string;                    // 班級特性（不含學生個資，上限同 P6：2,000 字）
  class_profile_source: ClassProfileOrigin;
  school_year: string; term: string;        // 選填，例：「115」「上學期」
  position: number; created_at: string;
  archived_at: string | null;               // 封存時間；null＝使用中
  unit_count: number;                       // 目前取用的單元數
  next_action: ClassNextAction | null;      // null＝取用的單元都上完了
}

interface ClassUnit {                       // 一個班級取用的一個單元
  unit: Unit;
  position: number; note: string; assigned_at: string;
  lessons_total: number;
  lessons_taught: number;                   // 在這個班級至少上過一次的課例數
  last_run_at: string | null;               // 這個班級最近一次上這個單元的時間
  next_lesson: { id: number; title: string } | null;   // 這個班級還沒上過的第一個課例
}
interface ClassDetail extends SchoolClass { units: ClassUnit[]; }   // 依班級內順序

// LessonRun（與 RunDetail）新增
interface LessonRun { /* 原欄位… */ class_id: number | null; class_name: string | null; }   // null＝沒有班級的上課紀錄

// LessonDetail 新增
type ClassProfileSourceUsed = "class" | "unit" | "none";
interface LessonDetail { /* 原欄位… */ class_profile_source: ClassProfileSourceUsed; }   // effective_class_profile 取自哪裡
```

## 端點

教師只能存取自己的班級；別人的班級一律 404（包含把它當成 `class_id` 帶入其他端點）。

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/classes` | query：`include_archived?=true` | `SchoolClass[]`。依教師排的順序；預設不含已封存，帶 `include_archived=true` 時封存的排在最後 |
| POST | `/api/classes` | `{ name: string; grade?; school_track?; course_label?; class_profile?; school_year?; term? }` | `SchoolClass`。`name` 必填（60 字內）。未帶 `school_track` 用教師的學校類型。未帶 `class_profile`：教師的**第一個班級**沿用偏好 P6（`preference`），之後的班級為空白（`none`）；有帶（含空字串）以請求為準（`teacher`） |
| GET | `/api/classes/:id` | – | `ClassDetail`（已封存的也可以讀） |
| PUT | `/api/classes/:id` | `{ name?; grade?; school_track?; course_label?; class_profile?; school_year?; term? }` | `SchoolClass`。只改有帶的欄位；變更的欄位名稱寫入 usage_logs（event=`class_updated`） |
| POST | `/api/classes/:id/archive` | – | `SchoolClass`。封存：不出現在清單與單元的 `classes`，資料與上課紀錄都保留；重送不改變第一次的封存時間。**沒有刪除班級的端點** |
| POST | `/api/classes/:id/unarchive` | – | `SchoolClass` |
| PUT | `/api/classes/order` | `{ class_ids: number[] }` | `SchoolClass[]`（未封存）。列出的班級依序排在最前，沒列出的維持原相對順序排在後面 |
| POST | `/api/classes/:id/units` | `{ unit_id: number; note?: string }` | `ClassDetail`。「從備課庫加入單元」：排在班級最後。已取用則不重複新增（有帶 `note` 時更新備註）。班級已封存 → 409 |
| PUT | `/api/classes/:id/units/:unit_id` | `{ note: string }`（500 字內） | `ClassDetail`。這班的備註，例：「這班用基礎版」。未取用 → 404 |
| DELETE | `/api/classes/:id/units/:unit_id` | – | `ClassDetail`。從這個班級移除（軟移除）；單元留在備課庫，這班上過的紀錄保留。未取用時不做事 |
| PUT | `/api/classes/:id/units/order` | `{ unit_ids: number[] }` | `ClassDetail`。同班級排序規則；含未取用的單元 → 404 |
| GET | `/api/units` | – | `Unit[]`（含 `classes`）＝備課庫清單 |
| POST | `/api/units` | 原欄位＋`class_id?: number` | `Unit`。帶 `class_id` 時：單元建在備課庫，同時由該班級取用（一步完成）；班級已封存 → 409。**教師只要有任何班級**，未帶 `class_profile` 時單元的 `class_profile` 就留空（來源 `none`）：班級特性在班級上，不再沿用上一個單元（R3 的沿用只適用於還沒有班級的教師） |
| GET | `/api/units/class-profile-default` | – | 教師有任何班級時一律回 `{ class_profile: "", source: "none", source_unit: null }` |
| POST | `/api/lessons/:id/runs` | `{ class_id?: number \| null }`（可不帶請求內容） | `LessonRun`。班級的決定見下方。同一課例在同一班級已有進行中的課 → 409 |
| GET | `/api/runs` | query：`class_id?` | `LessonRun[]`。帶 `class_id` 只回該班級的上課紀錄 |
| GET | `/api/lessons/:id/runs` | query：`class_id?` | 同上（該課例） |
| GET／PUT | `/api/lessons/:id` | query：`class_id?` | `LessonDetail`。`effective_class_profile` 與 `class_profile_source` 依下方優先順序計算 |
| POST | `/api/lessons/:id/suggestions` | `{ request_note?; class_id?: number }` | 同原本 |
| POST | `/api/core/assist` | 原欄位＋`class_id?: number` | 同原本 |
| POST | `/api/units/:id/material-focuses` | `{ material_id; class_id?: number }` | 同原本 |

### 開始本節課時的班級

`POST /api/lessons/:id/runs`：

1. 有帶 `class_id`：必須是自己的班級（否則 404）、未封存、且有取用這個課例的單元（否則 409）。
2. 沒帶（或 null）：看取用這個單元、未封存的班級數——
   - **0 個**：建立沒有班級的上課紀錄（`class_id = null`）。不阻擋。
   - **1 個**：預設就是那個班級。
   - **多個**：409（訊息請教師選擇是哪一班），由前端先讓教師選好再帶 `class_id`。

### AI 帶入的班級特性

有帶 `class_id`（在班級情境中工作）時，班級特性的優先順序：

**班級的班級特性 ＞ 單元的 `class_profile`（舊資料）**

沒帶 `class_id` 時只用單元的 `class_profile`。課例的班級描述（覆寫）與偏好 P6 教師已經看不到、也改不了，AI 不再讀取（存的值保留）。偏好 P6 另外只作為教師第一個班級的預設內容。

`AiResult.context` 的班級特性項目標示實際用的是哪一段：

| 情境 | label |
|---|---|
| 沒帶 `class_id` | `班級特性` |
| 用班級的班級特性 | `班級特性（高一 3 班）`（班級名稱） |
| 用單元的舊設定 | `班級特性（單元設定）` |

每筆 AI 互動的輸入快照（`ai_interactions.input_snapshot`）多一個 `class_context: { class_id: number | null, class_profile_source }`。其餘紀錄（`ai_interactions`、`teacher_decisions`、`scaffold_events`、`usage_logs`）不變。

## 舊資料搬遷（`0006_classes.sql`）

對每一位**已經有單元**的教師：

1. 建立一個預設班級「我的班級」：學校類型取教師的；班級特性取該教師**最近建立、未刪除、班級特性不是空白**的單元的 `class_profile`（來源 `migration`；都沒有則空白）。
2. 該教師所有未刪除的單元都由「我的班級」取用，依建立時間由舊到新排序。
3. 既有的上課紀錄（`lesson_runs`）都掛到「我的班級」。

沒有單元的教師不會有預設班級；第一次進工作檯時會被邀請建立第一個班級（可略過，預填偏好 P6）。單元原本的 `class_profile` 原樣保留。

## usage_logs 新事件

`class_created`（`{class_id, class_profile_source}`）、`class_updated`（`{class_id, fields}`）、`class_archived`、`class_unarchived`、`class_unit_assigned`、`class_unit_removed`（`{class_id, unit_id}`）。

## 前端

改版第 1 步（`docs/DESIGN_OVERHAUL.md`）之後的畫面；**API 沒有變動**，只是用法不同：

- **班級（首頁）** `/`：最上面只有一件事，「接下來」那一班的下一節與「開始上課」。沒有課表，所以挑選順序是：有課正在上的班級（`next_action.kind = resume_run`）→ `GET /api/runs` 裡最近上過課、且有下一節可上的班級 → 第一個有下一節的班級 → 第一個有單元待備課的班級。下面是「我的班級」（一班一列）與「上完還沒補寫」（`GET /api/runs` 中已結束、`review_completed_at` 為 null 的課）。沒有班級時邀請建立第一個班級（可略過）。
- **班級頁** `/classes/:id`：這班的下一節與「開始上課」、這班的單元（順序、進度、這班的備註；排序與移出收在「更多」）、上課紀錄（`GET /api/runs?class_id=`，補寫／回顧）、班級特性、班級資料與封存。
- **備課庫** `/library`（`/plan` 亦同）：單元一列一個（課例數、單元想法寫到哪、哪些班在用）、「新增單元」、「加到班級」。
- **單元頁** `/units/:id`：課例清單（哪些班上過，取自 `GET /api/runs`）與旁欄「單元想法」（CoRe）。`core_status = "none"` 的單元不會呼叫 `GET /api/units/:id/core`（那個端點第一次呼叫會建立空白版本），旁欄只顯示空白題目。
- **班級是情境，不是欄位**：從班級進入單元或課例時，那一班就是這次的班級，只在麵包屑出現一次，頁面上沒有切換班級的欄位；存在瀏覽器的 sessionStorage（`manna.currentClass`）。從備課庫進入時清除；單元只有一個班級取用時自動視為該班。帶 `class_id` 的呼叫（課例、建議、CoRe 協助、教材候選）都用這個班級。
- **班級只問一次**：從首頁或班級頁按「開始上課」直接帶該班的 `class_id`。只有從備課庫進到課例、而單元有多個班級取用時，按「開始上課」才跳出「這節課在哪一班上？」對話框（預設選這節課正在上的班，其次是還沒上過這一節的班）。單元沒有班級取用時照舊建立沒有班級的上課紀錄。伺服器不接受「多個班級取用卻不指定班級」（409），所以對話框沒有「不記在任何班級」的選項。
- **上課紀錄** `/record`：所有上課紀錄依班級分組（含沒有班級的），只供補寫與回顧；不再從這裡開始上課。上課畫面與課後補寫頁顯示班級。
- 已移除的頁面（`/reflect`、`/share`、`/profile`、`/community`）一律導回首頁；`/worksheets`（清單）轉到 `/prep`「我的作品」。

---

# Phase 2.0：知識庫與詞彙

以下為**新增或變更**；未提到的端點維持原樣。Migration `0007_knowledge_base.sql`。背景與擷取品質見 [`LLM_VALIDATION.md`](LLM_VALIDATION.md) §3、§8。

## 重點

- **課綱條目是真的了**：`knowledge_items` 的課綱條目帶官方代碼、學習表現／學習內容、類別、學習階段、科目、`*`／`◎` 標記，以及來源文件、版本、頁碼、來源 PDF 的 SHA-256 與匯入批次。
- **條文一律由資料庫帶出**。模型只能引用代碼；顯示給教師的條文、來源、版本、頁碼都用 `GET /api/knowledge/curriculum/by-code` 查。查不到的代碼列在 `not_found`，前端必須標示「尚未完成課綱連結」，不得補寫條文（規格 §2.1 第 9 點）。
- **詞彙級別一律查表**。`POST /api/vocabulary/analyze` 是純規則比對，不呼叫模型。
- **只停用、不刪除**：內容有變的列成為新版本，舊版本設 `retired_at`。重複匯入同一份檔案不會產生任何變動。
- 課綱與詞彙表的**資料不在 repo 內**（授權未確認）；資料表一開始是空的，由知識庫管理頁匯入。測試一律用合成的假資料。

## 角色與權限

新角色 `kb_manager`（介面顯示「知識庫管理員」）：在同一個網站內管理知識庫，沒有主持人的其他權限。主持人在後台「帳號與角色」把已經註冊的帳號改成這個角色（或改回來），對方不必重新登入（見文末「帳號與角色」）。

| 能力（capability） | 內容 | `pi` | `kb_manager` | `teacher`／`ra`／`rater`／`engineer` |
|---|---|---|---|---|
| `administer` | 帳號與角色（含 Google 綁定與停用）、提示詞版本、平台設定、教師備課經驗匯入（碰到身分、研究資料或 AI 行為的都算） | ✓ | ✗（403） | ✗（403） |
| `manage_knowledge` | 課綱條目與詞彙表的匯入、預覽、停用示範條目、現況、查看條目 | ✓ | ✓ | ✗（403） |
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
| GET | `/api/knowledge/curriculum/by-code` | query：`codes`（逗號分隔，最多 50 個）、`track?`（預設教師的學校類型；`all` 表示不限） | `{ track; items: KnowledgeItem[]; not_found: string[] }` |
| POST | `/api/vocabulary/analyze` | `{ text: string; target_level?: 1–6（預設 4）; phrases?: string[]; list_version?: string }` | `VocabularyAnalysis`（見下）；尚未匯入詞彙表 → `409` |

**課綱檢索**（`api/src/retrieval.rs`）

- 範圍：教師的學校類型＋`both`；只取未停用條目的最新版本；只取有官方代碼的課綱條目（內建的 `DEMO-CUR-*` 示範條目自稱「不是課綱原文」，不會出現在這兩個端點）。
- 預設只找**高中（第五學習階段）、英語相關科目**（`英語文`、外語群的 `英語`、`職場`）。知識庫收了全部 1,352 條，其中普高領綱含國小、國中階段 254 條，外語群含日語、商業概論、數位科技等 508 條；這些要用 `stage`、`subject` 明確指定，或用代碼直接查。教案建議（`POST /api/lessons/:id/suggestions`）檢索時套用同一個預設範圍。
- 排序沿用 Phase 1：英文詞（小寫、去停用詞、簡單複數還原）加中文二字組，分數＝命中的不同 token 數＋標題命中數；同分依代碼。沒有可用關鍵字時依代碼順序列出（`ranked: false`）。
- **依代碼查**：`item_code`（唯一）一定查得到；官方代碼（`3-Ⅴ-7` 或 `3-V-7` 皆可，`*`、`◎`、空白忽略）在 `track` 範圍內比對，因為三份領綱的官方代碼彼此重複。只做完全比對，沒有模糊比對。

**詞彙級別分析**（`api/src/vocabulary.rs`，移植自 `research/sop-validation/vocab/analyze.py`）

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
  multiword: Listed[];      // 連字號詞、複合詞、呼叫端提供的片語（occurrences 有 kind 與 component_levels）
  appendix_words: Listed[]; // 附錄詞彙：數字、星期、月份、國名…（occurrences 有 category）
  limits: string[];         // 給教師看的資料限制
  disclaimer: string;       // 「不是大考中心的官方評定…」
}
interface Listed { word: string; count: number; occurrences: { line: number; col: number; /* … */ }[] }  // 最多列 20 處
```

- 詞形還原只靠規則：原形比對 → 不規則變化表 → 詞尾規則（-s/-es/-ies、-ed、-ing、重複子音、-er/-est、所有格、縮寫）。`line`、`col` 從 1 起算，`col` 以字元計。
- 顯示比例時**必須同時顯示分母與未計入的數量**（規格 §9.6）；`basis` 與四個另列清單就是為此。
- 文字上限 100,000 字元；`phrases` 最多 200 個。**不儲存文字**，`usage_logs` 只記數量（`vocabulary_analyzed`）。
- 已知限制（回應的 `limits` 也會帶）：不判斷詞性與詞義（`broke`、`learned` 取較低級並標示）；詞彙表沒有片語，除非由 `phrases` 提供否則偵測不到；句首大寫的未收錄詞無法判定是不是專有名詞；英式拼法與不在表內的不規則變化會落入未收錄；未收錄詞不計入任何一級，只看比例會低估難度；還原正確率尚未以人工標註語料量測。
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
| `vocabulary_analyzed` | `{ wordlist_version, target_level, counted_tokens, above_target, unknown }`（不含文字） |

## 前端

- **知識庫管理** `/knowledge`：只有 `pi` 與 `kb_manager` 在頂端列看得到入口。其他角色直接開這個網址會看到「這個頁面只開放給計畫主持人與知識庫管理員」，頁面不會呼叫任何管理端點（呼叫了也是 403）。內容：目前內容（各學校類型的課綱條目數、詞彙表各級詞條數、示範條目與「停用示範條目」、最近的匯入與檔案 SHA-256）、匯入課綱條目、匯入詞彙表（選檔 →「預覽」→「確認匯入」；一次只有一個匯入在等確認）、查看條目與查看詞彙表（只能看，可篩選，一次 20 筆）。
- **後台管理** `/admin`（只有 `pi`）：邀請碼的角色多「知識庫管理員」、學校類型多「綜高」（邀請碼後來在 issue #267 移除）；知識庫匯入移到知識庫管理頁，其餘不變。
- 初次使用的備課偏好問卷不會擋在知識庫管理頁前面。
- 教師端目前還沒有課綱查詢與詞彙分析的畫面；API 用法已在 `web/src/api/client.ts`（`searchCurriculum`、`curriculumByCode`、`analyzeVocabulary`），等課例 SOP 與學習單產生器接上。

## 尚未有的資料

- **學測、統測歷屆考題：完全沒有。** 規格 §9.6 的「歷屆考題能力對應度」無資料可做。
- 各來源文件的**官方原始連結**：交付的 PDF 沒有附網址，系統目前只能顯示文件名稱、版本與頁碼，不由工程端或模型填寫網址。
- 技高、綜高兩份語文領綱的發布日期（PDF 內未標示）與詞彙表的使用授權，待計畫確認。
# Phase 2.1：課例 SOP（七步備課；改版第 2 步）

以下為**新增或變更**；未提到的端點維持原樣。Migration `0008_lesson_sop.sql`。依據：《學習單產生器：教師選項與 SOP 整合規格》§1–§3、§8、§9.5，`docs/DESIGN_OVERHAUL.md` 方向 A，`docs/LLM_VALIDATION.md`。

## 與既有教案的關係

- **既有教案（`lesson_versions`：`objective` ＋ `lesson_steps`）不變**，仍是「今天要教什麼？」與教學步驟，也仍是上課與課後補寫使用的教案（`lesson_runs.lesson_version_id`、書籤的活動歸屬）。舊課例不需要任何 SOP 內容就能開啟、編輯、開始上課。
- **課例 SOP 是另一份、獨立版本化的文件**（`lesson_sop_versions`）。沒有任何欄位必填；沒有 SOP 內容的課例 `GET …/sop` 回傳空白文件。
- **舊的單一目標不自動改寫成 SOP 目標**：舊欄位沒有區分內容目標與語言目標，規格 §2.1(7)、§9.5 也不允許自動寫入。`GET …/sop` 會把最新教案的 `objective` 放在 `today_objective`；第 3 步把它顯示成「你在『今天要教什麼？』寫的」，由教師一鍵放進內容目標或語言目標（來源記為 `teacher`）。AI 推薦目標時也會把它當作教師已寫的內容帶入。
- 開始上課時另外記下當時的 SOP 版本（`lesson_runs.lesson_sop_version_id`，可為 null），供研究追溯。

## 模型

```ts
type SopOrigin = "teacher" | "ai_adopted" | "ai_edited";
type InfoFunction = "discover" | "organize" | "analyze" | "compare" | "create";   // 發現／整理／分析／比較／創造資訊
type ExitKind = "formative" | "reflection" | "questions";                         // 形成性評量／學生反思／蒐集問題

interface SopParagraph { id: string; no: number; text: string }   // id 例如 "p3"：同一段文字在教材改版後沿用原 id
interface SopMaterial {
  id: number; version_no: number; title: string; source_note: string; text: string;
  paragraphs: SopParagraph[]; word_count: number; created_at: string;
}

interface SopFeature { id: string; feature: string; evidence: string; explanation: string }
interface SopParagraphAnalysis {
  paragraph_id: string; function: string; summary: string; features: SopFeature[]; origin: SopOrigin;
}
interface SopLanguageFocus { id: string; kind: string; item: string; paragraph_id: string | null; evidence: string; note: string }
interface SopAnalysis {
  text_type: string; main_idea: string; structure: string; overall_origin: SopOrigin;
  language_focus: SopLanguageFocus[]; paragraphs: SopParagraphAnalysis[];
}

interface SopCurriculumLink {
  item_code: string; why: string;     // item_code 是知識庫的唯一代碼（例如 108-G-3-V-7）
  // 以下一律由伺服器依 item_code 從 knowledge_items 帶出（Phase 2.0 的精確代碼查詢）；用戶端送來的值會被忽略
  official_code: string;              // 來源上印的代碼（例如 3-Ⅴ-7），畫面顯示這個
  title: string; text: string; category: string; source_doc: string; source_version: string; source_page: string;
}
interface SopObjective {
  id: string; type: "content" | "language"; text: string; student_facing_en: string; reason: string;
  paragraph_ids: string[]; links: SopCurriculumLink[];
  link_status: "linked" | "unlinked";      // 由伺服器依 links 是否為空決定
  origin: SopOrigin;
}

interface SopParagraphGoal { paragraph_id: string; objective_ids: string[]; note: string }       // 第 4 步
interface SopScaffolds { verbal: string; instructional: string; procedural: string }              // 語言／教學／程序鷹架
interface SopTask { id: string; function: InfoFunction | null; text: string; scaffolds: SopScaffolds; origin: SopOrigin }
interface SopTaskBlock { id: string; paragraph_ids: string[]; tasks: SopTask[] }                  // 一段或合併數段
interface SopWarmup {
  background: Array<{ id: string; text: string; scaffolds: SopScaffolds; origin: SopOrigin }>;    // 喚醒背景知識
  vocabulary: Array<{ id: string; word: string; note: string; origin: SopOrigin }>;               // 關鍵字彙
}
interface SopExitTicket { items: Array<{ id: string; kind: ExitKind; text: string; origin: SopOrigin }> }

interface SopContent {
  analysis: SopAnalysis; objectives: SopObjective[]; paragraph_goals: SopParagraphGoal[];
  task_blocks: SopTaskBlock[]; warmup: SopWarmup; exit_ticket: SopExitTicket;
}

interface SopState {
  lesson_id: number;
  version_no: number | null;         // null：還沒有任何 SOP 版本
  versions_count: number;
  saved_at: string | null;
  material: SopMaterial | null;
  content: SopContent;               // 沒有版本時是空白文件
  today_objective: string;           // 最新教案的 objective（見上）
  jobs: { analysis: SopJob | null; objectives: SopJob | null };   // 各自最新一次的 AI 工作
}
```

所有欄位都可留白或省略（省略＝空字串／空陣列）。`id` 由用戶端產生（文件內唯一即可，≤ 40 字元）。指到已不存在段落的 `paragraph_id` 會被保留（教師改教材不會默默刪掉分析或任務），前端標示為「原段落已變更」。

## 教材與段落

- 教材目前只收貼上的文字（≤ 50,000 字）。**段落由程式切分**（貼上的文字與上傳的 TXT 同一套規則）：
  1. 有空行時以空行分段（段內換行視為空白）。
  2. 沒有空行時，**預設每一行一段**；但文字看起來是「一行一行折斷」的（從 PDF 或 e-mail 複製的）時，改用 PDF 的分段規則接回段落（`lesson_text::wrap`）：行尾連字號斷字接回（`experi-` ＋ `ment` → `experiment`，下一行要以小寫字母開頭）；一行以句末標點（`. ? ! " ” ’ 。？！」』…`）結尾、而且明顯短於最長行（< 80%）就結束一段；單獨一行的短標題（≤ 12 字、不以句末標點結尾、< 最長行的 60%）自成一段；中文行與行之間不補空格（中文字寬算 2）。
  3. 「看起來是折斷的」要同時符合（寧可不接，有疑問就每行一段）：至少 5 行；最長一行寬 ≥ 40（中文字算 2）；清單項目（`1.`、`-`、`•`、`(a)`）少於 40% 的行；至少 3 行、且至少 40% 的行**沒有**以句末標點結尾；這些行中至少 3/4 的長度 ≥ 最長行的 70%；這些行的下一行至少 40% 不是以大寫字母開頭。詩、清單、對話、一句一行的文字都不符合，維持每行一段。
  4. 空白段落略過。已經存下的教材**不會**重新分段（沒有搬遷）；新貼上的文字與之後的修改用這個規則。修改教材（`PUT /api/materials/:id` 的 `text`）時重新分段，文字（空白正規化後）沒變的段落沿用 `id`，所以註記與選過的段落都還在。
  5. `POST /api/materials/split-preview` `{ text }` → `{ paragraph_count }`：貼上的文字會被切成幾段（不存、不記錄；首頁用它決定要不要提醒教材很長）。需要「使用教材」權限；超過 50,000 字 → 400。
- 段落 `id` 穩定：新教材中文字（空白正規化後）與前一版相同的段落沿用原 `id`，其餘給新的 `p<n>`（同一課例內不重複使用）。`no` 是目前的順序（從 1）。
- 教材與 SOP 內容分開存（Phase 2.2 起：教材是教材庫的一份教材，就地修改、不保留舊文字；`lesson_sop_materials` 已刪除），SOP 版本以 `material_id` 指向它，所以自動儲存不會重複存整篇教材。

## 端點

| Method | Path | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/lessons/:id/sop` | – | `SopState` |
| PUT | `/api/lessons/:id/sop/material` | `{ title?, source_note?, text }` | `SopState`。教材有變才新增教材列，並產生一個指向它的新 SOP 版本（內容不變）；完全相同時不產生版本。`text` 空白＝移除教材（SOP 內容保留）。**Phase 2.2 起教材改存在教材庫、就地修改，並可用 `material_id` 從教材庫選，見「Phase 2.2」** |
| PUT | `/api/lessons/:id/sop` | `{ content: SopContent }` | `{ version_no, versions_count, saved_at, content }`（`content` 是正規化後的結果：課綱條文與來源已由資料庫帶出）。與最新版本相同時不產生新版本。課綱連結的 `item_code` 在知識庫找不到 → 400（已停用的條目仍可讀，教師先前存的連結不會因此存不了） |
| GET | `/api/lessons/:id/sop/versions` | – | `Array<{ version_no, created_at, material_version_no: number \| null }>`，新到舊 |
| GET | `/api/lessons/:id/sop/versions/:version_no` | – | `SopState`（該版本；`jobs` 皆為 null） |
| POST | `/api/lessons/:id/sop/analysis` | `{ class_id? }` | 202 `SopJob`：逐段教材分析（第 2 步） |
| POST | `/api/lessons/:id/sop/objectives` | `{ class_id?, only_type?: "content" \| "language" }` | 202 `SopJob`：SIOP 目標推薦＋課綱連結（第 3 步）。內容目標先決定，語言目標之後才依它推薦，所以一次只推薦一種：`content` 推薦 2–3 項內容目標；`language` 要這一課已有內容目標（沒有 → 400），依教師已決定的內容目標推薦 2–3 項語言目標（user message 最後附上它們）；沒帶時這一課沒有內容目標就推薦內容目標，否則推薦語言目標。`sop_objectives` 第 2 版起 system text 有這個流程；結果與 `check_results` 檢查的是「要的那一種」（`asked_siop_type_present`），不再要求兩種都有 |
| GET | `/api/sop-jobs/:id` | – | `SopJob` |

教師自己連結課綱條目時，前端用 Phase 2.0 的 `GET /api/knowledge/curriculum`（不呼叫 AI）搜尋，把選到的 `item_code` 放進目標的 `links` 再照常儲存；只有正式課綱條目（有 `official_code`）可以連結，知識庫中手寫的示範條目不行。

版本只增不改（append-only）；`version_no` 每個課例從 1 連號。所有端點只能存取自己的課例（其他人的回 404）。

## AI：只有驗證過的兩步

```ts
interface SopJob {
  id: number; lesson_id: number; kind: "analysis" | "objectives";
  status: "running" | "done";
  phase: string;                       // 給教師看的進度，例如「正在讀教材」「補上缺少的段落」；完成（done）後為空字串
  started_at: string; finished_at: string | null;
  sop_version_no: number | null;       // 這次工作讀的是哪一版 SOP
  result: AiResult<SopAnalysisSuggestion | SopObjectivesSuggestion> | null;   // done 時才有
  decided: number[];                   // 教師已經決定過的 item_index（重新整理後不再顯示）
}

interface SopAnalysisSuggestion {
  text_type: string; main_idea: string; structure: string;
  language_focus: Array<{ kind: string; item: string; paragraph_id: string; evidence: string; note: string }>;
  paragraphs: Array<{ paragraph_id: string; paragraph_no: number; function: string; summary: string;
                      features: Array<{ feature: string; evidence: string; explanation: string }> }>;
  missing_paragraph_ids: string[];     // 模型兩次都沒有交出的段落（教師可以自己寫）
  dropped_evidence: number;            // 因為不是原文連續片段而被拿掉的證據筆數
}
interface SopObjectivesSuggestion {
  objectives: Array<{ type: "content" | "language"; text: string; student_facing_en: string; reason: string;
                      paragraph_ids: string[]; link_status: "linked" | "unlinked"; links: SopCurriculumLink[] }>;
  curriculum_available: number;        // 這次提供給模型挑選的課綱條目數（0＝知識庫沒有適用條目）
}
```

### 長時間呼叫：背景工作＋輪詢

一次呼叫實測 15–50 秒、偶爾 200 秒，加上一次修復就可能超過 nginx 的 180 秒 proxy 逾時，所以**不在 HTTP 請求裡等模型**：`POST` 只建立 `lesson_sop_jobs` 一列、啟動背景工作並立刻回 202；前端每 2 秒 `GET /api/sop-jobs/:id`，顯示 `phase` 與已經過的秒數，教師可以繼續做別的步驟。

- 同一課例、同一種工作還在跑時再 `POST`，回傳同一個工作（不重複呼叫模型）。
- 每次模型呼叫仍受 `AI_TIMEOUT_SECS` 限制（國網中心模型建議設 120 以上）；一個工作最多兩次呼叫。
- 伺服器重啟會讓進行中的工作中斷：`running` 超過 `2 × AI_TIMEOUT_SECS + 60` 秒的工作在下次讀取時結束為 `error`。
- AI 關閉時 `POST` 仍回 202，工作立即 `done`、`result.status = "disabled"`。
- 工作讀的是**已儲存**的最新 SOP 版本；前端在送出前會先把未儲存的修改存好。

### 共同規則（依 `docs/LLM_VALIDATION.md`）

- 一次只產生一步；每次呼叫都帶 `max_tokens`（分析 6000、目標 4000）與 `temperature`。
- 閘道會快取完全相同的請求，所以**修復呼叫一定改變請求**：temperature 0.2 → 0.6，並附上未通過的檢查；教師重按「再試一次」時 temperature 也會依該課例先前的工作次數遞增。
- 每次模型呼叫各寫一列 `ai_interactions`（`module` = `sop_analysis`／`sop_objectives`，第 2 次的 `retry_of` 指向第 1 次），含 prompt 版本、鷹架、檢查結果；輸入快照中的教材只留字數與雜湊（與單元教材相同的規則）。教師看到的是程式整理後的結果，整理了什麼記在最後一列的 `check_results.repairs`。
- 教師的決定沿用 `POST /api/ai/:interaction_id/decision`（`adopt`／`revise`／`reject`，`revise` 帶 `revised_content`）。`item_index`：分析＝0 是全文（文體、主旨、結構、語言重點），n 是第 n 段；目標＝建議陣列的索引（從 0）。
- AI 的內容**只有教師按了才寫入**：採用是前端把建議放進 `SopContent`（`origin` = `ai_adopted` 或 `ai_edited`）再照常儲存；伺服器不會把 AI 輸出寫進 SOP。
- Prompt key（`0008` 預先建立 v1，可在後台改版）：`sop_passage_analysis`、`sop_objectives`。鷹架：`SC-SOP-ANALYSIS`、`SC-SOP-OBJECTIVES`（皆為 `content_design_support`）。

### (a) 逐段教材分析 `sop_passage_analysis`

1. 程式把教材編號為 `[P1]…[Pn]` 後送出。沒有教材時兩個 `POST` 都回 400；教材段數不設上限（以前超過 40 段回 400）：輸出上限 `max_tokens` 依段數放大（`1000 + 200 × 段數`，最少 6000、最多 12000）；輸出仍然被截斷、或有段落沒寫時，照原本的「缺段重做一次、仍缺的列在 `missing_paragraph_ids`」處理，不會默默少掉。
2. 檢查：段落編號是否每段各一筆；每筆寫作特色與語言重點的 `evidence` 是否為**該段原文的連續片段**（空白與引號正規化後的子字串；含「...」拼接的不算）；中文欄位是否為中文。
3. 有缺段或有證據不合格 → 第 2 次呼叫只要求這些段落重做（附原因）。合併兩次結果後，仍不合格的證據**整筆拿掉**（`dropped_evidence`），仍缺的段落列在 `missing_paragraph_ids`。
4. 至少有一段可用就 `shown`；完全沒有可用內容 `blocked`。

### (b) SIOP 目標與課綱連結 `sop_objectives`

1. 可連結的條目由 `curriculum::items_for_track_hybrid` 取得，底下是 Phase 2.0 的 `retrieval::retrieve_curriculum`：教師學校類型（含 `both`）的正式課綱條目，預設範圍為高中階段、英語相關科目；超過 150 條時以教材與教師目標排序取前 150 條（Phase 2.4 起為混合檢索，沒有語意索引時只用關鍵字），不足再依代碼補滿。清單（代碼｜標題｜條文）放進 prompt。
2. 檢查：內容目標與語言目標都要有；`item_code` 必須在清單內；目標不可照抄條文（中文二字組重疊 ≥ 80%）；`objective_zh` 為中文、`student_facing_en` 為英文且以 "I can" 開頭。
3. 未通過 → 第 2 次呼叫（附原因）。之後仍不在清單內的代碼**拿掉**，該目標若因此沒有連結就標 `unlinked`；仍照抄條文或語言不符的目標拿掉；仍缺一種目標類型 → `blocked`。
4. `link_status` 一律由程式依剩下的連結決定。**條文、官方代碼、來源、版本、頁碼一律依代碼從資料庫帶出**（`SopCurriculumLink`；儲存時用 `retrieval::curriculum_by_codes` 精確比對 `item_code`），模型寫的條文不會顯示。沒有任何適用條目時仍會呼叫模型，所有目標都是 `unlinked`（前端顯示「尚未完成課綱連結」）。
5. 教師已寫的目標與「今天要教什麼？」會放進 prompt，請模型不要重複；推薦永遠是另外列出，不會改動教師的目標。

### 測試用假模型（`AI_PROVIDER=fake`）新增的標記（寫在教材文字裡）

| 標記 | 效果 |
|---|---|
| `FAKE_SOP_STOP_EARLY` | 分析第 1 次只交前 2 段；第 2 次補齊 |
| `FAKE_SOP_STOP_ALWAYS` | 兩次都不交第 3 段以後 → `missing_paragraph_ids` |
| `FAKE_SOP_SPLICE` | 第 1 次有一筆以「...」拼接的證據；第 2 次改正 |
| `FAKE_SOP_SPLICE_ALWAYS` | 兩次都拼接 → 該筆證據被拿掉 |
| `FAKE_SOP_INVENT` | 目標第 1 次引用清單外的代碼；第 2 次改正 |
| `FAKE_SOP_INVENT_ALWAYS` | 兩次都引用清單外的代碼 → 連結被拿掉、標 `unlinked` |
| `FAKE_SOP_UNLINKED` | 所有目標都不連結 |
| `FAKE_SOP_ONE_TYPE` | 只交內容目標 → `blocked` |
| `FAKE_SLOW` | 每次呼叫多等 3 秒（看進度畫面用） |

既有的 `FAKE_TIMEOUT`、`FAKE_ERROR`、`FAKE_REFUSAL` 照舊。

## 前端

- 課例頁改為七步工作區：左側進度列（760px 以下收成一行「第 n 步，共 7 步　看全部步驟」），中間一次一步；進度列最上方是「本節概要」（今天要教什麼？、開始上課、教學步驟與其他備課工具，即原本的首屏與收合區）。還沒有 SOP 內容的課例開在「本節概要」，有內容的開在上次停留的步驟。
- 自動儲存：SOP 與教案（今天要教什麼？＋教學步驟）在停止輸入約 1.5 秒後各自存成新版本；頁首顯示「儲存中…／已自動儲存 14:32／沒有存到」。沒有「儲存教案」按鈕。離開頁面、開始上課、請 Manna 分析之前會先把還沒存的內容存好；存不成功時照舊在頁面上確認。
- 第 2–7 步右上的「對照教材」從左側滑出教材（印刷樣式、段落編號），可與步驟並排。
- 「開始上課」在每一步的頁首都在，從不檢查 SOP 是否完成。

## 逐步設計：每一步的 AI 協助（Migration `0045_sop_every_step.sql`）

「全流程都要有 AI 介入輔助」：第 3–7 步都照第 2、3 步的模式：Manna 建議、教師採用／修改後採用／不用，AI 不覆寫教師寫的內容，採用的項目保留 `origin`。第 1 步（閱讀教材）不用 AI。所有建議都是背景工作（`lesson_sop_jobs`，共用 `jobs::run`、工作開始時固定模型 pin），同一課例、同一種工作、同一個 slot 還在跑時再按一次回傳同一個工作。

### 新增的文件欄位（都向下相容，舊文件讀成預設值）

```ts
interface SopParagraphGoal { …; origin: SopOrigin }                       // 預設 "teacher"
interface SopTask { …; answer_format: string; options: string[]; answer: string; evidence: string }
interface SopTaskBlock { …;
  student_tasks: string[]; answer_formats: string[];                      // 學習單產生器的標籤，逐段選（規格 §7）
  ai_student_tasks: string[]; ai_answer_formats: string[];                // Manna 先選的（✦）
}
interface SopVocabularyItem { …; level: number | null }                  // 儲存時一律由伺服器依詞彙表帶入
interface SopExitItem { …; objective_id: string; answer: string }        // 形成性評量檢核的目標與參考答案
interface SopOptions {                                                    // null＝沒選，用 SOP 內容推出的預設
  material_types: string[] | null; generation: string[] | null; levels: ("basic"|"standard"|"advanced")[] | null;
  minutes: number | null; exit_ticket: boolean | null;                   // false＝學習單不要 Exit ticket
}
interface SopContent { …; options: SopOptions }
```

標籤只能是產生器的標籤（規格 §5）；表外的值 → 400。`SopState` 與 `PUT …/sop` 的回應多了 `worksheet_settings`（從這個課例做學習單時一開始的設定）與 `worksheet_suggested`（只看 SOP 內容推出的預設，即 ✦）。`SopState.jobs` 多了 `goals`、`tasks`、`warmup`、`exit_ticket` 與 `redo`（上次整批之後的單項重做，舊到新）。`SopJob` 多了 `slot`（整批為 `""`）與 `parent_job_id`；`kind` 多了 `goals | tasks | warmup | exit_ticket`。

### 端點

| Method | Path | 請求 | 回應 |
|---|---|---|---|
| POST | `/api/lessons/:id/sop/goals` | `{ class_id?, paragraph_id?, parent_job_id? }` | 202 `SopJob`：第 4 步逐段整合目標；帶 `paragraph_id` ＝「這一段再建議一次」（slot `p:<段落 id>`）。沒有目標 → 400 |
| POST | `/api/lessons/:id/sop/tasks` | `{ class_id?, parent_job_id?, item_index? }` | 202 `SopJob`：第 5 步逐段問題或任務＋語言與教學鷹架；帶 `parent_job_id`＋`item_index`（區塊的位置）＝**換一個**這一個區塊 |
| POST | `/api/lessons/:id/sop/warmup` | `{ class_id?, parent_job_id?, item_index? }` | 202 `SopJob`：第 6 步暖身與關鍵字彙；**換一個**：`item_index` 是活動的位置，或 100＝換一組關鍵字彙 |
| POST | `/api/lessons/:id/sop/exit-ticket` | `{ class_id?, parent_job_id?, item_index? }` | 202 `SopJob`（`kind = "exit_ticket"`）：第 7 步；**換一個**：`item_index` 是題目的位置。沒有目標 → 400 |
| POST | `/api/lessons/:id/sop/analysis` | `{ class_id?, paragraph_id?, parent_job_id?, item_index? }` | 202 `SopJob`：第 2 步。帶 `paragraph_id`＝「這一段再分析一次」（slot `p:<段落 id>`；有 `parent_job_id` 時被換掉的分析也告訴模型）；帶 `parent_job_id`＋`item_index: 0`＝全文分析的**換一個** |
| POST | `/api/lessons/:id/sop/objectives` | `{ parent_job_id, item_index }` | 202 `SopJob`：**換一個**。被換掉的建議與其他建議由伺服器從 `parent_job_id`（可以是上一次換一個的工作，`item_index` 0）的結果讀，不信任請求；同類型、不重複；slot `<parent>:<index>`。結果只有 1 項 |
| POST | `/api/lessons/:id/sop/objective-english` | `{ type, text, student_facing_en }` | 200 `AiResult<{ english, changed, note }>`：**幫我修英文**，一次短呼叫（`max_tokens` 400），不是背景工作；`student_facing_en` 空白時依中文目標寫英文版；`text` 空白 → 400 |
| POST | `/api/lessons/:id/sop/text-english` | `{ field: "task" \| "warmup" \| "exit", text, paragraph_ids? }` | 200 `AiResult<{ english, changed, note }>`：第 5–7 步的**幫我修英文**（老師自己寫的題目、暖身活動、Exit ticket 題目；中文的部分寫成英文），一次短呼叫（`max_tokens` 900）；`paragraph_ids` 只有 `task` 用（那幾段給模型參考，記錄裡只留字數與雜湊）；`text` 空白或超過 4000 字 → 400 |
| POST | `/api/lessons/:id/sop/procedural-steps` | `{ paragraph_ids, student_tasks, answer_formats }` | 200 `{ steps, text }`：**產生程序鷹架**，由程式依任務產生（與學習單同一套規則，`worksheet::assemble::auto_steps`），不呼叫模型；記一筆 `sop_procedural_steps` 使用事件 |

**換一個（第 2、5、6、7 步）**與第 3 步同一套：被換掉的建議與其他建議由伺服器從 `parent_job_id`（同一課、同一步、已完成且有建議的工作；可以是上一次換一個的工作）的結果讀，不信任請求；slot `<parent>:<index>`，同一 slot 第二次按會加入正在跑的工作。沿用各步原本的提示詞，程式在訊息後面補上「這次只要換一項」的說明（被換掉的那一項與不要重複的其他項；第 5 步放在 `only_block`，第 6、7 步是 `redo_note`；第 2 步直接接在訊息最後），這段說明由教材衍生，記錄裡只留字數與雜湊。結果：第 2 步單段只有那一段（全文的分析照常附上，頁面只用那一段）、全文的換一個只用全文的欄位；第 5 步 1 個區塊（同樣的段落，題數約同）；第 6 步 1 個活動且沒有字，或一組新字（被換掉的字不再是候選字）且沒有活動，教材已經沒有其他候選字時直接回 `blocked`（`more_words = false` 的建議頁面不提供換一個）；第 7 步 1 題同類型的題目（不檢查整份 Exit ticket 的題數與題型，`uncovered_objective_ids` 為空）。

教師的決定沿用 `POST /api/ai/:interaction_id/decision`。`item_index`：第 2 步＝全文 0、各段＝段落編號；第 4 步＝段落編號；第 5 步＝建議區塊的位置（從 0）；第 6 步＝暖身活動的位置，關鍵字彙這一組固定是 100；第 7 步＝題目的位置；換一個＝新建議在它自己的工作裡是 0（關鍵字彙這一組仍是 100；第 2 步單段仍是段落編號；被換掉的那項在原工作記為 `reject`）；幫我修英文＝0（用這個 `adopt`、保留我的 `reject`）。

### 各步的建議與檢查

| 步驟 | prompt key（後台「逐步設計」群組） | 檢查（不通過 → 第 2 次呼叫附原因；仍不合格的拿掉） |
|---|---|---|
| 3 換一個 | `sop_objectives`（只要 1 項） | 與第 3 步相同（代碼在清單內、不照抄課綱、中文目標、I can 英文），且必須有 1 項要求的類型 |
| 3 幫我修英文 | `sop_objective_english`（新） | 以「I can 」開頭、只有英文、4–25 個字；失敗時回 `blocked`，教師原本的英文不動 |
| 5–7 幫我修英文 | `sop_text_english`（新，0059；**沒有用真實模型驗證過**） | 一行一個陣列項目（伺服器接回）；只有英文；空格（`___`）數量不變；老師寫了幾行就幾行；不超過原文兩倍＋200 字；失敗時回 `blocked`，教師原本的文字不動 |
| 4 逐段整合目標 | `sop_paragraph_goals`（新；**沒有用真實模型驗證過**） | 每一段各一筆且依段落順序；`objective_codes` 只能是教師目標的代號（`O1…`，回傳時換成真的 id）；每段最多 3 項；`note_zh` 為中文、≤ 120 字；不對應任何目標的段落要在 note 說明 |
| 5 問題或任務 | `sop_paragraph_tasks`、`sop_scaffolds`（複製學習單 `worksheet_tasks`／`worksheet_scaffolds` 的最新版再補 SOP 規則） | 就是學習單的檢查：標籤只能用產生器的、每段都涵蓋且依序、`evidence` 為原文連續片段、學生看到的只有英文、選擇題選項數與配對題下限（含老師已確認的選項數習慣）、鷹架不洩漏答案。鷹架那一次失敗時任務仍保留，只有程式的程序鷹架 |
| 6 暖身 | `sop_warmup`（複製 `worksheet_warmup`） | 學習單的檢查；候選字與級別由程式（`worksheet::ai::key_word_candidates`、大考中心詞彙表）決定，模型只挑、不輸出級別；`context_sentence` 為原文逐字 |
| 7 Exit ticket | `sop_exit_ticket`（複製 `worksheet_exit_ticket`） | 學習單的檢查（2–4 題、至少 1 題形成性評量與 1 題反思／蒐集問題、不重複主要任務）；另外形成性評量要有 `objective_refs`（轉成目標 id）與參考答案 |

- 每次模型呼叫各寫一列 `ai_interactions`（`module` 與 prompt key 相同，除了第 3 步沿用 `sop_objectives`；`lesson_id`、`unit_id` 有值；第 2 次的 `retry_of` 指向第 1 次）。鷹架：`SC-SOP-GOALS`、`SC-SOP-TASKS`（問題與鷹架兩次呼叫）、`SC-SOP-WARMUP`、`SC-SOP-EXIT`、`SC-SOP-ENGLISH`、`SC-SOP-TEXT-ENGLISH`。教材文字只以字數與雜湊記進輸入快照；教材刪除時，這些輸出裡的 `evidence`／`context_sentence` 與 SOP 任務的 `evidence` 一併清掉。
- **教師記憶**：`sop_paragraph_tasks`、`sop_warmup`、`sop_exit_ticket` 在 `memory::HABIT_STEPS`（主持人開啟開關時帶入已確認的習慣，第 5 步的選項數檢查同樣放寬）；英文修改（兩種）、整合目標、鷹架不帶。見 `docs/TEACHER_MEMORY.md`。
- 後台提示詞「逐步設計」群組列出 9 個提示詞（含原本的 `sop_passage_analysis`、`sop_objectives`，與 0059 的 `sop_text_english`）。

### 學習單的選擇放在哪一步（規格 §7）

| 選項 | 在哪裡選（SOP 文件欄位） |
|---|---|
| 素材類型 | 第 1 步（`options.material_types`） |
| 提供引導問題 | 第 2 步；第 5 步的「鷹架在學習單上的呈現」（`options.generation`） |
| 顯示學習目標 | 第 3 步（`options.generation`） |
| 逐段整合目標 | 不是學習單選項，只是產生的依據 |
| **學生任務、作答方式** | **第 5 步每一段（或合併的區塊）逐段選**，用產生器的同一批標籤與 ✦ 元件（`task_blocks[].student_tasks / answer_formats`）；Manna 的建議先選好 |
| 顯示作答示例、提供字詞表、提供句型框架、基礎／一般／進階版 | 第 5 步的語言與教學鷹架（`options.generation`、`options.levels`） |
| 程序鷹架 | 自動，不用選 |
| 加入暖身活動 | 第 6 步（`options.generation`） |
| Exit ticket 要不要、預計完成時間 | 第 7 步「產生設定」（`options.exit_ticket`、`options.minutes`），同一處也看得到全部選項 |

沒選過的項目用 SOP 內容推出的預設（`application::worksheets::from_sop::suggest_from_sop`）。**從 SOP 產生學習單**（`POST /api/worksheets { lesson_id }`）的起始設定就是這些選擇：學生任務與作答方式為各區塊標籤的聯集（沒有標籤時依資訊處理功能推）、其他選項取 `options`；`Settings.skip_exit_ticket`（新，預設 false）為 true 時產生流程略過 Exit ticket 那一步，學習單最後不放。`worksheet_created` 使用事件多了 `from_sop` 與 `settings`（標籤陣列）。課例頁的「產生學習單」先顯示一個畫面列出這些設定：「產生」建立學習單並立刻開始產生；「調整設定」建立後開啟產生器表單，同樣的設定已經填好。直接從首頁／`/create` 做學習單的流程不變。

### 測試用假模型新增的標記（寫在教材文字裡）

| 標記 | 效果 |
|---|---|
| `FAKE_SOP_GOALS_INVENT` / `_ALWAYS` | 第 4 步：第 1 次（或兩次都）引用不存在的目標代號 |
| `FAKE_SOP_GOALS_SKIP` / `_ALWAYS` | 第 4 步：第 1 次（或兩次都）漏掉第 2 段 |
| `FAKE_SOP_GOALS_LONG` | 第 4 步：第 1 次有超過字數上限的筆記 |
| `FAKE_BLOCK` | 第 4 步與幫我修英文：兩次都不合格 → `blocked` |

第 5–7 步使用學習單的假輸出與標記（`worksheet::fake`，例如 `FAKE_WS_CJK`）。

---

# Phase 2.3：學習單產生器

以下為**新增**；既有端點不變。Migration `0010_worksheets.sql`（`0009` 保留給教材庫分支）。依據：《學習單產生器：教師選項與 SOP 整合規格》§4.1、§4.2、§4.6、§5–§9.5、§9.7，`docs/LLM_VALIDATION.md` §5–§10（步驟 (c)(d)(e)(f)，(g) 改由程式組裝），`docs/DESIGN_OVERHAUL.md` 第 3 步。工程說明與規格 §12 第 2–6 項的回覆在 `docs/ENGINEERING_REPLY_WORKSHEET.md`。

不在這一版：外部資源搜尋（§4.3）、教材註記與教材庫（另一分支，見「教材接縫」）、AI 資深教師（§4.5）、歷屆考題分析（沒有資料）。§9.6 只做決定性的詞彙級別檢查。

## 固定標籤（規格 §5，逐字；伺服器只接受這些值）

| 區塊 | `WorksheetSettings` 欄位 | 可用的值 |
|---|---|---|
| 素材類型 | `material_types` | 閱讀文本、聽力素材、影片素材、圖像素材、資料／數據 |
| 學生任務 | `student_tasks` | 語言與內容學習：理解內容、字彙練習、文法／句型練習｜思考與資訊處理：比較／分類、推論／預測、評估／提出理由、蒐集資料、整理／分析資料｜互動與合作：討論／分享、小組共同完成｜表達與成果：寫作、製作成果、成果發表｜反思與評量：學習反思、自我評量、同儕互評 |
| 作答方式 | `answer_formats` | 填空題、選擇題、是非題、配對題、簡答題、表格整理、圖像組織、段落寫作 |
| 產生設定 | `generation` | 加入暖身活動、顯示學習目標、提供引導問題、顯示作答示例、提供字詞表、提供句型框架 |
| 產生設定 →「產生基礎版／一般版／進階版」 | `levels` | `basic`（基礎版）、`standard`（一般版）、`advanced`（進階版） |

- 四個區塊都是複選、都可以是空陣列；沒有任何必選規則。五個小標只用來排版，不是欄位。
- 陣列裡出現表外的字串（包含「課綱議題」「SDGs」「SEL」「探究」「高層次思考」「專題任務」「合作活動」）→ 400。重複值會被去掉，順序依上表。
- `minutes`（預計完成時間，分鐘）可為 null；有值時需為 5–240。

## 型別

```ts
type WsLevel = "basic" | "standard" | "advanced";
type WsAudience = "student" | "teacher";
type WsOrigin = "teacher" | "ai" | "ai_edited";       // 教師寫的｜Manna 產生的｜Manna 產生後教師改過
type WsBlockKind = "warmup" | "activity" | "exit_ticket";
type WsScaffoldType = "verbal" | "instructional" | "procedural";   // 語言／教學／程序鷹架（規格 §3）

interface WorksheetSettings {
  material_types: string[]; student_tasks: string[]; answer_formats: string[]; generation: string[];
  levels: WsLevel[]; minutes: number | null;
}

// 教材接縫：產生器只認這個形狀。目前的來源是「貼上的文字」與「課例 SOP 的教材」。
interface WorksheetMaterial {
  title: string;
  paragraphs: Array<{ id: string; text: string }>;       // id 例如 "p3"；由程式分段
  source: { kind: "pasted" | "lesson_sop"; lesson_id: number | null; material_version_no: number | null; note: string;
            material_id: number | null };   // 教材庫（Phase 2.2）裡的那一份
}
// 貼上的文字先存進教師的教材庫（`materials`，並以 `material_links` 連到這份學習單），學習單保存當時的快照；
// 從課例進入時用課例目前的教材庫教材。教材欄顯示教材庫的 MaterialViewer（含註記）。
// 產生時，該教材上教師勾了「提供給 AI」的註記（`materials::annotations::shared_with_ai`）會以
// 「教師註記」的標題放進每一步的 prompt，並列在「Manna 已帶入的資訊」；其他註記不會送出，也不會出現在學習單上。

interface WsObjective {
  id: string; type: "content" | "language";
  text: string;                 // 教師看的說明（可中文）
  student_facing_en: string;    // 印在學習單「Today I can …」的英文（存成 "I can …"；印在標題下時去掉開頭的 I can，見下）
  origin: WsOrigin;
  sop_id: string | null;        // 從課例帶入時，對應的 SOP 目標 id
}

// 產生前可以編修的「帶入內容」（從課例預帶；直接使用時是空的）。全部可改、可刪。
interface WorksheetBrief {
  tasks: Array<{ id: string; paragraph_ids: string[]; function: InfoFunction | null; text: string;
                 sop_block_id: string | null; sop_task_id: string | null }>;
  warmup: string[];             // 暖身想法
  vocabulary: string[];         // 想放進暖身的關鍵字
  exit_ticket: Array<{ kind: ExitKind; text: string }>;
}

interface WsVocab { word: string; level: number | null; definition: string; context: string; paragraph_id: string | null }
// level 一律由伺服器查 vocabulary_items；查不到或詞彙表未匯入時是 null（不由模型產生，也不採用用戶端送來的值）
interface WsItem {
  id: string; answer_format: string | null;   // 規格 §5.3 的標籤
  prompt: string; options: string[];
  answer: string;                // 參考答案：只出現在教師參考版
  evidence: string;              // 答案在教材中的逐字依據：只出現在教師參考版
  purpose: ExitKind | null;      // 只有 Exit ticket 的題目有
  levels: WsLevel[];             // 這一題出現在哪些版本（核心題＝全部版本）
  origin: WsOrigin;
  table?: { columns: string[]; rows: number } | null;  // 表格整理的表格：1–6 欄、欄名下 1–12 列空白列；沒有時見下
  kept_options?: string[];       // 改成是非題時收起來的選項（≤12）；不印，改回選擇題或配對題時編輯器放回去
}
```

**作答方式怎麼印**（投影、預覽、DOCX、PDF 一致；編輯器照同樣的規則畫）：

- `options` 只在**選擇題、是非題、配對題**（與沒有作答方式的舊題目）印出，空白的選項不印；其他作答方式的題目若還有選項，留在資料裡但不印（教師換回去時就回來）。
- 印出的選項依序加上 `(A)`、`(B)`、`(C)`、`(D)`…（投影的 `options` 是選項本身的文字，字母由印的地方加：`assemble::printed_option`／`printedOption`）。選項自己開頭已有同位置的字母標籤（`A. …`、`(A) …`、`A) …`、`（A）…`、`A、…`）時先去掉，不會印成「(A) A. …」。教師版**選擇題**的參考答案是其中一個選項時印成「(B) London」，和學生版的字母一致（`printed_answer`／`printedAnswer`）；其他作答方式的答案照原樣。
- 學習目標印在「Today I can …」下面時，每一行開頭的「I can」（不分大小寫，也接受「I can:」與多餘空白）不重複印（`objectives::printed_objective`／`printedObjective`）；不是以 I can 開頭的行照原樣。編輯器裡可以改的目標欄位仍顯示完整的「I can …」。
- **表格整理**印成表格：題目的 `table: { columns, rows, row_labels? }`。`columns` 是欄名（要比較的事物），`row_labels` 是每一列要寫什麼（「Claim」「Supporting detail」），印在多出來的第一欄；沒有（或全空白）就是沒有標籤的空白列。生成時模型一定要寫具體的欄名與（兩欄的表格）列標籤（輸出的 `table` 欄位，`null` 給其他作答方式；`worksheet/table.rs`）：欄名是空白或占位字（`Column 1`、`Header`）時，伺服器改用題目寫出的欄名（`…with two columns: A and B.`、`…: A / B`），題目沒寫就請模型重寫一次（仍然沒有就留空，編輯器會提醒教師補上）；兩欄的表格沒有列標籤也會請模型重寫。沒有 `table` 時用題目最後一個冒號後以「/」或「|」分開的 2–6 個短欄名，或題目寫出的欄名（`two columns: A and B`），再沒有就是兩欄、沒有欄名；列數預設 3。舊學習單裡存的 `Column 1` 這類占位欄名不會印出（用題目寫出的欄名，沒有就空白；資料本身不動）。有任何欄名時第一列印欄名。投影的題目多一個 `table: { columns, rows, row_labels? }`（只有表格整理有）：有列標籤時 `columns` 多一個第一欄（放標籤的那一欄，欄名是題目的 `label_heading`，通常空白），`row_labels` 每列一個；作答行數是 0。模型把列標籤那一欄的標題寫成第一個欄名（有列標籤、第一個欄名是 3 個字以內、以 detail／category／aspect／item… 結尾，例如「Study Detail」上面是 Researcher…）時，檢查把它移到 `table.label_heading`，不再多印一整欄空白（issue #289，`table::names_the_rows`）；`0090_versions_same_questions.sql` 的提示詞也寫明 `columns` 不含列標籤那一欄。編輯器可以改這個欄名。
- **圖像組織**印一個作答框；**簡答題**每個版本都印 3 行（`assemble::ANSWER_LINES`），**段落寫作**再多 2 行；其他作答方式不印作答線。以前基礎版 2 行、一般版 3 行、進階版 4 行，支持最多的版本反而最少地方寫（issue #289），改成各版一樣。
- 編輯器換作答方式時保留題目、答案、依據、提示與各版本的支持：換成是非題 → 選項變成 True／False，原本的選項放進 `kept_options`；換成選擇題／配對題且沒有選項（或只有 True／False）→ 放回 `kept_options`，沒有就給 4／3 個空白選項；`table` 不論作答方式都留著。
- 存檔檢查：`table` 要有 1–6 欄、1–12 列，欄名最多 200 字；`kept_options` 與 `options` 一樣最多 12 個。

**填空題的空格**（每個寫題目的步驟都檢查：完整學習單的主要任務與 Exit ticket、照版型產生、閱讀理解題、差異化學習單、逐區修改、備課對話的修改）：填空題不印作答線，學生寫在題目的空格裡，所以題目一定要有空格——三個以上的底線（`______`、`___`）、全形 `＿＿＿`、`( )` 或 `（　）`。沒有空格 → `items_wellformed` 不通過，修正呼叫會寫明問題；修正後仍沒有 → 程式把參考答案的片語（以逗號、分號、斜線或換行分開，去掉編號與句尾標點，三個字元以上，長的先換）在題目裡逐字出現的地方（不分大小寫、整個字）換成 `______`；一個都找不到（或換完題目沒有字可讀）→ 改成簡答題（印作答線）。怎麼處理的記在該次呼叫的 `check_results.repairs`。`0030_fill_in_blanks.sql` 的提示詞新版本寫明空格一定要在題目裡、答案的字詞不可以留在題目裡。

**句型框架不是題目**（完整學習單的主要任務與 Exit ticket）：語言鷹架（句型框架，SIOP Q2／T4）印在區塊的「Sentence frames」方框裡（`scaffolds` 的 `句型框架`），不編題號。模型把句型框架本身寫成一題時（題目有空格、用學生的口吻 I／my／we、沒有問號、沒有一句以指示或疑問詞開頭，而且不是逐字取自教材的克漏字；`checks::sentence_frame_only`）→ `items_wellformed` 不通過，修正呼叫會寫明要換成一題針對課文內容的題目、只在框架前面加「Complete the statement:」之類的開頭不算題目、不要用 Hi! 之類的招呼語開頭（照抄學習目標的框架另見「學習目標不是題目」）；修正後仍是句型框架 → 組成區塊時（`assemble::lift_frames`）框架移到這一區的 `句型框架` 鷹架（印的版本＝那一題印的版本），前一題是簡答題或段落寫作時這一題拿掉（那是前一題的框架），否則這一題改成「Use the sentence frame above to write your answer.」（簡答題，印作答線），所以 Exit ticket 的題數與目標檢核不變；後面的題號連續。教師自己寫的題目不動。`0031_sentence_frames_apart.sql` 的提示詞新版本（Exit ticket、主要任務、逐區修改、備課對話的修改）寫明句型框架不能單獨當一題、題目不用招呼語開頭；兩種修改沒有放鷹架的欄位，句型框架接在它要幫助的那一題最後。

**招呼語開頭的分享句型、句型框架裡的步驟、是非題**（`0036_template_supports.sql`，所有產生學習單的路徑）：
- 題目是以 Hi!、Hello! 等招呼語開頭、有空格、不是逐字取自教材的句型（口頭分享用的句型框架；`checks::greeting_frame`），或把這樣的句型包在題目裡（「Write a short analysis paragraph using the frame: Hi! …」「Complete the analysis paragraph: Hi! …」）→ 一樣是 `items_wellformed` 不通過；修正後仍是 → 完整學習單照上面的方式移到 Sentence frames 方框（不含外面那層題目）；照版型產生的區塊見「提示框」。
- 鷹架步驟的「句型框架」裡寫了作答步驟（沒有空格、以祈使動詞開頭的句子，例如「Identify the common idea in the first sentence.」）→ `supports_wellformed` 不通過（`worksheet_scaffolds` 第 2 版要求步驟寫在程序鷹架）；修正後仍是 → 步驟移到這一區的分步指示（程序鷹架的 `steps`），句型框架只留有空格的句子；「Use this frame:」這類只是指向框架的開頭拿掉。
- **是非題要是可以依課文判斷對錯的直述句**（「The second sentence of Paragraph 1 is the topic sentence.」）。題目是問句，或問學生的看法（「Do you think this sentence serves as a topic sentence?」「In your opinion …」）→ `items_wellformed` 不通過（主要任務、Exit ticket、閱讀理解題、照版型產生與兩種修改的檢查都有；提示詞新版本寫明規則）；修正後仍是 → 「Do you think X?」「Do you agree that X?」「Is it true that X?」改成判斷「X.」（仍是是非題、答案不變），其他改成簡答題，題目後加「Answer Yes or No, and give one reason from the text.」，選項拿掉，答案 True／False 改成 Yes.／No.。

**逐題句型框架與提示**（`0050_per_question_frames.sql`）：句型框架不再集中成區塊最上面的一個方框，而是放在它要幫助的那一題下面。`WsItem` 多一個選填的 `frame: string`（一小段學生可以照著說或寫的話：招呼、帶理由的回答、結尾，空格用 `___`；沒有時是空字串或沒有這個鍵，舊學習單照舊載入）。`worksheet_scaffolds` 的輸出每個 target 多 `item_frames: [{ item_no, frame_en }]` 與 `item_hints: [{ item_no, hint_en }]`（`item_no` 是題目在區塊裡的題號）；`checks::evaluate_scaffolds` 檢查（`supports_wellformed`）：框架要有 `___`、只用英文、不可含參考答案，每題一個，題號不存在的拿掉；提示放進那一題的 `hint`（印在基礎版，標「Hint:」，不編號），所以不再有一排獨立的「引導問題」方框。`assemble::attach_scaffolds` 把它們放到題目上，並且在區塊已有逐題框架（提示）時不再放模型多寫的集中的句型框架（引導問題）鷹架；教師只勾其他鷹架種類時不放逐題框架與提示。印出的 `SheetItem` 多選填的 `frame`（基礎版與一般版；只有進階版時進階版也印），預覽、複製、DOCX、PDF 都印在題目下面（「Sentence frame: …」）。教師可以在編輯畫面逐題修改或「刪除」。逐區修改的題目多 `frame`（空字串＝不動，`(none)`＝拿掉，其他＝新的句型框架，同樣的檢查）。課例 SOP 第 5 步、Exit ticket 與照版型產生的區塊不使用逐題框架。另：有程序鷹架的區塊，作答指示（`instructions_en`）改成這一區課文的簡短介紹，不重複步驟（提示詞規則）。暖身也一樣（`0053_block_intros.sql`，`worksheet_warmup`、`sop_warmup` 與逐區修改的提示詞規則）：暖身的作答指示是活動介紹，以「In this activity, you will …」開頭，作答步驟只印在程序鷹架。同一個 migration 也要求課文區塊的指示只寫介紹、不寫做法（The class will…）；`SheetBlock.steps_lead`（`assemble::STEPS_LEAD`，「Follow the steps below.」）印在每一區編號步驟的上面，預覽、複製、DOCX、PDF 都一樣，指示結尾自己寫了這句的會拿掉以免重複。

**每一題都有句型框架**（`0088_frames_every_question.sql`，issue #272）：每一題都要上台分享，所以任何題型都可以有句型框架（以前只有簡答題與段落寫作），產生、逐區修改和備課對話的 `edit_scaffolds` 都一樣；編輯畫面每一題底下都有句型框架欄，灰字範例前面加「例：」。`worksheet_scaffolds` 第 5 版與 `worksheet_block_revise` 第 11 版的規則：
- 句型框架是學生拿著就能唸的一小段話：開頭＋這一題的作答句型＋結尾；開頭和結尾每一題換一種上台真的會說的自然說法（不要每題都是 Hello／Thank you）。
- 提示只放線索（去哪裡找、注意什麼），不寫句型。
- 「改這一區」：學習單產生時教師沒有要句型框架、這一區也沒有，教師這次也沒有要求時，AI 加的句型框架不採用（`MergeCtx.frames_ok`）。

`checks::evaluate_scaffolds` 跟著檢查，以下情況都要求修復（`supports_wellformed`）：
- 提示裡有 `___` 空格或「Use the frame」這類指向句型的話（`item_hint`，備課對話也用同一個檢查）：這個提示拿掉。
- 教師勾了句型框架或沒有勾任何鷹架種類（`ScaffoldsCtx.frames_required`）時，有題目沒有句型框架：程式不替它補。
- 三個以上的句型框架裡，超過一半用同一句開頭或結尾（`frames::repeated_frame_end`，有空格的句子不算開頭結尾）：框架照樣保留。

修復後仍有問題就照樣顯示，和其他檢查一樣。已經產生的學習單不會改變。

```ts
interface WsScaffold {
  id: string; type: WsScaffoldType;
  kind: string;                  // 規格 §3 的例子名稱，例如 句型框架、字詞表、圖像組織、清楚的分步指示及完成順序
  content: string; steps: string[];   // 程序鷹架用 steps，其餘用 content
  levels: WsLevel[];             // 這個鷹架出現在哪些版本
  auto: boolean;                 // 系統自動加入的程序鷹架
  origin: WsOrigin;
  heading?: string;              // 印在它上面的標題（≤80）；沒有時印種類的英文標題（Sentence frames、Hints…）。照版型產生的區塊印原學習單的標題（Directions、Sentence Frame for Sharing…）；有標題的程序鷹架印成一個方框（一行一步），不併進區塊的編號步驟
}
interface WsBlock {
  id: string; kind: WsBlockKind;
  enabled: boolean;              // 暖身與 Exit ticket 可以關掉（保留內容、不印出）
  title: string; instructions: string;
  paragraph_ids: string[];       // 一段，或合併的數段
  info_function: InfoFunction | null; student_tasks: string[]; objective_ids: string[];
  vocabulary: WsVocab[];         // 只有暖身有
  items: WsItem[]; scaffolds: WsScaffold[];
  teacher_notes: string;         // 只出現在教師參考版（設計理由，可中文）
  origin: WsOrigin;
  message: string | null;        // 這一區塊沒有產生成功時的說明；不影響手動編輯
  supplied_material?: { material_id: number; title: string };  // 教師交給這一區的素材（沒有時不出現）
  sop_block_id: string | null;
}

interface WsChosen {             // 系統這次實際用的設定（規格 §4.6：要讓教師看到）
  settings: WorksheetSettings;
  auto: Array<"material_types" | "student_tasks" | "answer_formats" | "generation" | "levels" | "minutes">;  // 哪些是系統決定的
  item_budget: number;           // 主要任務的核心題數目標
  reasons: string[];
}
interface WorksheetContent {
  objectives: WsObjective[]; show_objectives: boolean;
  blocks: WsBlock[];             // 順序＝印出的順序；可拖曳調整
  levels: WsLevel[];             // 版本分頁（只有選了的）
  chosen: WsChosen | null;       // 還沒產生過是 null
  notices: string[];             // 產生時要讓教師知道的事（例如某段沒有對應任務）
}

interface WsJob {
  id: number; worksheet_id: number; run_no: number;
  step: "tasks" | "warmup" | "scaffolds" | "exit_ticket";
  block_id: string | null;       // 單一區塊重新產生時
  status: "queued" | "running" | "done";
  outcome: "shown" | "blocked" | "timeout" | "error" | "disabled" | "skipped" | null;   // done 時才有
  phase: string; message: string | null;
  interaction_id: number | null; context: AiContextItem[];
  started_at: string | null; finished_at: string | null;
}

interface WorksheetSummary {
  id: number; title: string; filename: string;
  lesson: { id: number; title: string; unit_id: number; unit_title: string } | null;
  class_id: number | null; generated: boolean; shared: boolean; levels: WsLevel[];
  version_no: number; created_at: string; updated_at: string;
}
interface WorksheetState extends WorksheetSummary {
  material: WorksheetMaterial;
  settings: WorksheetSettings;         // 教師目前勾的
  suggested: WorksheetSettings;        // 系統依教材與課例建議的（畫面上打星號）；建立時 settings 以它起始
  brief: WorksheetBrief;
  versions_count: number; saved_at: string;
  content: WorksheetContent;
  jobs: WsJob[];                       // 最近一次產生（或區塊重新產生）的各步驟
  running: boolean;
  undoable: string[];                  // 有上一版可以復原的區塊 id
  sop_sync: { linked: boolean; changes: number };   // 連結課例時：與課例 SOP 不同的地方有幾項
}

// 學生版／教師版的投影（由程式組裝；匯出與這個端點用同一份）
interface WsSheet {
  title: string; level: WsLevel; audience: WsAudience; objectives: string[];
  blocks: Array<{
    id: string; kind: WsBlockKind; label: string;      // "A"、"B"…；Exit ticket 沒有
    title: string; instructions: string; steps: string[];
    vocabulary: Array<{ word: string; level: number | null; definition: string }>;
    supports: Array<{ type: WsScaffoldType; kind: string; content: string }>;
    items: Array<{ no: number; answer_format: string | null; prompt: string; options: string[]; lines: number;
                   table?: { columns: string[]; rows: number };   // 只有表格整理
                   answer?: string; evidence?: string }>;   // 學生版沒有 answer 與 evidence 這兩個鍵
    teacher_notes?: string;                                 // 學生版沒有這個鍵
  }>;
}
```

## 端點（皆需登入；只能存取自己的學習單，其他人的回 404）

| Method | Path | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/worksheets` | `?lesson_id=` | `WorksheetSummary[]`，新到舊。`shared`：在社群分享中（主持人隱藏的也是 true），「我的作品」顯示「已分享」 |
| POST | `/api/worksheets` | `{ lesson_id?, class_id?, material?: { title?, text, source_note? } }` | 201 `WorksheetState`。有 `lesson_id`：從課例 SOP 帶入教材、目標、任務、暖身、Exit ticket 與建議選項（沒有 SOP 內容也可以）。沒有：直接使用，`material.text` 可以先空著 |
| GET | `/api/worksheets/:id` | – | `WorksheetState` |
| PUT | `/api/worksheets/:id` | `{ title?, filename?, settings?, brief?, content?, base_version_no? }` | `WorksheetState`。`content` 與最新版本不同才新增一個版本（只增不改）。標籤不在規格集合內 → 400；產生中送 `content` → 409（產生完會整份取代）；`base_version_no`（編輯器上次看到的版本）不是最新版本、而 `content` 又和最新版本不同 → 409，什麼都不存（見「學習單：逐區修改與註記」） |
| PUT | `/api/worksheets/:id/material-selection` | `{ paragraph_ids: string[] \| null }` | `WorksheetState`。**只選要用的段落**（見「長教材」） |
| PUT | `/api/worksheets/:id/material` | `{ title?, text, source_note? }` | `WorksheetState`。換教材：重新分段（文字相同的段落沿用 id），`source.kind` 變成 `pasted`，重新計算 `suggested` |
| DELETE | `/api/worksheets/:id` | – | `{ ok: true }`（軟刪除） |
| POST | `/api/worksheets/:id/generate` | `{}` | 202 `WorksheetState`：建立四個步驟的背景工作並立刻回來。已在執行時回傳同一批 |
| GET | `/api/worksheets/:id/jobs` | – | `{ running, jobs: WsJob[], version_no }`（輪詢用） |
| POST | `/api/worksheets/:id/blocks/:block_id/regenerate` | `{}` | 202 `WorksheetState`：只重新產生這一個區塊 |
| POST | `/api/worksheets/:id/blocks/:block_id/supplied-material` | `{ material_id: number }` 或 `{ material: { title?: string; text: string } }`（擇一） | 202 `WorksheetState`：把教師自己的素材交給這一區，並依素材重新產生這一區；學習單正在產生 → 409（見「照我的學習單做」） |
| POST | `/api/worksheets/:id/blocks/:block_id/undo` | `{}` | `WorksheetState`：復原成重新產生（或採用）之前的那一版，採用的圖片動作也一起復原；沒有上一版 → 409；採用之後這一區又改過 → 409（見「復原與修改歷程」） |
| POST | `/api/worksheets/:id/blocks/:block_id/restore-word-table` | `{}` | `WorksheetState`：恢復字詞表。老師按「刪除」（或請 Manna 拿掉每一列）時，各列留在區塊的 `vocabulary_removed`；這裡把它們放回 `vocabulary`，級別重新查詞彙表、指示用語重新由程式找出（不用記下來的值）。寫一個新版本（`cause = "edit"`，`source.action = "restore_word_table"`）、記 `worksheet_word_table_restored`。這一區現在有字詞表、或沒有刪掉的可以恢復 → 409；學習單正在產生 → 409 |
| POST | `/api/worksheets/:id/vocabulary-meanings` | `{ "tables"?: bool, "banks"?: bool }` | `WorksheetState` 加上 `notice`（要告訴老師的話，沒有時 `null`）與 `filled`（這次從模型得到字義的字數）：補上 Key Vocabulary 缺的資料（見「Key Vocabulary」一節）。`tables`：字詞表裡沒有中文字義的字（老師把字義切到中文時）；`banks`：字詞表鷹架缺詞性或字義的字（先用詞彙表的詞性，其餘一次模型呼叫）。**沒有缺的就不呼叫模型、不寫新版本**；有缺的最多一次呼叫（`worksheet_vocab_gloss`，記在 `ai_interactions`），寫成新版本（`cause = "edit"`，`source.action = "fill_vocabulary_meanings"`）。AI 關閉、呼叫失敗或只寫出一部分時不報錯：沒有中文字義的字印英文字義、沒有詞性的字只印字，`notice` 用白話說明。學習單正在產生 → 409 |
| GET | `/api/worksheets/:id/sheet` | `?level=&audience=&base=` | `WsSheet`。`base`＝疊加式教師版的底稿版本（只限教師版，見「投影」） |
| GET | `/api/worksheets/:id/versions` | – | `Array<{ version_no, cause, source, created_at, snapshot: { id, name } \| null }>`，新到舊（`snapshot`＝老師給這一版取的名字，見「有名字的版本」）；`cause` = `created`／`edit`／`generate`／`regenerate`／`undo`／`revise`（備課對話的修改與逐區修改的「採用」）／`vocabulary`（詞彙級別檢查的「套用」） |
| POST | `/api/worksheets/:id/snapshots` | `{ name?: string; base_version_no: number }` | `{ id, version_no, name, created_at }`：把**最新一版**取個名字（為這一版命名；版本本身不變、不寫新版本）。`name` 前後空白會去掉，沒給或空白就用預設「版本 11/25 17:30」（台北時間）；超過 60 字 → 400。409（中文原因）：`base_version_no` 不是最新（之後有新版本，網頁先存好編輯再送）、這一版已經有名字、學習單正在產生、備課對話正在修改這份學習單。別人的學習單 → 404。記 `worksheet_snapshot_saved` |
| PATCH | `/api/worksheets/:id/snapshots/:snapshot_id` | `{ name: string }` | 改名，回 `{ id, version_no, name, created_at }`。空白或超過 60 字 → 400；別人的學習單／沒有這個快照 → 404。記 `worksheet_snapshot_renamed` |
| DELETE | `/api/worksheets/:id/snapshots/:snapshot_id` | – | `{ ok: true }`：只拿掉名稱，**版本不刪**（版本只新增）。別人的學習單／沒有這個快照 → 404。記 `worksheet_snapshot_removed` |
| GET | `/api/worksheets/:id/versions/:version_no/sheet?level&audience` | – | `Sheet`：那一版的學習單，形狀與 `GET /api/worksheets/:id/sheet` 相同；圖片是那一版當時用的圖（`worksheet_versions.pictures`；更早、沒有記錄的版本用現在的圖）。別人的學習單或沒有這一版 → 404；`level` 不在那一版裡 → 400 |
| POST | `/api/worksheets/:id/versions/:version_no/restore` | `{ base_version_no }`（畫面上看到的最新版本） | `{ version_no, from_version_no, worksheet: WorksheetState }`：把整份學習單換成那一版的內容，**寫成新的一版**（`cause = "restore"`，舊版本都還在）。409（中文原因）：還原的就是最新版、內容與現在相同、`base_version_no` 不是最新（之後有新版本）、學習單正在產生、備課對話正在修改這份學習單。別人的學習單／沒有這一版 → 404 |
| GET | `/api/worksheets/:id/sop-sync` | – | `SopSyncPreview`（沒有連結課例 → 409） |
| POST | `/api/worksheets/:id/sop-sync` | `{ confirm: true, keys: string[], sop_version_no, worksheet_version_no?, worksheet_updated_at?, lesson_id? }` | `{ sop_version_no, applied }`。沒有 `confirm: true` → 400；課例／學習單版本或連結與預覽不符 → 409 |
| PUT | `/api/worksheets/:id/link` | `{ lesson_id: number \| null }` | `WorksheetState`：連結既有課例或取消連結（不改課例內容） |
| POST | `/api/worksheets/:id/save-as-lesson` | `{ unit_id, title }` | `WorksheetState`：在這個單元建立新課例，把教材、目標與任務寫成它的第一版 SOP，並連結 |
| POST | `/api/worksheets/:id/checks/vocabulary` | `{ level, target_level? }` | `WsVocabCheck`。詞彙表未匯入 → 409 |
| GET | `/api/worksheets/:id/checks` | – | `WsVocabCheck[]`：每個版本最近一次的結果 |
| POST | `/api/worksheets/:id/checks/:check_id/suggest` | `{ action, words }` | `WsVocabSuggestions`（見「詞彙級別檢查：處理超出級別的字」） |
| POST | `/api/worksheets/:id/checks/:check_id/apply` | `WsVocabApplyRequest` | `WsVocabApplied` |
| GET | `/api/worksheets/:id/export` | `?format=docx\|pdf&level=&audience=&base=` | 檔案本體（`Content-Disposition: attachment`）。`level` 不在這份學習單的版本裡 → 400；`base` 給了疊加式教師版（只限教師版、要是另一個版本，否則 400） |
| GET | `/api/worksheets/:id/export-options` | — | `{activity: boolean}`，同一備課對話是否有已產出的課堂活動或舊教學套件的教學流程 |
| GET | `/api/worksheets/:id/export-bundle` | `?level=&parts=student-docx,teacher-pdf,activity` | 按所選項目下載。可選 `student-docx`、`student-pdf`、`teacher-docx`、`teacher-pdf`、`activity`（Word）。選多項回一個 ZIP；沒有可匯出的活動卻選了它 → 409 |
| GET | `/api/worksheets/:id/thumbnail` | – | 學生版第 1 頁的預覽圖（JPEG，寬 480 px），給「我的作品」的卡片。見「我的作品：卡片預覽」 |

## 兩個入口

- **從課例**（`POST /api/worksheets { lesson_id }`）：伺服器讀最新的 SOP 版本，把教材（`source.kind = "lesson_sop"`，是當時的快照）、目標（`content.objectives`）、任務／暖身／Exit ticket（`brief`）帶進來，並依課例內容給 `suggested`：有教材→「閱讀文本」；SOP 任務的資訊處理功能依規格 §8 對應到學生任務（發現→理解內容、整理→整理／分析資料、分析→推論／預測、比較→比較／分類、創造→寫作）；有暖身→「加入暖身活動」；有目標→「顯示學習目標」；任務裡寫了語言鷹架→「提供句型框架」「提供引導問題」。全部只是建議：`settings` 以它起始，教師可以全部取消。課例不需要先完成任何一步。
- **沒給標題的貼上教材**（`materials::store::title_from_text`）：用第一個非空白行，先拿掉註腳記號（黏在小寫字尾的 1–3 位數字，例如 theory1、上標數字、[3]）。80 字以內整行當標題；更長時用第一句（80 字以內）；再長才在 60 字內的字界截斷加「…」。以前一律截在 60 字，註腳數字也留著（issue #289）。
- **直接使用**：貼上教材即可。`suggested` 只由教材判斷（素材類型：一般文字→「閱讀文本」，數字很多→再加「資料／數據」；其餘給常用的起始值）。學習單預設獨立（`lesson = null`），不會建立課例；之後可用 `link` 或 `save-as-lesson`。
- **四個區塊完全不選也能產生**：每個空的區塊由系統決定（素材類型依教材；學生任務與作答方式由模型依教材設計後回報；產生設定預設「加入暖身活動、顯示學習目標、提供字詞表、提供句型框架」；版本預設一般版，班級特性提到程度落差或教材詞彙偏難時加基礎版）。實際用的設定寫在 `content.chosen`，`chosen.auto` 列出哪些是系統決定的。

## 產生流程

`POST …/generate` 建立一輪（`run_no`）四個工作，依序執行，每個工作是**一次模型步驟**（最多兩次呼叫：第一次＋一次修復）：

| 步驟 | prompt key | 模組 `ai_interactions.module` | 鷹架 | `max_tokens` | 內容 |
|---|---|---|---|---|---|
| `tasks` | `worksheet_tasks` | `worksheet_tasks` | `SC-WS-TASKS` | 1500 + 600 × 段數（3000–6000） | 逐段（或合併段落）的活動區塊：資訊處理功能、學生任務、題目、作答方式、參考答案、逐字依據；每題標 `core`／`support`／`challenge` |
| `warmup` | `worksheet_warmup` | `worksheet_warmup` | `SC-WS-WARMUP` | 2000 | 喚醒背景知識 1–2 個活動＋關鍵字彙（只能從程式算出的候選字挑；級別由 `vocabulary_items` 帶入） |
| `scaffolds` | `worksheet_scaffolds` | `worksheet_scaffolds` | `SC-WS-SCAFFOLDS` | 800 + 350 × 區塊數（2000–5000） | 每個區塊的語言鷹架、教學鷹架，以及**自動加入**的程序鷹架 |
| `exit_ticket` | `worksheet_exit_ticket` | `worksheet_exit_ticket` | `SC-WS-EXIT` | 1200 | 2–4 題：形成性評量＋學生反思或蒐集問題 |

最後一步的工作會維持 `running`（`phase`「正在把結果組合成學習單」）直到新版本存好，所以輪詢看到 `running = false` 時，`GET /api/worksheets/:id` 一定已是新內容。這一步被略過時也一樣（`skip_exit_ticket`：`outcome = "skipped"`，一樣等到存好才結束；進度不列「寫 Exit ticket」）。之後由**程式組裝**（不呼叫模型）：暖身固定在最前、活動區塊依段落順序、Exit ticket 在最後；題號、版本差異、學生版／教師版都由程式決定，存成一個新的學習單版本（`cause = "generate"`）。

- 不選「加入暖身活動」時 `warmup` 步驟為 `skipped`。Exit ticket 預設加入（不是選項），教師之後可以關掉或刪除。
- **版本差異（規格 §5.4）**：三個版本共用同一份目標與核心題（`core`，`levels` = 全部選到的版本）。`support` 題只在基礎版、`challenge` 題只在進階版。鷹架：基礎版顯示全部；一般版顯示程序鷹架＋字詞表、句型框架；進階版只留程序鷹架。開放題的作答行數基礎版 2、一般版 3、進階版 4。教師可以逐題、逐鷹架改 `levels`。
- **份量（規格 §9.2）**：`item_budget` = 主要任務的核心題數。有 `minutes`：扣掉暖身 5 分鐘與 Exit ticket 3 分鐘後，每 2.5 分鐘一題（3–24）。沒有：每段 2 題（4–14）。超過 1.5 倍時先請模型修一次，仍超過由程式刪去多的非核心題與區塊末端的題目（每個區塊至少留一題）。有 `question_count`（老師填的題數，#288）時優先：`item_budget` 就是它，而且要**正好**這麼多。提示詞的最後加一段「教師指定題數」，要求核心題剛好 N 題；段落比 N 多時，相鄰段落合併成一個區塊。核心題太多時，由程式直接刪到 N 題，不另外請模型修（每個區塊至少留一題）。太少，或區塊比 N 多時，請模型修一次。`reasons` 寫「份量：照你填的題數，逐段任務共 N 題核心題（不含暖身與 Exit ticket）。」單一區塊重新產生與依版型產生，都不受題數影響。
- **程序鷹架**：每個區塊至少一個，`auto = true`。模型沒有交出時，程式依作答方式與學生任務產生分步指示（例如有「小組共同完成」就寫明分工步驟），所以一定會有。
- **自動檢查**（移植自 `research/sop-validation/chain/checks.py`）與處理：
  - 標籤只能來自規格集合；全英文（學生看得到的欄位含中日韓文字即不通過）；逐字依據必須是教材的連續片段；選擇題 4 個不重複選項且答案在選項內、是非題答案為 True/False、填空題要有空格；題幹不可含答案；每段都要被涵蓋、區塊依段落順序；區塊數 ≥ 3 時至少 3 種資訊處理功能；暖身關鍵字只能來自候選清單；鷹架不可含答案原文；Exit ticket 2–4 題且兩種用途都有、不重複主要任務的題目。
  - 程式能完全修好的不另外花一次修復呼叫，記為通過並寫明修了什麼（`check_results.checks[].detail` 與 `repairs`）：不逐字的依據改用其中最長、至少 5 個字的逐字片段，沒有就清空（與課例 SOP 的分析一致）；鷹架 target 的寫法差異（`Warm-up`、`warmup`、`b1`、`[B1]`）視為同一個，這次沒有暖身時模型多給的暖身鷹架直接拿掉，重複的 target 只留第一筆；字詞表裡括號中的中文註解拿掉。
  - 其他檢查第一次沒過 → **修復一次**，請求一定不同（temperature +0.4，並附上未通過的項目）。
  - 修復後仍不過 → 不整份擋下：拿掉不合格的部分（不逐字的依據清空、不合格的題目或鷹架移除），記在 `ai_interactions.check_results.repairs`；整個步驟沒有可用內容時，對應區塊留一個空的區塊並在 `message` 說明（例如「暖身沒有產生成功，你可以自己寫，或按重新產生」），其餘步驟照常進行。
  - 輸出會清掉 LaTeX／Markdown 殘留。
- **輸出失控**：模型寫到 `max_tokens` 時該次呼叫為 `blocked`（檢查 `max_tokens`，說明是哪一種：`whitespace` 空白、`repetition` 重複、`long` 單純太長），`ai_interactions.output` 留下 `{ truncated_at_max_tokens, runaway, chars, longest_whitespace, runaway_excerpt }`：模型輸出的頭尾各 1500 字、長串空白縮成「⟨N whitespace⟩」（只有模型輸出，不含輸入的教材；刪除教材時與 `evidence` 一起清掉）。送出的 JSON schema 保持撰寫時的欄位順序（`serde_json` 的 `preserve_order`）：閘道的受限解碼會要模型照 schema 的順序寫欄位，按字母排序時模型會在想結束物件的地方只能寫空白而失控（`docs/llm-eval/worksheet-real/`）。
- 逾時、供應商錯誤、AI 關閉：該步驟 `outcome` = `timeout`／`error`／`disabled`，其餘照上面的方式處理。**任何失敗都不會擋住手動編輯。**
- 每次呼叫各寫一列 `ai_interactions`（輸入快照中的教材只留字數與雜湊）；`WsJob.interaction_id` 指向教師看到的那一次。教師復原一個重新產生的區塊時，記一筆 `teacher_decisions`（`reject`）。
- 伺服器重啟會中斷工作：`queued`／`running` 超過 `8 × AI_TIMEOUT_SECS + 60` 秒的在下次讀取時結束為 `error`。

### 單一區塊重新產生與復原

- `regenerate`：活動區塊＝對那幾段重跑 `tasks`（只要這個區塊）再跑 `scaffolds`；暖身＝`warmup`＋`scaffolds`；Exit ticket＝`exit_ticket`。temperature 依這份學習單先前產生的次數遞增（閘道會快取相同的請求）。
- 取代之前，先把目前的區塊存進 `worksheet_block_history`。`undo` 取回最近一筆**還沒復原的**並在那一列記上 `undone_at`（**不刪除**；可一路復原到最早）。兩者都產生新的學習單版本（`regenerate`／`undo`），所以整份的版本紀錄也還在。詳見「復原與修改歷程」。
- 重新產生失敗時區塊維持原樣，`WsJob.message` 說明原因。

## 結果編修

- 前端直接改 `content` 後 `PUT`（自動儲存，約 1.5 秒）。教師改過 AI 產生的區塊、題目或鷹架時，把該筆的 `origin` 改成 `ai_edited`；自己新增的是 `teacher`。
- 可以改的：所有文字、參考答案、題目與鷹架出現的版本、區塊順序、`enabled`（關掉暖身或 Exit ticket）、刪除任何區塊／題目／鷹架、新增區塊與題目、學習目標、`show_objectives`、標題與檔名。
- `WsItem.answer_format`、`student_tasks`、鷹架的 `kind` 在儲存時由伺服器重新驗證；`WsVocab.level` 一律重新查表。

## 與課例 SOP 的同步（規格 §9.5）

學習單裡改目標或任務**不會**動到課例。`sop_sync.changes > 0` 時前端顯示一行提示；教師按「同步回課例」才呼叫預覽：

```ts
interface SopSyncChange {
  key: string;                              // 例如 "objective:O1"、"block:b2"
  target: "objective" | "task_block";
  action: "add" | "update" | "remove";      // remove：課例裡有、學習單已刪掉（預設不勾）
  label: string; before: string; after: string;
}
interface SopSyncPreview {
  lesson_id: number; sop_version_no: number | null; worksheet_version_no: number; worksheet_updated_at: string;
  changes: SopSyncChange[];
  core_suggestions: [];                     // 預留：「建議補充至單元想法（CoRe）」；這一版永遠是空陣列
}
```

`POST …/sop-sync { confirm: true, keys, sop_version_no, worksheet_version_no, worksheet_updated_at, lesson_id }` 只套用 `keys` 裡的項目，寫成課例 SOP 的**新版本**（只增不改，舊版本仍在）。對應方式：目標以 `sop_id` 對應；活動區塊以 `sop_block_id` 對應，寫回時每一題成為一個 SOP 任務（`text` = 題目，`function` = 區塊的資訊處理功能，三種鷹架各自合併成文字，`origin` 依學習單的 `origin` 轉成 `teacher`／`ai_adopted`／`ai_edited`）。套用後學習單的 `sop_id`／`sop_block_id` 會補上。

預覽從同一個資料庫快照讀取課例與學習單。確認時先鎖學習單、再鎖課例，於鎖內重讀所有權、
課例連結及兩邊版本；不符回 409，請重新預覽。`worksheet_version_no`、`worksheet_updated_at` 與 `lesson_id` 是新增的
確認保護；更新時間也涵蓋未新增內容版本的教材／設定變更。舊客戶端未傳仍相容；新版網頁固定帶入預覽回傳的值。課例版本、學習單對應 ids 與
`worksheet_sop_synced` 研究事件在**同一交易**提交，任一步失敗全部回滾。連結／另存新課例
也使用單一交易，另存失敗不會留下半完成課例、教材或連結。

## 詞彙級別檢查（規格 §9.6 的決定性部分）

```ts
interface WsVocabCheck {
  id: number; level: WsLevel; audience: "student"; target_level: number;
  version_no: number;            // 分析的是哪一個學習單版本
  checked_at: string;
  stale: boolean;                // 學習單在那之後改過
  analysis: VocabularyAnalysis;  // Phase 2.0 的結果：級別分布、分母、超出目標級別的詞與位置、專有名詞／未收錄／複合詞與片語另列、限制、聲明
  lines: string[];               // analysis 中 position.line（從 1）對應的位置說明，例如 "A 暖身 · 字詞表"、"C · 第 4 題"
}
```

分析的文字是**學生版**（該版本實際印出的字）。沒有模型呼叫；級別、版本、分母與限制全部來自 Phase 2.0 的 `vocabulary::analyze`。結果連同學習單版本存進 `worksheet_checks`；之後學習單有新版本，舊結果以 `stale = true` 回傳。這是備課輔助，不是官方評定（`analysis.disclaimer`）。

## 詞彙級別檢查：處理超出級別的字

教師回饋：「針對超出級別的字，讓老師選要提供單字意思，還是換字？」每個超出目標級別的字，教師選一種處理方式：

- **提供字義**（`gloss`）：保留原字，在這一區最後的 **Glossary** 印出「字 (詞性) 中文意思 — 簡短英文解釋」。
- **換字**（`replace`）：題目、選項、作答指示裡**有這個字的每一句**，由模型整句改寫一次（避開這個字、意思不變、只改那個字附近），伺服器逐句檢查；教師看到每一句「改寫前 → 改寫後」，可以逐句取消，套用時照畫面上的句子寫入。
- **不處理**（`leave`）：例如專有名詞，或這節課要教的字。記在這個版本的檢查結果裡，下次分析仍標「已標記不處理」。
- 一次選全部：「全部提供字義」「可以換的全部換字」「全部不處理」「照建議選」。

### 設計決定

- **字義印在哪裡**：每一區最後的 Glossary（表格：Word／Meaning），在題目之後、教師備註之前；學生版與教師版都印，編輯器、備課對話的預覽、DOCX、PDF 一致。不用括號內嵌：會拉長題目與選項（選項長短不一、中文字義可能洩漏答案），也改動分析的文字；不用註腳：DOCX 與 PDF 的產生器都沒有註腳機制，而 Glossary 沿用既有的「Key words」表格與區塊框。Glossary 不計入詞彙級別分析（它解釋字，不是閱讀量）。
- **字義從哪裡來**：大考中心參考詞彙表只有字、級別與詞性，**沒有中文意思**，所以用一次有上限的模型呼叫（所選的字一次送出，最多 20 個）。詞性以詞彙表為準（模型給的不在詞彙表列的詞性裡時改用詞彙表的）；中文意思一定要有中文；英文解釋用到超出目標級別的字（常常就是這個字本身）時由程式拿掉。
- **課文不換字**：學習單的閱讀文本（教材）本身不在學習單內容裡，也不在分析範圍，永遠不會被改。換字也不動：字詞表（這節課要教的字，預設「不處理」）、字庫（字詞表鷹架與題目的 word bank：它們是答案）、調整文本（改寫的課文，T8）、標題與學習目標、圖說、圖像組織的中心詞與格子（預填的示範與參考答案：它們是答案的內容），以及**引號內**的字（「What does "abandon" mean?」是在問這個字本身或引用課文）。這些地方的出現次數列在 `fixed`。圖像組織的標題與標籤（欄名、列名、框名）和表格欄位一樣可以換字。分析讀的是學生版印出的圖像組織：標題、中心詞、標籤與這個版本預填的格子（參考答案只印在教師版，不分析）。課文也有的字（`in_material`）預設建議「提供字義」：換掉題目裡的字，學生回課文就對不上。
- **為什麼整句改寫**：最早的做法是逐字形替換（abandoned → left），用真實模型（gemma）測試時造出不通的英文：「according to the text」→「as said to the text」（according 換了、to 留著）、「might accidentally hurt」→「might by mistake hurt」、「the most accurate summary」→「the most correct short report」。字形替換看不到句子，所以改成把整句交給模型改寫，再由伺服器檢查改寫的範圍與用字，教師逐句確認。
- **版本範圍**：分析是逐版本的。換字改的是這個版本印出的文字；題目與作答指示是幾個版本共用的（T1、T2：同一題在各版問同一件事，只差在支持），所以共用的題目其他版本也會一起改，畫面上有說明；只屬於別的版本的題目、鷹架與分層支持不會動。字義預設只加在分析的版本（例如只給基礎版，對應 T8「難字的意思直接寫在文中」與 V1–V3：關鍵字要少），也可以選「所有印出這個字的版本」。每個版本的字義放在那個版本**第一個印出這個字的區塊**。

### 端點

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| POST | `/api/worksheets/:id/checks/:check_id/suggest` | `{ action: "gloss" \| "replace", words: string[] }`（`words` 是這次檢查 `words[].base`，1–20 個） | `WsVocabSuggestions`。這次檢查已經過期（學習單之後改過）→ 409；字不在這次檢查裡、`replace` 了一個沒有可換位置的字、這些字一共超過 40 句 → 400 |
| POST | `/api/worksheets/:id/checks/:check_id/apply` | `WsVocabApplyRequest` | `WsVocabApplied`（含 `worksheet: WorksheetState` 與重新分析的 `check`）。`base_version_no` 不是最新版本或檢查已過期 → 409（「請重新分析」）；學習單正在產生 → 409；句子和學習單現在的文字對不上 → 409；改寫句沒通過檢查、這一句還有沒選換字的字、選了換字卻沒勾任何一句 → 400 |

```ts
interface WsVocabCheck {            // 既有的檢查結果多了 words（舊的結果沒有，重新分析就有）
  …;
  words?: WsOverLevelWord[];        // 依 analysis.above_target 的順序（級別高的在前）
}
interface WsOverLevelWord {
  base: string; level: number;
  pos: string;                      // 詞彙表印的詞性，"v."、"n./v."；沒有時 ""
  count: number;
  forms: string[];                  // 學習單裡的字形（小寫），依出現順序
  replaceable: number;              // 換字會改到的次數
  fixed: string[];                  // 換字不會動的地方與原因，例如 "A 活動 · 字詞表：字詞表（這節課要教的字）"、"A 活動 · 第 2 題（引號內）"
  in_material: boolean;             // 課文也有
  key_word: boolean;                // 字詞表裡的字
  glossed: string | null;           // 這個版本已經附上的中文意思
  kept: boolean;                    // 教師之前選了不處理
  suggested: "gloss" | "replace" | "leave"; reason: string;
  contexts: string[];               // 最多 3 個上下文（送給模型）
}
interface WsVocabSuggestions {
  action: "gloss" | "replace";
  status: "shown" | "blocked" | "timeout" | "error" | "disabled";   // shown：至少一個字（一句）有建議
  message: string | null;           // 例如「有 1 句這次沒有可用的改寫…，這些地方不會改。」
  interaction_id: number | null;    // 最後一次呼叫
  words: Array<{                    // 依請求的順序
    base: string;
    interaction_id: number | null;  // 寫出這個字建議的那一次呼叫（第二次呼叫補上的是第二次的 id）
    gloss: { pos: string; meaning_zh: string; definition_en: string } | null;
    replacement: string | null;     // 換字：改寫句主要用來代替它的字（提示；在目標級別以內）
    places: string[];               // 換字：有這個字的句子（places[].id）
    notes: string[];                // 程式拿掉的建議與原因（超出級別、不在詞彙表、英文解釋太難、句子都沒有可用的改寫）
  }>;
  places: Array<{                   // 只有換字：每一句，依學習單的順序；兩個所選的字在同一句時是同一筆
    id: string;                     // "p1"、"p2"…（只在這次回應裡唯一）
    field: { block: string;
             part: "title" | "instructions" | "step" | "support" | "prompt" | "option"
                 | "table_heading" | "organizer_title" | "organizer_label" | "hint" | "tier_support";
             id?: string;           // 鷹架或題目的 id
             index?: number };      // 第幾個步驟／選項／欄位／圖像組織的格（section）／支持（從 0）
    place: string;                  // 「A 活動 · 第 1 題」
    start: number; end: number;     // original 在那段文字裡的位置（字元）
    original: string;               // 原句
    bases: string[];                // 這一句要避開的字
    rewritten: string | null;       // 改寫後的整句；沒有通過檢查時是 null（這一句不會改）
    interaction_id: number | null;
    problem: string | null;         // 為什麼沒有可用的改寫
  }>;
}
interface WsVocabApplyRequest {
  base_version_no: number;          // check.version_no
  gloss_scope?: "level" | "all";    // 預設 level
  words: Array<{
    base: string; action: "gloss" | "replace" | "leave";
    gloss?: { pos?: string; meaning_zh: string; definition_en?: string };     // gloss 必填 meaning_zh（教師可以改，也可以不經模型自己寫）
    interaction_id?: number | null; // 這個字的建議來自哪一次呼叫（記 teacher_decisions）
    offered?: number;               // 換字：教師看到幾句有改寫（全部套用＝adopt，取消了幾句＝revise）
  }>;
  rewrites?: Array<{                // 換字：教師勾選的句子，照畫面上的樣子
    field: …; start: number; end: number; original: string; rewritten: string; bases: string[];
  }>;
}
interface WsVocabApplied {
  version_no: number | null;        // 新版本；只有「不處理」時學習單不變，是 null
  glossed: string[]; left: string[];
  replaced: Array<{ base: string; sentences: number; left: number }>;  // sentences：改寫了幾句；left：本來可以換、但沒改（取消或沒有改寫）的句子
  check: WsVocabCheck;              // 套用後重新分析（同一個版本、同一個目標級別）
  worksheet: WorksheetState;
}
```

**學習單內容多了 `blocks[].scaffolds_removed`**（#349；只增不改，沒有時沒有這個欄位，編輯器存檔時原樣送回）：老師在編輯器刪掉的鷹架（`WsScaffold[]`），「恢復」時由前端移回 `scaffolds`，用一般的 `PUT /api/worksheets/:id` 存檔，沒有另外的端點。伺服器只保留與檢查：每區最多 60 個；和 `scaffolds` 用同一套欄位檢查；同一區的 `scaffolds` 與 `scaffolds_removed` 不能有相同的 `id`（400）。它不會被印出、匯出、算進鷹架數量或送給模型；「組合」做出的新學習單不帶它。

**學習單內容多了 `blocks[].glosses`**（只增不改；沒有時沒有這個欄位，編輯器存檔時原樣送回）：

```ts
interface WsGloss { word: string; pos: string; meaning_zh: string; definition_en: string;
                    levels: WsLevel[]; origin: "teacher" | "ai" | "ai_edited"; }
// WsSheetBlock.glosses?: Array<{ word, pos, meaning_zh, definition_en }>   這個版本要印的，印在區塊最後
```

儲存時驗證：每區最多 30 筆，`word` ≤60、`pos` ≤20、`meaning_zh` ≤60（必填）、`definition_en` ≤200，同一區同一個字只能一筆，沒有任何版本的那一筆拿掉。編輯器在 Glossary 每一筆旁有「移除」（只從目前顯示的版本拿掉）。重新產生區塊時 Glossary 不保留（字可能已經不在了；「復原上一版」可以拿回來），逐區修改的「採用」會保留。

### 套用

換字的每一句先檢查：`field` 指向這個版本印出、而且換字可以改的文字，`start..end` 的文字和 `original` 完全一樣（否則 409），`rewritten` 再跑一次下面的改寫檢查（不通過 400），句子裡每個要避開的字都選了換字。同一段文字的幾句從後往前換，不能重疊。

一個交易裡：鎖住學習單 → 確認最新版本仍是 `base_version_no` → 每個改到的區塊先存進 `worksheet_block_history`（附上那個字的建議呼叫，教師「復原上一版」時記一筆 `teacher_decisions` reject）→ 新版本（`cause = "vocabulary"`）→ 決定與紀錄。之後用同一個版本與目標級別重新分析，回傳新的結果：換掉的字不見了，提供字義的字標「已提供字義」，不處理的標「已標記不處理」。所以「復原上一版」照常逐區可用，`base_version_no` 的 409 也和編輯器一致。

### 模型呼叫

| action | prompt key／`ai_interactions.module` | 鷹架 | schema | `max_tokens` |
|---|---|---|---|---|
| `gloss` | `worksheet_vocab_gloss` | `SC-WS-VOCAB` | `glosses`：每字一筆（min = max = 字數），依序 `word`（enum：所問的字）、`pos`（≤12）、`meaning_zh`（≤30）、`definition_en`（≤120） | 300 + 120 × 字數 |
| `replace` | `worksheet_vocab_replace` | `SC-WS-VOCAB` | 先 `words`：每字一筆，依序 `word`（enum）、`replacement`（≤40，主要的代替字，只當提示）；再 `sentences`：每句一筆（min = max = 句數），依序 `id`（enum：p1…）、`rewritten`（≤ 原句長度 + 60） | 300 + 40 × 字數 + Σ(40 + 句長 ÷ 2)，最多 8000 |

- 每個字一筆陣列項目（gemma 想換行時會提早結束字串）；字串與陣列都有上限；欄位依寫出順序。
- 送出的是字、級別、詞彙表詞性、學習單裡的字形與最多 3 個上下文；換字再加上每一句（id、位置、要避開的字、原句）。不送整篇課文；輸入快照裡上下文與句子只留字數與雜湊。
- **句子怎麼切**：換字可以改的每一段文字（區塊標題、作答指示、步驟、鷹架、題目、選項、表格欄位、圖像組織標題與標籤、提示、分層支持），從這個字往前找到上一個句尾（. ! ? 後面接空白）或換行，往後到自己的句尾（含後面的引號、括號）或換行；選項這類沒有句號的就是整段。引號內的出現不算。
- 第一次呼叫沒交出某些字、或那些字的建議全部不合格（超出級別、不在詞彙表、缺字形）→ 再呼叫一次（temperature +0.4，附上問題），只補上缺的字；兩次都有的以第一次為準。同一份學習單再次請求建議時 temperature 依次數遞增，提示也註明第幾次（閘道會快取相同的請求）。
- **改寫檢查**（`check_rewrite`，建議時與套用時各跑一次）：
  - 一行英文、和原句不同；要避開的字不能再出現（引號內的除外）。
  - 每個**新加**的字都要在詞彙表、在目標級別以內（含片語與連字號詞的每個部分）；原句本來就有的字（包括未收錄的字、專有名詞、其他超出級別而沒選換字的字）可以留著。
  - 改動要局部：以字為單位比對（LCS），每個要避開的字最多改掉原句 2 個字、加入 3 個字（另加 1）；每一段改動都要在這個字前後 3 個字以內。整句改寫、改到遠處的句子不採用。
  - 不通過的句子在 `places[].problem` 說明，第二次呼叫只補上缺的；兩次都沒有的句子不改。

### 教師的決定（研究用）

- 有模型建議的字寫 `teacher_decisions`（`ai_interaction_id` = 這個字的 `interaction_id`，`item_index` = 模型輸出中這個字的位置）：照建議 → `adopt`（換字：教師看到的改寫句全部套用，`reason_note` 記「換字 abandon（套用 3／3 句）」）；改了中文意思、或換字取消了幾句 → `revise`（`revised_content` 是改後的字義，或套用的句子以「 / 」連起來）；請了建議卻改選別的處理方式或不處理 → `reject`。不必另外呼叫 `POST /api/ai/:id/decision`。
- 每次套用寫一筆 `usage_logs`：`worksheet_vocabulary_applied`，payload `{ worksheet_id, check_id, level, target_level, base_version_no, version_no, gloss_scope, words: [{ base, level, action, … }] }`（只有字與選擇，不含學習單文字）。沒有模型呼叫的選擇（不處理、自己寫的字義）只在這裡。

### 假模型標記

| 標記（出現在送出的上下文裡） | 效果 |
|---|---|
| `FAKE_VOCAB_OVER` | 每個字的提示字是詞彙表外的字 → 被拿掉並寫在 `notes`；第一句的改寫用了第 6 級的字 → 不採用 |
| `FAKE_VOCAB_WHOLE` | 第一句改寫成另一句話 → 改動太多，不採用 |
| `FAKE_VOCAB_HARD_DEF` | 英文解釋用到這個字本身 → 英文解釋被拿掉 |
| `FAKE_VOCAB_MISSING` | 第一次呼叫少最後一個字（字義）或最後一句（換字），第二次補上 |

假模型的改寫：先整個換片語（according to → based on、an enormous → a huge），再換字形（abandoned → left…）。

### 真實模型可能的困難（給測試 gemma 的人）

- 局部改寫：模型可能把整句重寫或順手改別的字，這些會被「改動太多／改到較遠的地方」拿掉；局部規則（每個字改 2 加 3、前後 3 個字）是依目前的例子定的，真實測試後可能要調。
- 語序：「accidentally hurt」→「hurt … by mistake」需要把片語移到句尾，這在規則內（插入點在 3 個字以內）；更遠的移動會被拒絕，那一句就不改。
- 意思漂移：「accurate summary」→「correct short report」這類在級別上合格、改動也小，伺服器擋不住，只能靠教師逐句看改寫前後時取消。
- 在目標級別（例如第 4 級）以內找到意思相同的說法不一定做得到，常見結果是句子沒有可用的改寫；這時改用提供字義。
- 中文意思要符合上下文的詞義（例如 bank 是銀行還是河岸）；詞彙表不分詞義，伺服器只能檢查有沒有中文。
- 英文解釋常常用到這個字本身或更難的字，會被拿掉，只剩中文。

## 匯出

`GET …/export` 由後端即時產生並串流回瀏覽器（不經物件儲存）：

- 沒有內容可印的區塊（例如某一步沒有成功而留下的空區塊，只有標題與 `message`）不會出現在投影、DOCX 與 PDF，後面的區塊字母依序遞補；編輯器仍顯示它與說明，並註明「印出與匯出時會略過」。只有作答指示的區塊（例如討論活動）照常印出。
- **DOCX**：直接寫 WordprocessingML（`zip` crate），段落、編號、表格、作答線皆為 Word 原生物件，可編輯。
- **PDF**：純 Rust 產生，字型子集化後內嵌。內嵌的拉丁字型是 Libertinus Serif（OFL，來自 `typst-assets` crate）；中文字由 `WORKSHEET_CJK_FONT`（或映像檔內建的中文字型）提供。學習單含中文而環境沒有中文字型時回 409，請教師改用 DOCX。
- 檔名：`<filename>_<版本>_<學生版|教師參考版>.<副檔名>`（RFC 5987 `filename*`）。教師參考版在每題下方印參考答案與依據，並印 `teacher_notes`。

## 測試用假模型（`AI_PROVIDER=fake`）新增的標記（寫在教材文字裡）

| 標記 | 效果 |
|---|---|
| `FAKE_WS_CJK` | `tasks` 第 1 次有一題題目含中文；修復後改正 |
| `FAKE_WS_CJK_ALWAYS` | 兩次都含中文 → 該題被拿掉 |
| `FAKE_WS_BAD_LABEL` | `tasks` 第 1 次用了表外的學生任務標籤；修復後改正 |
| `FAKE_WS_SPLICE_ALWAYS` | `tasks` 有一筆依據以「...」拼接、沒有 5 個字以上的逐字片段 → 依據被清空（不需修復呼叫） |
| `FAKE_WS_WARMUP_BLOCK` | `warmup` 兩次都不合格 → 暖身區塊留空並附說明 |
| `FAKE_WS_NO_PROCEDURAL` | `scaffolds` 不交程序鷹架 → 由程式補上 |
| `FAKE_WS_LEAK` | `scaffolds` 第 1 次有一個鷹架含答案原文；修復後改正 |
| `FAKE_WS_TARGET_ALIAS` | `scaffolds` 把 target 寫成 `Warm-up`／`b1`，沒有暖身時還多給一筆 `warmup` → 由程式對應，不需修復 |
| `FAKE_RUNAWAY` | 每一步第 1 次都寫到 `max_tokens`（物件寫到一半後一直輸出空白）；修復呼叫正常 |

既有的 `FAKE_TIMEOUT`、`FAKE_ERROR`、`FAKE_REFUSAL`、`FAKE_BLOCK`、`FAKE_SLOW` 照舊（對四個步驟都有效）。

## usage_logs 新事件

`worksheet_created`、`worksheet_generated`、`worksheet_block_regenerated`、`worksheet_block_undone`（含復原採用：`proposal_id`、`undone_version_no`、`pictures_reverted`）、`worksheet_sop_synced`、`worksheet_linked`、`worksheet_vocabulary_checked`、`worksheet_vocabulary_applied`、`worksheet_exported`（payload 只有 id、版本、格式等，不含內容）。`worksheet_generated` 與 `worksheet_block_regenerated` 另有 `core_used`（這次有沒有帶入單元想法；不記回答內容）。

## 前端

- `/prep`「我的作品」：一份清單，依 `updated_at` 新到舊，含每一次備課對話（連到 `/prep/:id`）和不屬於任何備課對話的獨立學習單（`prep_session_id` 為空，連到 `/worksheets/:id`，可刪除）；屬於備課對話的學習單不另列。社群打開時，有內容的學習單（備課對話則是卡片上的那份）另有「分享」／「已分享」（見 docs/COMMUNITY.md「分享什麼」）。上方篩選晶片「全部／學習單／課堂活動／問 Manna」（單選，記在 `?type=worksheet|activity|ask`；學習單包含 kind 為 worksheet、comprehension、tiered、kit、assessment、revise 的備課對話與獨立學習單；問 Manna 包含最後一輪是 chat 或舊的 ask 的備課對話）。`/worksheets`（清單）轉到 `/prep`；已沒有「直接做一份」的表單，新的學習單一律從首頁的備課開始（`POST /api/worksheets` 仍供課例頁「產生學習單」使用）。`/worksheets/:id`：還沒產生過→設定頁（教材在左、四個區塊在右）；產生過→結果頁（版本分頁、學生版／教師參考版、區塊工具）。`/worksheets/:id/check`：詞彙級別檢查。課例頁的「產生學習單」會建立並開啟一份連結這個課例的學習單。
- 教材欄是一個可替換的插槽（`materialPane`）：這一版放唯讀的教材檢視；教材庫分支的 `MaterialViewer`（含註記）之後接在同一個位置。

---

# Phase 2.4：語意索引與混合檢索

以下為**新增或變更**；未提到的端點維持原樣。Migration `0011_embeddings.sql`。評估見 [`RETRIEVAL_EVAL.md`](RETRIEVAL_EVAL.md)。

## 重點

- 知識庫條目可以建立**語意索引**（embedding 向量）。檢索時同時用原本的關鍵字（英文詞＋中文二字組）與語意相似度排序，再合併（混合檢索）。英文教材或目標因此也找得到中文條文；只用關鍵字時一條都找不到。
- **語意索引是加分，不是依賴**：沒設定模型（`EMBEDDING_PROVIDER=none`，預設）、模型逾時或出錯、條目還沒建索引時，一律退回只用關鍵字，AI 功能、匯入與啟動都不會因此失敗或變慢超過查詢逾時（預設 2.5 秒）。
- 過濾條件不變：學校類型（含 `both`）、`kind`、`stage`、`subject`、只取未停用的最新版本，都在排序**之前**套用；語意相似度只在這些候選內排序。
- 條文仍一律由資料庫依代碼帶出；模型只能引用檢索清單中的代碼（[LLM_VALIDATION.md](LLM_VALIDATION.md)）。語意索引只改變「哪些條目進清單、排第幾」。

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

- 課綱條目：`科目｜學習表現或學習內容｜類別名稱：條文`，例如 `英語文｜學習表現｜語言能力（讀）：<條文>`。**不含代碼**：代碼對模型只是符號，精確代碼查詢另有 `by-code`。四種寫法的比較見 RETRIEVAL_EVAL.md。
- 其他條目（文法、SIOP 等）：`標題：內容`。超過 2,000 字的截斷。
- 教師備課經驗（`teacher_cases`）沒有向量，只用關鍵字參與排序。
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

## 平台教材的語意索引

平台教材（`scope = platform`、`purpose = material`、有文字）另外建立索引，供教材搜尋找出內容相近的教材（`docs/SEARCH.md`「語意搜尋」）。**老師自己的教材不建索引**，也不會送到嵌入服務。

- `material_chunks`：每份教材切成約 600 字的段落（`start_char`、`char_len` 是字元位置），每段一個向量；`material_embedding_state`：每份教材的 `model`、`dims`、`content_hash`（版本標記、標題、類別、全文的 SHA-256）、`chunk_count`。刪除教材時一併刪除。沒有向量索引，精確掃描（約一千五百列）。
- 觸發：啟動時、管理員新增或修改（標題、類別、標籤）平台教材之後、平台教材 OCR 完成之後、知識庫頁的「建立語意索引」（`rebuild`，`force` 同時重做教材）。和知識庫共用同一個「一次只跑一個」的背景工作，知識庫先、教材後；每份教材一個交易（刪舊段落、寫新段落、更新狀態），每批 32 段，失敗重試 2 次；連續 3 份失敗就停下，錯誤記在 `embedding_jobs`，下次從沒做完的繼續。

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
  materials: {                   // 平台教材的語意索引
    platform_materials: number;  // 有文字的平台教材（purpose = material）
    embedded: number;            // 有目前模型索引的
    chunks: number;              // 它們的段落數
    job: { …同上，total／embedded 以教材份數計 } | null;  // 最近一次教材的建立
  };
}
```

`usage_logs` 新事件 `knowledge_embeddings_rebuild`：`{ force, model }`。

### 教師端變更

- `GET /api/knowledge/curriculum`：有 `q` 時用混合檢索；回應多 `method: "keyword" | "hybrid"`，每筆多 `similarity?`（hybrid 才有）；`score` 仍是關鍵字分數，只靠語意找到的條目為 0。`ranked` 在 hybrid 時為 `true`。沒有 `q` 時照舊依代碼列出。
- `POST /api/lessons/:id/suggestions`：檢索改為混合（範圍不變，`RAG_TOP_K` 筆）；`input_snapshot.retrieval` 多 `method`、`fallback_reason`，每筆多 `similarity`。有設定模型且條目有索引時，幾乎一定會取回條目（語意相似度沒有門檻，理由見 RETRIEVAL_EVAL.md），所以「知識庫查無」主要剩在沒有索引、關鍵字也找不到時。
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
| `link` | （網址） | 2,000 字元 | 只存網址、標題、來源說明；**不抓取網頁** |

- 每位教師：檔案合計 1 GB、教材 300 份（任何類型）。上傳時同時最多處理 2 個（其餘排隊）。
- 先看副檔名，再看檔頭（magic bytes）：副檔名對但內容不符（例如改名的執行檔、叫 `.png` 的 HTML）→ 400。`.doc`、`.ppt`、`.svg`、`.html` 等一律不收。
- 同一位教師重複上傳同一個檔案（SHA-256 相同）→ 409，訊息說已經在哪一份。
- 回應的 `Content-Type` 由伺服器依副檔名決定，並一律加 `X-Content-Type-Options: nosniff`、`Content-Security-Policy: default-src 'none'; sandbox`、`Cache-Control: private, no-store`；文件以下載（attachment）回應，圖片與影音以 inline 回應。

## 文字擷取與段落

- **TXT**：UTF-8（含 BOM）、UTF-16（有 BOM）、Big5；分段規則與貼上的文字相同。
- **DOCX**：讀 `word/document.xml` 的每個段落（含表格內的段落與文字方塊），依文件順序；追蹤修訂中刪除的文字不算；tab 與換行視為空白。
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
| PUT | `/api/materials/:id` | `{ title?, source_note?, text?, url? }` | `MaterialDetail`。`text` 只限貼上的教材（不能改成空白：不要了請刪除），`url` 只限網址教材 |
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
- 沒有文字的教材（圖片、影音、網址、掃描的 PDF）可以是第 1 步的教材，但請 Manna 分析時回 400「這份教材沒有可以讀的文字…」。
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
- **課例第 1 步**：貼上文字、從教材庫選、上傳檔案；有教材時可修改（貼上的）、換一份、從這個課例移除；教材被刪除時顯示「教材已刪除」。

---

# Phase 2.5：我的學習單版型

以下為**新增**；既有端點只多了選填欄位。Migration `0012_worksheet_templates.sql`。依據：`docs/WORKSHEET_TEMPLATE_PROBE.md` 與 `research/worksheet-template/probe.py`：v4 抽版型（兩次呼叫）與 gen2 照版型產生（每個區塊一次呼叫）的 prompt 與 schema，加上這裡寫的修改（`needs_external_material`、區塊上限 16 等）。

教師上傳一份自己做過的學習單，Manna 抽出它的設計，存成**版型**。教師檢查、修改後儲存。為新的一課做學習單時選這個版型，Manna 就照它產生；之後的編修、檢查與匯出都和一般學習單一樣。

## 資料

- `worksheet_templates`：`id`、`teacher_id`（只有擁有者能存取）、`title`（≤200）、`status`（`extracting`｜`ready`｜`failed`）、`error`（失敗原因，中文）、`source_material_id`（教材庫教材；刪除教材時變成 null）、`created_at`、`updated_at`。另有內部欄位 `extract_run`、`extract_started_at`，用來處理重試與伺服器重啟。
- `worksheet_template_versions`：只增不改，`(template_id, version_no)` 唯一，`content`（`WsTemplate`），`origin`（`ai`｜`teacher`）。版型目前的內容就是最新版本。
- **刪除版型是真的刪除**：版型與所有版本都刪掉。用過它的學習單保留內容，只是 `template` 變成 null。為它上傳的學習單（範例）沒有其他版型在用時一起真的刪除（見「我的範本：刪除範本連同原檔」）。
- `worksheets` 新增 `template_id`（刪除版型時變成 null）與 `template_version_no`。
- `prompt_versions` 新增 `worksheet_template_outline`、`worksheet_template_details`、`worksheet_template_section`。`scaffolds` 新增 `SC-WS-TPL-EXTRACT`、`SC-WS-TPL-GEN`。
- `worksheet_jobs.step` 新增 `template`（見「照版型產生」）。

## 型別

```ts
interface WsTemplate {
  worksheet_kind: string;                       // 例如「課文深度閱讀」（≤200）
  instruction_language: "英文" | "中文" | "中英並用";
  header_fields: string[];                      // 例如 ["Name","No","Class"]（≤20 個，每個 ≤100）
  shows_objectives: boolean;
  includes_passage_text: boolean;
  sections: WsTemplateSection[];                // 1–12 個
  generation_options: string[];                 // 只能用「產生設定」的固定標籤
  style_notes: string[];                        // 0–8 條，每條 ≤200
}
interface WsTemplateSection {
  id: string;                                   // "s1"、"s2"…，編修時不變；新增的區塊可送空字串，由伺服器配 id
  title_pattern: string;                        // 1–200 字，可有 [n]、[主題] 這類佔位符
  purpose: string;                              // ≤300
  block_kind: "warmup" | "activity" | "exit_ticket";
  per_paragraph: boolean;                       // 新教材的每一段各做一次
  student_tasks: string[];                      // 只能用「學生任務」的固定標籤
  answer_formats: string[];                     // 只能用「作答方式」的固定標籤
  item_count: number;                           // 1–12
  text_scope: string;                           // ≤100，例如「逐段」「全文」「課文外」
  scaffolds: string[];                          // 只能用規格 §3 的鷹架種類（語言、教學、程序三類）
  supports?: WsTemplateSupport[];               // 0–6 個，原學習單在這一區印出的提示框，依原本順序；沒有時不出現（見「提示框」）
  instruction_style: string;                    // ≤200
  item_patterns: string[];                      // 0–6 條，每條 ≤300；只有有題號的題目，句型框架不算
  needs_external_material: boolean;             // 需要教師另外提供的影片、錄音、圖片或另一篇文字
}
interface WsTemplateSupport {
  heading: string;                              // 1–60 字，原學習單上的標題，逐字（例如 "Directions"、"Sentence Frame for Sharing"）
  role: "directions" | "sentence_frame" | "sharing_frame" | "word_bank" | "hints" | "guiding_questions" | "example";
  pattern: string;                              // ≤300，內容的通用樣式（佔位符與空格），可以是空字串
}
interface WsTemplateSummary {
  id: number; title: string; status: "extracting" | "ready" | "failed"; section_count: number;
  source_material: { id: number; title: string } | null;
  version_no: number | null;                    // 還沒有任何版本（讀取中或失敗）時是 null
  updated_at: string;
}
interface WsTemplateDetail extends WsTemplateSummary { error: string | null; content: WsTemplate | null; }
```

既有型別的變更：

```ts
interface WsBlock { /* …既有欄位… */ template_section_id: string | null; }   // 照版型產生的區塊：來自哪個 section
interface WorksheetMaterial { source: { kind: "pasted" | "lesson_sop" | "library"; /* … */ } }
interface WorksheetState { /* … */ template: { id: number; title: string; version_no: number } | null; }
interface WsJob { step: "tasks" | "warmup" | "scaffolds" | "exit_ticket" | "template"; /* … */ }
```

## 端點（皆需登入；只能存取自己的版型，其他人的 id 回 404）

| Method | Path | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/worksheet-templates` | – | `{ templates: WsTemplateSummary[] }`，依建立時間新到舊 |
| POST | `/api/worksheet-templates` | `{ material_id: number, title?: string }` | 202 `WsTemplateDetail`（`status: "extracting"`） |
| GET | `/api/worksheet-templates/:id` | – | `WsTemplateDetail`（輪詢用） |
| PUT | `/api/worksheet-templates/:id` | `{ title?: string, content?: WsTemplate }` | `WsTemplateDetail`。有 `content` 且與最新版本不同才新增一個版本（`origin = "teacher"`）。讀取中 → 409；`failed` 時送 `content` → 409（只能改名稱或重試） |
| POST | `/api/worksheet-templates/:id/retry` | – | 202 `WsTemplateDetail`。只有 `failed` 可以（其他 → 409）；原本的教材已刪除 → 400 |
| DELETE | `/api/worksheet-templates/:id` | – | `{ ok: true }`（真的刪除；範例的原檔刪不掉時 503，什麼都不刪。見「我的範本：刪除範本連同原檔」） |

**驗證（400，訊息為中文）**

- `POST`：`material_id` 必須是自己教材庫裡、已擷取到文字（`text_status = ready`）的教材。不是自己的或不存在 → 「找不到這份教材。」；圖片、影音、網址 → 「這份教材沒有文字可以讀…」；掃描檔或讀不出文字 → 「這份檔案讀不到文字（可能是掃描檔）…」；文字超過 30000 字 → 400（不像是一份學習單）。`title` 選填（≤200）；沒給時是教材標題＋「版型」。
- `PUT`：`title` 不可空白、≤200。`content` 依上面型別的規則檢查（提示框：最多 6 個、標題不可空白且 ≤60、樣式 ≤300、`role` 只能是上面七個值）：標籤不在固定集合內（包含「課綱議題」「SDGs」「SEL」「探究」「高層次思考」「專題任務」「合作活動」）、題數不在 1–12、區塊數不在 1–12、id 重複、長度超過 → 400，訊息會指出是第幾個區塊。重複的標籤會被去掉，順序照送來的。`block_kind` 不是三個值之一 → 400（「請求內容格式不正確…」）。

## 抽版型（背景工作）

1. **呼叫 A（大綱）** `worksheet_template_outline`：結構化大綱 `{ title_pattern, per_paragraph }[]`，加上表頭資訊（`worksheet_kind`、`instruction_language`、`header_fields`、`shows_objectives`、`includes_passage_text`）。規則照 probe v4：區塊內的小步驟不另列；逐段重複的區塊只列一次；學生版與教師版只算一次；只用佔位符；不寫人名、學校、出版社或班級。第 2 版：區塊裡有標題的提示框（Directions、Sentence Frame for Sharing…）屬於那個區塊，不另列。第 3 版（`0060_objectives_not_items.sql`）：學習單最上方的學習目標（Content／Language Objective、I can …、I will …）不是區塊，`shows_objectives` 設為 true，也不併進第一個區塊。`max_tokens` 2000。
2. **呼叫 B（細節）** `worksheet_template_details`：`sections` 的 `minItems = maxItems =` 大綱項數，另有 `generation_options` 與 `style_notes`。比 probe 多了 `needs_external_material`：需要學習單本身課文以外的影片、錄音、圖片或另一篇文章時為 true。第 3 版多了 `supports`（在 `item_patterns` 之前寫）：見「提示框」。第 4 版：學習目標不屬於任何區塊（不寫成題型樣式、不算題數、不因它選學生任務）；只有原學習單真的有自我評量（勾選的檢核表或 can-do 方框、1–4 分自評、反思自己的學習）才標「自我評量」，複習概念或內容的填空題是「理解內容」或「字彙練習」。`max_tokens` 5000。
3. schema 的欄位照撰寫順序（閘道依 schema 順序輸出；字母順序曾造成輸出空白失控）。
4. 任一次呼叫寫到 `max_tokens`、輸出讀不懂，或細節數量和大綱不同時，**重試一次**，temperature +0.4（0.2 → 0.6；閘道會快取相同的請求）。還是失敗，或逾時、供應商錯誤：`status = "failed"`，`error` 寫中文原因，教師可以按「重試」（`POST …/retry`）。
5. 伺服器整理結果：配 section id（`s1`…）；`item_count` 限制在 1–12；拿掉固定集合以外的標籤；最多 12 個區塊；`text_scope` 明確指定某一段或某幾段（例如「第 2 段」「Paragraphs 2–3」「P4」）時，`per_paragraph` 改成 false。各文字欄位截到上限長度。提示框：`role` 不在七個值內的拿掉，沒有標題的用 role 的預設標題（Directions、Sentence Frames、Sentence Frame for Sharing、Word Bank、Hints、Guiding Questions、Example），`scaffolds` 補上提示框對應的鷹架種類。`item_patterns` 裡帶標籤的提示框（「Directions: …」「Sentence Frame for Sharing: …」，標籤當標題）與句型框架（招呼語開頭、有空格的分享句型，或用學生口吻、只有空格的句型）移出題型樣式，成為分享句型（或句型框架）提示框的 `pattern`（沒有這個提示框時加一個；原本一個提示框都沒有時，先加 `scaffolds` 第一個種類的提示框，因為舊做法會印它）；題型樣式原本一題一條（條數＝`item_count`）時，`item_count` 跟著減少。
6. 存成第 1 版（`origin = "ai"`），`status = "ready"`。
7. 每次呼叫一列 `ai_interactions`（`module` = prompt key）。輸入快照裡的學習單文字只留字數與雜湊。
8. 伺服器重啟會中斷工作：`extracting` 超過 `6 × AI_TIMEOUT_SECS + 60` 秒的版型，下次讀取時改成 `failed`（「這次讀取中斷了…請按「重試」」）。

一份學習單的抽取大約 15–25 秒（兩次呼叫）。前端每 3 秒輪詢 `GET …/:id`。

## 用版型建立學習單

`POST /api/worksheets` 新增兩個選填欄位：

- `template_id`：必須是自己的、`status = "ready"` 的版型，否則 400。學習單記下 `template_id` 與版型目前的版本號。
- `material_id`：自己教材庫裡、有擷取文字的教材，否則 400。它就是這份學習單的教材，優先於貼上的 `material`（這時貼上的文字不會存進教材庫）。有 `lesson_id` 且課例 SOP 有教材時，仍以課例的教材為準。教材來源記為 `source.kind = "library"` 與它的 `material_id`，並以 `material_links` 連到這份學習單（教材庫顯示的使用次數會加一）。

**設定**：有版型時，`settings`（以及 `suggested`）以版型預填：`student_tasks` 與 `answer_formats` 是各區塊的聯集；`generation` 是版型的 `generation_options`；`shows_objectives` 為 true 時加「顯示學習目標」，false 時拿掉。素材類型、版本與時間沿用原本的建議。教師之後仍可修改。

`PUT /api/worksheets/:id` 新增 `template_id?: number | null`：

- 給數字：同樣的檢查（不是自己的或不是 `ready` → 400），記下版型目前的版本號，並依版型重新算 `settings`（同一個請求也送了 `settings` 時，以送來的為底再套用版型）。
- `null`：不再使用版型，`settings` 不變。
- 產生中送 `template_id` → 409。

## 照版型產生

`POST /api/worksheets/:id/generate`（既有端點）遇到有版型的學習單時，不跑 tasks／warmup／scaffolds／exit_ticket 四步，改成一個 `step = "template"` 的工作：

- 用版型的**最新版本**，並把 `template_version_no` 更新成這個版本。單一區塊重新產生則用學習單記下的版本，所以同一份學習單的各區塊來自同一個版本。
- **展開**：每個 section 一個區塊；`per_paragraph` 的 section 依新教材每一段各一個區塊（`paragraph_ids = [那一段]`，標題寫出段號：`[n]` 換成段號，標題裡沒有段號時前面加 `Paragraph n:`，指示語言為中文時加「第 n 段：」）。**總數上限 16 個區塊**：依序展開，展開某個逐段 section 會超過 16 時，那個 section 改成對全文只做一次，並在 `content.notices` 說明原因。
- **每個區塊一次呼叫**（`worksheet_template_section`，`max_tokens` 2500），最多同時 3 個。prompt 照 probe gen2，內容有：版型的整體資訊（`worksheet_kind`、`instruction_language`、`style_notes`）、目標 section、要涵蓋的段落（逐段時）、已完成區塊的標題、加了段落標記（`[第 n 段]`）的教材。輸出 `{ title, instructions, scaffold, items[{ answer_format, prompt, options, answer }] }`。
- **檢查**：作答方式只能用固定標籤；選擇題至少 2 個不重複選項，答案必須是其中之一（模型只寫字母 A、B… 時換成該選項）；配對題至少 2 個選項；題幹不可直接含答案；至少要有 1 題；題目照抄學習目標 → `not_a_copy_of_objective`（見「學習目標不是題目」）。題目超過 `item_count` 時由程式只留前面幾題（不另外花一次呼叫）。答案是教材裡至少 5 個字的連續原文時，記為該題的 `evidence`（教師參考版會印出依據）。指示語可以是中文（由版型的 `instruction_language` 決定），所以這裡不做「全英文」檢查。
- 輸出失控、讀不懂或沒通過檢查時**重試一次**（temperature +0.4，附上沒通過的項目）。還是失敗的區塊保留下來（標題、`student_tasks`），沒有題目，`message` 說明原因；其他區塊照常產生。工作的 `message` 會寫有幾個區塊沒有成功。
- **需要教師提供素材的 section**（`needs_external_material = true`）：prompt 禁止寫出或編造任何素材（名稱、網址、作者、內容），題目只留空位；檢查會拿掉含網址或影片網站的欄位與題目。區塊的 `message` 一律是「這一區需要你提供素材（例如影片或另一篇文章），Manna 不會自己編造。」，`paragraph_ids` 是空的。呼叫失敗時程式放一題空位題（「放上你提供的素材後，在這裡寫題目。」）。
- **對應到 `WsBlock`**：`block_kind` → `kind`；`title`、`instructions` 照輸出；`student_tasks` 照 section；題目 `origin = "ai"`、`levels` = 這次產生的所有版本；`answer` 只在教師參考版；每個提示框成為一個鷹架，依版型的順序，`heading` 是原學習單的標題（見「提示框」）；section 沒有提示框（提示框出現以前讀的版型）時，`scaffold` 文字成為一個鷹架，種類是 section 的第一個 `scaffolds`（沒有時是語言鷹架「引導問題」；程序鷹架的文字依行拆成 `steps`），沒有 `heading`；文字是空的就不加；`teacher_notes` = section 的 `purpose`；`template_section_id` = section 的 `id`。不另外加程式自動產生的程序鷹架。
- **一份學習單一個用語**：各區塊是分開同時寫的，看不到彼此，所以同一個概念的不同說法（目前是 informative／expository／informational 加 writing、text、essay、paragraph… 這一組）由程式統一：整份學習單混用時，用版型裡出現的那個詞，版型沒有就用教材的，都沒有就用學習單裡用得多的（同樣多時用先出現的），其他的換掉（保留字首大寫；不改教材的引文 `evidence`）。單一區塊重新產生時，跟著其他區塊用的詞。`worksheet_template_section` 第 5 版也寫明這條規則。

### 提示框

原學習單在一個區塊裡常有幾個有自己標題的部分，例如「Directions」（祈使句的作答步驟）與「Sentence Frame for Sharing」（口頭分享用、以 Hi! 開頭的句型）。它們是鷹架，不是題目，也各有用途。

- **抽版型**：每個這樣的部分是 section 的一個 `supports`（`heading` 逐字照抄原學習單、`role`、`pattern`），依原本順序。七種 `role` 與印出的鷹架種類：`directions` → 程序鷹架「清楚的分步指示及完成順序」；`sentence_frame`、`sharing_frame` → 語言鷹架「句型框架」；`word_bank` → 「字詞表」；`hints` → 「提示與追問」；`guiding_questions` → 「引導問題」；`example` → 「作答示例」。句型框架（包括 Hi! 開頭的分享句型）一律是提示框，不是題型樣式，也不算進 `item_count`（伺服器另外檢查，見「抽版型」第 5 點）。教師的編輯頁在「看 Manna 讀到的細節」列出提示框；改版型時原樣保留。
- **產生**：section 有提示框時，輸出沒有 `scaffold`，改成 `supports`：`minItems = maxItems =` 提示框數，每項 `{ heading（只能是這個 section 的標題之一）, lines[] }`，寫在 `items` 之前。輸出依標題對回版型的提示框（標題對不上時依位置），每個提示框成為區塊的一個鷹架，順序與標題照版型。`directions` 是一行一步的祈使句（不得有空格）；`sentence_frame` 只寫有空格的句型；`sharing_frame` 可以用 Hi! 開頭，但永遠不編題號。
- **檢查**（`checks::evaluate_template_section`，`supports_wellformed`）：句型框架的提示框裡寫了作答步驟 → 步驟移到 Directions 提示框（版型沒有就在句型框架前面加一個標題為「Directions」的）；Directions 裡寫了有空格的句型 → 移到句型框架的提示框；「Use this frame:」開頭拿掉；招呼語開頭的分享句型寫在其他提示框（例如 Sentence Frames、Hints）時，移到分享句型的提示框；版型有、輸出卻空著的提示框會被指出（修正後仍空著就不印）。題目是招呼語開頭的分享句型（含包在題目裡的）→ `items_wellformed` 不通過，修正後仍是 → 移出題號，放進分享句型的提示框（它已經有句型時不重複；版型沒有就在最後加一個標題為「Sentence Frame for Sharing」的）；只有句型框架、用學生口吻的題目照「句型框架不是題目」的做法移到句型框架的提示框。都照「檢查 → 修正呼叫一次 → 程式處理」的流程。
- **舊版型**（提示框出現以前讀的，沒有 `supports`）：產生時（整份與單一區塊重新產生），伺服器先在記憶體裡用「抽版型」第 5 點同樣的規則整理：題型樣式裡帶標籤的提示框（「Directions: …」「Sentence Frame for Sharing: …」「Word Bank: …」等，標籤照原文當標題）、招呼語開頭的分享句型、只有空格的句型框架，移成這個 section 的提示框（`WsTemplate::for_generation`），之後照有提示框的方式產生。存著的版型不改。題型樣式裡沒有這些時，照舊產生一個 `scaffold`，同樣的檢查也適用：這個鷹架是句型框架、裡面寫了步驟時拆成「Directions」與「Sentence frames」兩個方框；分享句型寫成題目，或寫在這個鷹架裡（不論它是哪一種），都移到「Sentence Frame for Sharing」方框（寫在鷹架裡的不另外花一次修正呼叫，因為舊版型沒有別的地方可寫）。舊版型沒有讀到、題型樣式裡也沒有的提示框（例如原學習單的 Directions 被讀成指示語寫法），要重新讀一次範例學習單才會有。
- **印出**（預覽、複製、DOCX、PDF 共用 `assemble::project`）：每個鷹架印在 `heading`（沒有時是種類的英文標題）下面；有標題的程序鷹架印成一個方框，不併進區塊開頭的編號步驟。編輯器仍以種類顯示鷹架。
- `content.chosen`：照一般流程決定設定，`reasons` 第一條是「依版型：<版型名稱>」，`item_budget` 是各區塊題數的總和。`show_objectives` 依「顯示學習目標」。
- 既有的檢查照常適用：詞彙級別檢查（`POST …/checks/vocabulary`）、編修時的標籤驗證、匯出。
- **單一區塊重新產生**（`POST …/blocks/:block_id/regenerate`）：有 `template_section_id` 的區塊重跑那個 section 的呼叫（逐段的區塊用原本的段落），工作是 `step = "template"`、`block_id` 為該區塊；失敗時區塊維持原樣。可以照常 `undo`。教師自己新增、沒有 `template_section_id` 的區塊，用原本的流程重新產生。
- **把素材交給這一區**（`POST …/blocks/:block_id/supplied-material`）：只收版型裡 `needs_external_material` 的 section 產生的區塊（其他區塊 → 400「這一區不需要另外的素材；想改題目可以用「改這一區」。」；找不到區塊 → 404）。body 擇一：`material_id`（她讀得到的教材；OCR 還在讀 → 409，沒有文字 → 400）或 `material`（貼上的文字，先存成她自己的文字教材再使用）；兩個都沒給或都給 → 400「請附上這一區要用的素材。」。學習單正在產生（有還沒做完的 job）→ 409「學習單正在產生，等它做完再把素材交給 Manna。」；正在調整難度、教材還在讀也照單一區塊重新產生的規則拒絕。所有拒絕都在建立教材、寫入區塊之前，所以被拒絕時不會存教材。接受後先把 `supplied_material = { material_id, title }` 寫在區塊上（一個 `cause = "edit"`、`action = "supply_material"` 的版本；在學習單的鎖裡讀最新版本再寫，別的分頁剛存的修改不會被蓋掉），再照單一區塊重新產生跑一次：這次呼叫的 `target_section.needs_external_material` 為 false，素材以變數 `supplied_material`（標題加編號段落，最多 12,000 字）送出（提示詞沒有這個佔位符時，附在 user message 最後的「教師為這一區提供的素材：…」），題目的依據改對這份素材檢查；成功後區塊的 `message` 清掉。之後按「重新產生」會繼續用區塊上的素材；素材被刪掉、她讀不到或沒有文字時（400/404），照原本「留空位」的方式產生，`supplied_material` 也清掉；其他錯誤（例如資料庫暫時失敗、OCR 又在讀）這一步算失敗，區塊和素材都不動。帶素材的呼叫不加「這個區塊只針對新教材第 p 段」。整份學習單重新產生不沿用各區塊的素材（區塊回到等素材的狀態）。素材在 `ai_interactions` 的紀錄裡只留字數與雜湊，`input_snapshot.material_id` 記下素材的 id，研究用的完整提示詞副本（`research_model_payloads`）因此把它列進 `material_ids`，老師刪掉素材時一併清掉。分享後別人「拿來改」或組合出來的副本不帶 `supplied_material`。`PUT` 存學習單時素材標題受一般欄位長度限制。提示詞 `worksheet_template_section` 自 `0099_supplied_material.sql` 起多一段說明這件事。
- 每次呼叫一列 `ai_interactions`（`module = "worksheet_template_section"`，鷹架 `SC-WS-TPL-GEN`），教材與已完成的標題只記字數與雜湊。

## 測試用假模型（`AI_PROVIDER=fake`）

抽版型時，學習單文字中每一行 `## <標題>` 是一個大綱項目：標題含 `[n]` → `per_paragraph`；含 video 或「影片」→ `needs_external_material`。

| 標記 | 效果 |
|---|---|
| `FAKE_TPL_BAD_LABEL` | 細節用了固定集合以外的標籤，`item_count` 是 40 → 伺服器拿掉標籤、限制成 12 |
| `FAKE_BLOCK` | 寫在學習單：兩次呼叫的輸出都讀不懂 → `failed`。寫在某個 section 的標題：只有那個區塊失敗 |
| `FAKE_RUNAWAY` | 每次呼叫的第 1 次都寫到 `max_tokens`，重試成功 |

照版型產生時，假模型每個區塊給 `item_count + 1` 題（由伺服器截掉多的），題目根據目標段落的第一句。既有的 `FAKE_ERROR`、`FAKE_TIMEOUT`、`FAKE_SLOW` 照舊。

提示框：抽版型時，`## ` 區塊裡標題為 Directions、Sentence Frame(s) for Sharing、Sentence Frames、Sentence Starters、Word Bank、Hints、Guiding Questions 或 Example 的「標題: 內容」行，是那個區塊的提示框；有提示框的區塊照版型產生時，每個提示框依 role 給內容。

| 標記 | 效果 |
|---|---|
| `FAKE_TPL_FRAME_AS_ITEM` | 抽版型：沒有提示框，分享句型是四條題型樣式的最後一條（`item_count` 4），像提示框出現以前那樣 → 伺服器移回提示框，`item_count` 3 |
| `FAKE_TPL_BAD_SHAPES` | 照版型產生的第 1 次呼叫：第一題是問看法的是非題，最後兩題是分享句型（一題包在「Write … using the frame:」裡），步驟和「Use this frame:」寫在第一個句型框架提示框（或 `scaffold`），Directions 與分享句型提示框空著 → 修正呼叫寫好 |
| `FAKE_TPL_BAD_SHAPES_ALWAYS` | 兩次呼叫都這樣 → 伺服器拆開、移出題號、改成直述句 |
| `FAKE_TPL_TERMS` | 照版型產生：單數段的指示語寫 expository writing，雙數段寫 informative writing → 伺服器統一成一個 |
| `FAKE_WS_FRAME_STEPS`／`FAKE_WS_FRAME_STEPS_ALWAYS` | 完整學習單的鷹架步驟：句型框架裡有兩句步驟與「Use this frame:」（第 1 次／兩次都是）→ 修正，或步驟移到分步指示 |

## usage_logs 新事件

`worksheet_template_created`、`worksheet_template_extracted`（`status`、`sections`）、`worksheet_template_saved`、`worksheet_template_retried`、`worksheet_template_deleted`。`worksheet_generated` 有版型時多了 `template_id`、`template_version_no`、`failed_blocks`。

## 試用真模型

prompt key：`worksheet_template_outline`、`worksheet_template_details`、`worksheet_template_section`（可在管理頁改版本）。程式進入點：`worksheet::template::extract::extract`（兩次呼叫，回傳 `WsTemplate`）與 `worksheet::ai::start_generation`（有 `template_id` 的學習單會走 `worksheet::ai::template`）。

---

# Phase 2.6：備課對話

以下為**新增**；既有端點只多了一個回應欄位（`WorksheetSummary.prep_session_id`）。Migration `0013_prep_sessions.sql`。

老師帶著這一課的課文（上傳、從教材庫選或貼上；沒有課文時也可以只寫主題），按一個動作（做學習單／規劃教學活動／設計評量／找教學資源），或直接問 AI。每一個請求是對話裡的一**輪**（turn），結果依序顯示；之後可以接著做下一步，或在底部輸入框用一句話修改剛做好的學習單。互動方式參考築學網。做出來的學習單就是一般的學習單：編輯器、檢查、匯出、版型、班級／單元／SOP 全部照舊。

**Phase 2.7 的擴充**（Migration `0015_prep_bloom.sql`，以下各節已併入）：新的輪次 `comprehension`（閱讀理解題）、`tiered`（分層練習）、`kit`（教學套件＝課堂活動＋分層學習單）；對話的**出題選項** `options`（帶進對話做的每一份學習單）；活動規劃的每一步標上 Bloom 層次（`prep_activity` 第 2 版）；教學套件下載成一份 DOCX；`next` 改成 `comprehension, tiered, activity, kit, worksheet`。

**課堂活動的學習目標分成內容目標與語言目標、中英文並陳**（Migration `0019_prep_activity_goals.sql`，以下各節已併入）：`prep_activity` 第 3 版依 SIOP 分成內容目標（`content`）與語言目標（`language`），各 1–3 個，每個目標有中文（`zh`，給教師）與英文（`en`，給學生）；`ActivityPlan.goals` 每一項多了 `kind`、`zh`、`en`，取代 `text`。已存的舊規劃不改寫：它們的目標仍是 `{ text, curriculum_codes }`，照舊顯示成一張清單。

**課堂活動依 SIOP 設計規則**（Migration `0023_prep_activity_siop.sql`，以下各節已併入；規則見 `docs/SIOP_DESIGN_RULES.md` 第一、六節）：`prep_activity` 第 4 版。目標各 1–2 個（R1），先寫內容目標、再由它推出語言目標；語言目標以學習策略優先（R2），每個都寫出它支持哪個內容目標與「學生要用［語言目標］，才能［內容目標］」的關係，說不出關係或用 learn／know／understand 這類動詞的目標不採用；教師給的內容目標、語言目標一字不改。`ActivityPlan` 多了關鍵字彙、教材與教具、高層次問題、背景連結（A1）、複習、評量，每一步多了分組與分工（A2）、語言技能（A3）、教師巡視與鷹架（A6）。舊規劃（第 1–3 版）沒有這些欄位，照舊顯示。

**SIOP 自我檢核**（Migration `0024_siop_selfcheck.sql`，見下面「SIOP 自我檢核」一節）：`/create` 的產出做好後自動檢核，`PrepTurn` 多了 `siop_check`，新增 `GET`／`POST /api/prep-sessions/:id/turns/:turn_id/siop-check`。

## 資料

- `prep_sessions`：`id`、`teacher_id`（只有擁有者能存取，其他人的 id 回 404）、`title`（≤200；預設為教材標題，沒有教材時為主題，再沒有就是第一個請求的前 40 字）、`material_id`（教材庫教材；教材刪除時變成 null）、`topic`（≤200，沒有教材時用）、`class_id`、`template_id`（刪除時都變成 null）、`options`（JSONB，出題選項，預設 `{}`）、`created_at`、`updated_at`。
- `prep_turns`：`id`、`session_id`（刪除對話時一起刪除）、`seq`（對話內從 1 起編號）、`kind`、`request`（≤2000：老師打的字，或按鈕的名稱）、`status`（`running`｜`done`｜`failed`）、`error`（失敗原因，中文）、`worksheet_id`（這一輪做出的學習單）、`result`（JSONB）、`interaction_id`（產生結果的 `ai_interactions`）、`created_at`、`finished_at`。同一個對話同時只會有一輪在跑（部分唯一索引）。
- **刪除備課＝整份隱藏**（migration 0033）：對話和在對話裡做的每一份學習單在同一個交易裡標成已刪除（`prep_sessions.deleted_at`、`worksheets.deleted_at`），教師從此看不到（都回 404、不在任何清單裡），資料連同所有輪次保留給研究紀錄。教師附上的圖片（`prep_images`）仍真的刪掉：先刪儲存空間裡的檔案（失敗就整個不刪並告訴教師），再刪它們的列。學習單保存的預覽圖也刪掉。記 `prep_session_deleted`。0033 以前刪掉的對話是真的刪除，它們的學習單留在 /worksheets（`prep_session_id` 為 null）。
- `worksheets` 新增 `prep_session_id`（做出這份學習單的對話）。`worksheet_versions.cause` 新增 `revise`。
- `prompt_versions` 新增 `prep_activity`（第 1、2、3、4 版）、`prep_ask`、`prep_revise`、`siop_selfcheck`。`scaffolds` 新增 `SC-PREP-ACTIVITY`（第 4 版的 prompt 起用 scaffold 第 2 版）、`SC-PREP-ASK`、`SC-PREP-REVISE`、`SC-SIOP-SELFCHECK`。
- `siop_checks`：每一輪的 SIOP 自我檢核，每檢核一次一列（見「SIOP 自我檢核」）；刪除對話時一起刪除。
- `prep_turns.kind` 多了 `comprehension`、`tiered`、`kit`（`0015_prep_bloom.sql`）。
- 每次模型呼叫一列 `ai_interactions`（`module` = prompt key）；輸入快照裡的教材（以及由教材衍生的學習單內容、先前的對話摘要）只記字數與雜湊。檢索記在 `retrieval_logs`（查詢文字含教材時同樣只記字數與雜湊）。

## 型別

```ts
type PrepKind = "worksheet" | "assessment" | "activity" | "resources" | "ask" | "revise"
              | "comprehension" | "tiered" | "kit";
interface PrepSessionOptions {     // 出題選項；沒有設定的鍵不會出現（都沒設定時是 {}）
  bloom?: Bloom[];                 // 依 Bloom 順序、去重；沒有＝六個層次
  question_count?: number;         // 3–30；沒有＝該產出的預設（閱讀理解題 8、差異化學習單 6）。完整學習單：逐段任務的核心題正好這麼多（#288），沒有＝依時間或段落
  bloom_counts?: Partial<Record<Bloom, number>>;   // 各 0–12、合計 3–30；有值時取代 bloom 與 question_count
  answer_formats?: string[];       // 固定標籤（作答方式），依標籤順序；沒有＝每個層次適合的
  content_objective?: string;      // 內容目標（≤300，一行一項）；舊資料的 objective 讀成這一欄（見「SIOP 目標」）
  language_objective?: string;     // 語言目標（≤300，一行一項）
  paragraph_ids?: string[];        // 只選要用的段落（教材庫那份的段落 id）；沒有＝全部（見「長教材」）
}
interface PrepSessionSummary {
  id: number; title: string;
  material: { id: number; title: string } | null; topic: string | null;
  class: { id: number; name: string } | null;
  template: { id: number; title: string } | null;
  turn_count: number; last_kind: PrepKind | null; updated_at: string; created_at: string;
  preview_worksheet: { id: number; version_no: number } | null;   // 卡片預覽：見「我的作品：卡片預覽」
  preview_text: string | null;                                    // 同上（≤200 字）
}
interface PrepTurn {
  id: number; seq: number; kind: PrepKind; request: string;
  status: "running" | "done" | "failed"; error: string | null;
  worksheet: { id: number; title: string; version_no: number; running: boolean } | null;   // 學習單已刪除時為 null
  result: ActivityPlan | Resources | { answer: string; follow_ups: string[] }
        | { reply: string; changed_block_ids: string[]; version_no: number | null } | null;
  interaction_id: number | null;   // 有幫助／不合用 → POST /api/ai/:interaction_id/decision { decision: "skip", thumbs: "up"|"down" }
                                   // 學習單預覽每一區的評分（在「更多…」裡）另帶 item_index＝評分當時這一區在學習單上的位置（從 1）：
                                   // 沒有自己 AI 呼叫的區塊共用同一步的 interaction，靠 item_index 分辨；2026-11-25 以前的區塊評分都是 0，分不出區塊。
                                   // 每按一次新增一列（不覆寫），以同一 (interaction, item_index) 最新的一列為準
  created_at: string; finished_at: string | null;
  siop_check?: SiopCheck | null;   // worksheet／comprehension／tiered／activity／kit 才有這一欄：最新一次的 SIOP 自我檢核；
                                   // 還沒有（這一輪還在跑、失敗了，或是在檢核功能之前做的）是 null。其他種類沒有這一欄
  plan_edited_at?: string;         // activity／kit：老師最後一次逐部分修改課堂活動的時間（#351）；沒改過就沒有這一欄
}
interface PrepSession extends PrepSessionSummary {
  turns: PrepTurn[];               // 依 seq
  running: boolean;
  next: PrepKind[];                // 有教材且學習單完成後，建議 ["tiered"]；已完成差異化學習單或尚無來源時是 []
  options: PrepSessionOptions;     // 只在 PrepSession（列表的 PrepSessionSummary 沒有）
  material_paragraphs: number | null;  // 教材有幾段（沒有教材是 null）
  material_selected: number | null;    // 選的段落還在教材裡的有幾段；全部都用是 null
}
type ActivityGoal =
  // prep_activity 第 3 版起（0019_prep_activity_goals.sql）：SIOP 的兩組，中英文並陳
  | { kind: "content" | "language";   // 內容目標｜語言目標
      zh: string;                     // ≤150，給教師的繁體中文，一句（「學生能……」）；教師給的英文目標沒有中文時可為 ""
      en: string;                     // ≤200，給學生的英文，一句（"Students will be able to …"）；可省略（""）
      curriculum_codes: string[];     // ≤3，只會是這次提供的候選代碼
      // 第 4 版起（0023_prep_activity_siop.sql），只有語言目標有前三項；沒有的鍵不出現
      category?: "strategy" | "function" | "structure" | "vocabulary";  // 學習策略｜語言功能｜句型文法｜學術字彙
      supports?: number;              // 支持第幾個內容目標（從 1 起，依 goals 裡內容目標的順序）
      relation?: string;              // ≤200，「學生要用［語言目標］，才能［內容目標］」
      from_teacher?: true }           // 教師給的目標，一字不改（≤300）
  // 第 1、2 版做的規劃（資料庫裡原樣保留）：一行中文、沒有 kind
  | { text: string; curriculum_codes: string[] };
interface ActivityPlan {
  title: string;                                                    // ≤100
  goals: ActivityGoal[];             // 第 4 版：先內容目標、再語言目標，各 1–2 個（重試後仍缺一組時，只有另一組）；
                                     // 第 3 版各 1–3 個；舊規劃：1–4 個 { text }
  // 以下到 assessment（除了 steps）是第 4 版（SIOP A6）新增；舊規劃讀出來是 [] 或 ""（API 原樣回傳資料庫的 JSON，舊規劃沒有這些鍵）
  key_vocabulary: Array<{ word: string; zh: string }>;              // ≤8，關鍵字彙：word ≤40（英文，不重複），zh ≤80
  materials: string[];                                              // ≤5、每項 ≤60，教材與教具
  higher_order_questions: Array<{ question: string; bloom: "analyze" | "evaluate" | "create" }>;  // ≤4，question ≤200（英文）
  background: string;                                               // ≤200，背景連結：引起動機要連結的學生經驗或舊知（A1）
  steps: Array<{
    phase: "引起動機" | "發展活動" | "統整與評量";
    title: string;                                                  // ≤60
    minutes: number;                                                // 1–50
    idea: string;                                                   // ≤300，教學思路
    options: Array<{ title: string; idea: string; script: string[]; minutes: number }>;  // 0–3，只有引起動機；script 每行 ≤200、≤4 行
    script: string[];                                               // ≤6 行、每行 ≤200，英文課堂用語
    stuck_tip: string;                                              // ≤200，卡住了怎麼辦；可為 ""
    bloom: Bloom[];                                                 // 這一步練到的 Bloom 層次，≤3，依 Bloom 順序（第 1 版 prompt 做的規劃讀出來是 []）
    // 第 4 版起（舊規劃是 "" 或 []）
    grouping: "全班" | "兩人一組" | "小組" | "個人" | "";            // 分組方式（A2）
    roles: Array<{ role: string; task: string }>;                   // 兩人一組 2 項（兩人各做什麼）；小組 ≤6 項（成員角色與責任）；全班、個人是 []。role ≤20、task ≤100
    monitoring: string;                                             // ≤150，教師巡視；可為 ""
    skills: Array<"聽" | "說" | "讀" | "寫">;                       // 語言技能（A3），依這個順序、不重複
    scaffolding: string;                                            // ≤150，鷹架方式；可為 ""
  }>;                                                               // 3–6
  review: string;                                                   // ≤200，複習；可為 ""
  assessment: string;                                               // ≤200，評量；可為 ""
  curriculum: Array<{ code: string; text: string }>;                // 實際引用的條目，條文由知識庫帶出
}
interface Resources {
  curriculum: Array<{ code: string; text: string; school_track: string | null; similarity: number | null }>;
  materials: Array<{ id: number; title: string }>;
  note: string;
}
interface WorksheetSummary { /* …既有欄位… */ prep_session_id: number | null; }   // 「回到備課對話」
```

課綱的 `code` 是知識庫的 `item_code`（例如 `108-G-3-V-7`），`text` 是條文內容。

## 端點（皆需登入；只能存取自己的對話，其他人的 id 回 404）

| Method | Path | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/prep-sessions` | – | `{ sessions: PrepSessionSummary[] }`，依 `updated_at` 新到舊 |
| POST | `/api/prep-sessions` | `{ kind, request?, material_id?, material?: { title?, text }, topic?, class_id?, unit_id?, template_id?, options?: PrepSessionOptions }` | 201 `PrepSession`（第一輪已開始） |
| GET | `/api/prep-sessions/:id` | – | `PrepSession`（輪詢用） |
| PATCH | `/api/prep-sessions/:id` | `{ title?, class_id?: number \| null, template_id?: number \| null, options?: PrepSessionOptions \| null }` | `PrepSession`（之後的輪次才會用到） |
| DELETE | `/api/prep-sessions/:id` | – | `{ ok: true, worksheets_deleted }`：對話和它的學習單一起刪除（隱藏，資料保留；見上） |
| POST | `/api/prep-sessions/:id/turns` | `{ kind?, request }` | 202 `PrepSession` |
| POST | `/api/worksheets/:id/prep-session` | `{}` | 201／200 `{ session_id, created }`：**從學習單開啟備課對話** |
| PUT | `/api/prep-sessions/:id/material-selection` | `{ paragraph_ids: string[] \| null }` | 200 `PrepSession`。**只選要用的段落**（見「長教材」） |
| GET | `/api/prep-sessions/:id/turns/:turn_id/kit?format=docx` | – | 教學套件的 DOCX（見 `kit`） |
| GET | `/api/prep-sessions/:id/turns/:turn_id/activity?format=docx` | – | 課堂活動的 DOCX（見 `activity`） |
| PUT | `/api/prep-sessions/:id/turns/:turn_id/plan` | `{ part, index?, before, after, from_ask? }` | 200 `PrepTurn`：**逐部分修改課堂活動**（見 `activity`） |
| POST | `/api/prep-sessions/:id/turns/:turn_id/plan/ask` | `{ part, index?, request }` | 200 `{ reply, before, after \| null, interaction_id }`：**問 Manna** 課堂活動的一部分（見 `activity`） |
| GET | `/api/prep-sessions/:id/turns/:turn_id/siop-check` | – | 這一輪最新的 `SiopCheck`（檢核中時輪詢）；還沒有 → 404（見「SIOP 自我檢核」） |
| POST | `/api/prep-sessions/:id/turns/:turn_id/siop-check` | `{}` | 202 `SiopCheck`（新的一次，`running`）：再試一次或重新檢核 |

**建立對話**

- `kind` 不可以是 `ask` 或 `revise`（400「…請用 kind = chat」）。`request` 選填（≤2000）；沒有時記成按鈕名稱（做學習單、設計評量、規劃教學活動、找教學資源）。
- 教材：`material_id` 必須是自己教材庫裡、已擷取到文字的教材（不是自己的 → 400「找不到這份教材。」；讀不到文字 → 400「這份檔案讀不到文字（可能是掃描檔）…」）。`material`（貼上的文字）先存進教材庫（和建立學習單時一樣），再當作 `material_id`；兩者都給時以 `material_id` 為準。
- `class_id` 不是自己的 → 404；`template_id` 必須是自己的、`ready` 的版型 → 否則 400。
- `unit_id`（「這是哪個單元的？」，選填）：自己的單元，否則 404「找不到這個單元。」。對話裡做的學習單會讀這個單元的單元想法（見「產生學習單時讀單元想法」）。
- **需要什麼（400，訊息為中文）**：`worksheet`、`assessment`、`comprehension`、`tiered`、`kit`、`activity` 需要教材；`resources` 需要教材或 `topic`；`chat` 需要 `request`、不需要教材（首頁只打字、沒有選工具也沒有附文章時就是 `chat`）。
- **出題選項 `options`**：用學習單設定的同一套規則檢查（400，訊息同「Phase 2.7」的驗證：「題數需為 3 到 30 題；也可以不填。」「每個 Bloom 層次的題數需為 0 到 12 題，合計 3 到 30 題。」「學習目標最多 300 字。」、作答方式不是固定標籤、Bloom id 不在表內），任何一個不合格就整個請求 400，什麼都不建立。各鍵可以省略或送 `null`（＝沒有設定）；`objective` 空字串＝沒有。存起來的是整理過的值（層次依 Bloom 順序、作答方式依標籤順序），`PrepSession.options` 原樣回傳。
- PATCH 的 `options` **整份取代**（`null` 或 `{}` 清空）；沒給 `options` 就不變。之後的輪次才會用到。

**新增一輪**

- 沒有 `kind`（底部輸入框）→ `chat`（有學習單時改最新的一份，否則只回答；舊回答下的追問晶片也送 `chat`）。`chat` 需要 `request`；其他 kind 沒有 `request` 時記成按鈕名稱。需要什麼的規則同上，用的是對話目前的教材、主題、班級與版型。
- 409：另一輪還在跑（「Manna 還在處理上一個請求…」）。`ask`、`revise` 一律 400。

**背景與輪詢**：每一輪都在背景執行，前端在有輪次 `running` 時每 2 秒 `GET /api/prep-sessions/:id`。伺服器重啟會中斷工作：`running` 超過 `8 × AI_TIMEOUT_SECS + 60` 秒的輪次，下次讀取時改成 `failed`（「這次處理中斷了…請按「再試一次」」）。失敗的輪次可以用同樣的 `kind` 與 `request` 再送一次。

## 各種輪次

### `worksheet`（做學習單）

用建立學習單的同一段程式（`material_id` = 對話的教材，`class_id`、`template_id` = 對話的設定）建立學習單，再開始產生（等同 `POST /api/worksheets/:id/generate`）。`worksheet_id` 立刻有值；學習單產生中這一輪是 `running`，工作結束就是 `done`（即使某個區塊失敗：區塊的 `message` 會說明），只有建立或開始失敗時是 `failed`（例如這份教材沒有文字）。對話裡已有 `done` 的 `activity`、而且沒有用版型時，那份規劃的引起動機想法（`標題：想法`，有選項時是每個選項）放進學習單的 `brief.warmup`。

**對話做的每一份學習單**（`worksheet`、`assessment`、`comprehension`、`tiered`、`kit`）都帶入：

- 出題選項：`settings` 的 `bloom`、`question_count`、`bloom_counts`、`answer_formats`、`objective`（等同 `POST /api/worksheets { settings }` 的部分設定；沒有設定的鍵維持預設）。`assessment` 的作答方式固定，不套用 `answer_formats`。
- 「教師的要求」`request`：這一輪老師打的字；這一輪只是按鈕（`request` 是按鈕名稱）時，用對話**第一輪**的 `request`。按鈕或工具的名稱（做學習單、設計評量、規劃教學活動、找教學資源、直接問 AI、修改學習單、閱讀理解題、差異化學習單（與舊名分層練習）、課堂活動、教學套件、學習單、完整學習單）不算要求，學習單的 `request` 是 `""`。

### `comprehension`（閱讀理解題）、`tiered`（差異化學習單，原名分層練習）

和 `worksheet` 一樣（學習單立刻建立、產生中 `running`、結束 `done`），但學習單的 `settings.output` 是 `comprehension`／`tiered`，依 Bloom 層次產生（見「Phase 2.7」）；**不用對話的版型**（版型只做完整學習單），也沒有暖身。標題是學習單預設的標題。

### `assessment`（設計評量）

和 `worksheet` 一樣，但：標題「評量：<教材標題>」，不用版型，`settings` 固定為 `student_tasks` = 理解內容、字彙練習、文法／句型練習，`answer_formats` = 選擇題、是非題、填空題、配對題、簡答題，`generation` = 顯示學習目標（沒有暖身），`levels` = 一般版。

### `activity`（規劃教學活動）

一次呼叫（`prep_activity` 第 4 版，`max_tokens` 8000）。輸入：加了段落標記（`[第 n 段]`，全部段落，不設上限；有「只選要用的段落」時只有選的）的教材、班級特性、以教材做混合檢索得到的前 8 個課綱條目（和 SOP 學習目標相同的檢索）、教師的目標與教師的要求（規則同上面的學習單，變數 `{{teacher_request}}`）。沒有時都是「（沒有）」。

**依學習單規劃**（#351，`prep_activity` 第 7 版，Migration `0100_activity_from_worksheet.sql`）：`POST /api/prep-sessions/:id/turns { kind: "activity", request, worksheet_id }`。`worksheet_id` 必須是這個老師在這個對話裡、沒有刪除的學習單（對話做的，或對話是為它開的），否則 404；那份學習單正在產生時 409（「Manna 正在產生這份學習單，好了之後再做課堂活動。」）。有 `worksheet_id` 時對話不需要有教材：規劃用那份學習單的教材；對話的選項沒有教師目標時，改用學習單設定裡的內容目標與語言目標。模型另外讀到 `{{worksheet_outline}}`（提示詞沒有這個變數時附在訊息最後，標題「這節課要搭配的學習單」）：學習單標題、學習目標，以及每一區印出的字母、種類、標題、作答指示、題目（不含答案）、鷹架、有句型框架的題號與 Key Vocabulary（`prep::activity_outline`）。紀錄裡這段只留長度與雜湊，`input_snapshot.prep.worksheet_id` 記下是哪一份。第 7 版要求教學流程用字母把學習單每一區排進步驟、學習目標與關鍵字彙跟學習單一致、「教材與教具」寫這份學習單而不是另外描述一份。學習單在這一輪執行前被刪除 → `failed`（「要搭配的學習單已經刪除了。」）。

- 前端：右邊有做好的學習單時（包括對話為之而開的那份），對話底部「接下來可以：」多一個「依這份學習單做課堂活動」，送出右邊正在看的那一份。這個按鈕名稱不算「教師的要求」（`prep::ACTIVITY_FROM_WORKSHEET`）。

**教師的目標**有三個變數：`{{teacher_content_objective}}`（內容目標）、`{{teacher_language_objective}}`（語言目標）、`{{teacher_objective}}`（合併的一行，目前就是 `options.objective`）。前兩個由 `prep::TeacherObjectives::of` 從對話的選項取得；選項還沒有分開的內容目標、語言目標欄位時是「（沒有）」，模型自己草擬。教師給了哪一組，schema 那一組就只要 1 個目標，伺服器把教師的原文一字不改放進去（有中文的放 `zh`，否則放 `en`；另一種語言的那一行與課綱代碼用模型寫的），標上 `from_teacher`；教師給的目標不會因為下面的檢查被拿掉。只給了內容目標時，語言目標由模型從它推出。

模型的輸出依序是 `title`、`content_goals`、`language_goals`、`key_vocabulary`、`materials`、`higher_order_questions`、`background`、`steps`、`review`、`assessment`（schema 的順序就是寫的順序：先內容目標，再由它推出語言目標）。內容目標依序是 `zh`（≤150）、`en`（≤200）、`curriculum_codes`；語言目標依序是 `supports`（`C1`／`C2`，enum）、`category`（「學習策略」「語言功能」「句型文法」「學術字彙」，enum，學習策略排第一）、`zh`、`en`、`relation`（≤200）、`curriculum_codes`；兩組各 1–2 個。每一步依序是 `phase`、`title`、`minutes`、`idea`、`grouping`（四個標籤的 enum）、`roles`（≤6，`role` ≤20、`task` ≤100）、`monitoring`（≤150）、`skills`（聽說讀寫的 enum，1–4 個）、`scaffolding`（≤150）、`bloom`、`options`、`script`、`stuck_tip`。schema 裡每個字串與陣列都有 `maxLength`／`maxItems`；需要分行的內容（`script`、`roles`、`materials`）是陣列，其他文字各只寫一句（gemma 想換行時會提早結束字串）。

伺服器檢查：

- **目標**：`zh` 沒有中文字或 `en` 不是英文的目標拿掉；開頭的動詞看不到表現的（中文「學生能」後面是了解、瞭解、理解、認識、知道、學會、學習、明白、熟悉、體會、欣賞、懂；英文 learn、know、understand、appreciate、realize、comprehend、grasp、be aware、be familiar）拿掉；每組最多留 2 個。語言目標的 `supports` 指向的內容目標被拿掉了，或 `relation` 不成立（不是「學生要用……，才能……」、任一半太短，或「才能」後面那一半和它支持的內容目標沒有共同的中文雙字詞或四個字母以上的英文字），這個語言目標就拿掉——說不出關係的語言目標，寫得再好也不採用。留下的語言目標學習策略排前面，`supports` 改成在 `goals` 裡內容目標的序號（從 1 起）。
- **其他**：不是候選的代碼拿掉；`phase` 不是三個標籤之一的步驟拿掉；分鐘數限制在 1–50；`options` 只留給引起動機（最多 3 個）；`bloom` 去掉重複、留模型寫的前 3 個、再依 Bloom 順序排；`roles` 兩人一組最多 2 個、小組最多 6 個、全班與個人一律清空，沒有 `task` 的拿掉；`skills` 只留四個標籤、不重複、依聽說讀寫排；`key_vocabulary` 的 `word` 要有英文字母、不重複（不分大小寫），最多 8 個；`higher_order_questions` 只留 analyze／evaluate／create、題目有英文字母的，最多 4 個；所有文字經過 `clean_markup` 並截到上限；`curriculum` 由伺服器依引用的代碼從知識庫帶出。
- **重試**：兩組目標都沒有可用的目標、可用步驟少於 3 個、輸出寫到 `max_tokens` 或讀不懂時**重試一次**（temperature +0.4，附上問題）；還是不行 → `failed`。下列情形也重試一次並附上問題（第一次記成 `blocked`），但規劃本身可以用——重試的規劃比較好就用重試的，重試還是有問題就照樣給教師看重試的規劃（`ai_interactions` 的檢查結果記下沒有通過）：只缺一組目標；教師沒有給語言目標，而語言目標裡沒有學習策略（R2）；教師給的語言目標說不出關係；`background` 是空的（A1）；整節課的分組方式少於兩種、兩人一組沒有寫出兩人各做什麼、小組的角色少於 3 個或沒有寫教師巡視（A2）；整節課沒有用到聽說讀寫四種技能（A3）。

**下載**：`GET /api/prep-sessions/:id/turns/:turn_id/activity?format=docx`（`format` 省略也是 DOCX；其他值 → 400「format 需為 docx。」）。一份 DOCX，標題「<對話標題>：課堂活動」，內容就是教學套件的第 1 部分「**教學流程**」（見下面的 `kit`，同一段程式 `prep::kit::plan_lines` 印的，逐段相同），沒有學習單。檔名：`<對話標題>_課堂活動.docx`。

- 404：不是自己的對話、或這一輪不在這個對話；400：這一輪不是 `activity`（教學套件裡的課堂活動跟著教學套件下載）；409：這一輪還在跑（「課堂活動還在產生，好了之後再下載。」），或沒有規劃（`failed`：「這個課堂活動沒有完成，沒有內容可以下載。請按「再試一次」。」）。
- 前端：課堂活動上方有「下載課堂活動 (DOCX)」；課堂活動（包括教學套件裡的）頂端另有「複製全部」，把標題、學習目標、課前準備、每一步、複習與評量依序串成純文字（各段空一行，與各區自己的「複製」同一種寫法）放進剪貼簿。

**逐部分修改**（#351，Migration `0101_activity_plan_edits.sql`）：`PUT /api/prep-sessions/:id/turns/:turn_id/plan`，`activity` 與 `kit` 的課堂活動都可以。卡片上的每一區分開改，`part` 是哪一區，`before` 是開始改時這一區的樣子，`after` 是改好的樣子：

| `part` | 值 | 可以改的 |
|---|---|---|
| `goals` | `{ zh, en, relation }[]` | 每個目標的中文、英文與（語言目標的）和內容目標的關係；目標的數量、種類、課綱代碼、類別、`supports`、`from_teacher` 不變 |
| `prepare` | `{ key_vocabulary, materials, higher_order_questions, background }` | 課前準備四項：空白的列拿掉；數量上限同模型（字彙 8、教材與教具 5、高層次問題 4），問題的層次只能是 analyze／evaluate／create |
| `step`（加 `index`，從 0 起） | 一個 `ActivityStep` | 這一步的所有欄位，但 `phase` 不變（照原來的）；引起動機的 `options` 可以改、不能增減，其他步驟沒有 `options` |
| `review` | `{ review, assessment }` | 複習與評量 |

- 規則與模型的輸出相同（`prep::plan_part::apply_part`，上限是 `prep::plan` 的常數），但**不截斷**：超過上限是 400，訊息說是哪一欄、上限多少（「「步驟名稱」最多 60 個字。」）；老師自己寫的目標（`from_teacher`）中英文都可以到 300 字（和存的時候一樣）。步驟要有名稱（模型原本就沒寫名稱的步驟除外）、分鐘數 1–50、分組與技能只能是那幾個標籤、每個角色都要有角色和工作（兩格都空的列拿掉），否則 400。換成全班或個人時角色清空。步驟經過和模型同一個 `clean_step`。
- 先比 `before`：和這一區現在的樣子不同（別的分頁剛改過）→ 409「這一部分剛剛被改過了，請看過最新的內容再改。」，什麼都不寫。`before` 相同但 `after` 不合規則 → 400（見上一條）。400：這一輪不是課堂活動、`part`／`index` 不對；409：這一輪還沒有完成或沒有規劃（「課堂活動還沒有完成，還不能修改。」）；404：不是自己的對話。
- 寫入：只換掉 `result` 裡這一區的欄位，其他欄位（包括模型之外存的）保留；`plan_edited_at = now()`，對話的 `updated_at` 也更新。`after` 和原來一樣 → 不寫入，照樣回 200。DOCX、複製全部與 SIOP 檢核讀的都是改過的 `result`；模型原本的輸出還在 `ai_interactions`。
- 研究紀錄：這一輪有 `interaction_id` 時，`teacher_decisions` 新增一列 `decision = 'revise'`、`item_index = 0`，`revised_content` 是 JSON 文字 `{ part, index?, label, after }`；`usage_logs` 事件 `prep_activity_part_edited`（`turn_id`、`session_id`、`part`、`index`、`kind`）。
- 前端：每一區的工具列（複製、評分）多一個「編輯」，同時只能改一區；對話在跑時不能改。存好立刻顯示改過的內容（直到頁面讀到的 `plan_edited_at` 趕上）並重新讀對話；409 時關掉編輯、顯示訊息（`role="alert"`）、重新讀；存好、取消或 409 後焦點回到那一區的「編輯」。注音選字時按 Esc 不會關掉編輯。SIOP 自我檢核做完之後才改過（`plan_edited_at` 晚於檢核的 `created_at`）→ 檢核上方提醒「課堂活動在這次檢核之後改過，重新檢核才會依現在的內容。」與「重新檢核」。

**問 Manna**（#351 第 3 部分，`prep_activity_part` 第 1 版，Migration `0102_activity_part_ask.sql`）：`POST /api/prep-sessions/:id/turns/:turn_id/plan/ask` `{ part, index?, request }`（`request` 去頭尾空白後 1–1000 字）。老師就某一區問問題或請 Manna 改；一次同步呼叫（`prep::plan_ask`，`max_tokens` 6000），回 `{ reply, before, after, interaction_id }`：`reply` 是 Manna 的回答（≤600 字），`before` 是這一區現在的樣子，`after` 是 Manna 提議的整區改寫（沒有提議、或和 `before` 一樣 → `null`）。**問不會存任何東西。**

- 模型讀到：班級特性、教材（課堂活動依學習單做的就用那份學習單的教材，另附 `{{worksheet_outline}}`）、整份課堂活動的 JSON、要改的部分的名稱與 JSON、老師的問題或要求。輸出 `{ reply, changed, part }`，`part` 的 schema 就是這一區的形狀（目標的數量固定，有老師寫的目標時字數上限放寬到老師目標的上限；步驟和規劃時同一個 `step_schema`，但舊的步驟沒有分組、技能或 Bloom 層次時，schema 允許維持空白，不逼 Manna 補）。
- 伺服器檢查：`changed` 時提議走和老師自己修改**同一個** `apply_part`（上限、標籤、步驟的 `clean_step`、階段不變）；不合規則就附上問題重試一次，還是不行 → 400（訊息說明 AI 沒有完成）。回答空白也重試。
- 400：這一輪不是課堂活動、`part`／`index` 不對、`request` 空白或超過 1000 字；409：這一輪還在跑或沒有規劃（「課堂活動還沒有完成，還不能問 Manna。」）；404：不是自己的對話。
- **採用**：用上面的 `PUT …/plan`，多帶 `from_ask: { interaction_id, edited }`（`edited`：老師先改過再存）。`interaction_id` 必須是這位老師對這一輪的「問 Manna」呼叫，否則 400「找不到這個 Manna 的建議。」。存好後在那次呼叫上記 `teacher_decisions`：照樣採用 `adopt`，改過再存 `revise`（`revised_content` 是存下的這一區）；`prep_activity_part_edited` 多一欄 `from_ask`。**不要**：前端送 `POST /api/ai/:interaction_id/decision { decision: "reject" }`。
- 研究紀錄：`usage_logs` 事件 `prep_activity_part_asked`（`turn_id`、`session_id`、`part`、`index`、`kind`、`changed`、`chars` = 問題的字數；不記文字）。
- 前端：每一區的「編輯」旁多一個金色的「問 Manna」，在這一區下方打開問答框（同一張卡片同時只開一區）。送出後顯示老師問的話、Manna 的回答；有提議時用這一區的純文字顯示「Manna 建議改成：」，按鈕「採用」「改一改再存」（打開編輯，欄位帶著提議）「不要」；沒有提議時「知道了」「再問一次」。「不要」、提議出現時按 Esc、或「改一改再存」之後取消，都對那次呼叫記 `reject`。回答出來時焦點移到回答上；採用或關閉後焦點回到「問 Manna」。「改一改再存」存的時候 `before` 用問的當時的樣子，所以之後別處改過也是 409。

### `kit`（教學套件）

一次做兩件事：**課堂活動**（和 `activity` 相同的呼叫，結果在 `result`）與**差異化學習單**（和 `tiered` 相同，學習單在 `worksheet`）。學習單在請求當下建立並開始產生（`worksheet_id` 立刻有值），活動規劃同時在背景進行。

- 兩者都結束前這一輪是 `running`。活動規劃一做好，`result` 就有值（輪詢時可以先顯示）；`error` 只在這一輪結束後才出現。
- 兩者都成功 → `done`。任何一個失敗 → `failed`，成功的那一部分保留可見（`result` 或 `worksheet`）。`error`：「教學套件的課堂活動沒有完成：…」「教學套件的差異化學習單沒有完成：…」，兩個都失敗時「教學套件沒有完成。課堂活動：…差異化學習單：…」。差異化學習單失敗是指：建立或開始失敗（例如這份教材沒有文字），或產生結束時一題都沒有。
- 下一步建議裡 `kit` 做完不代表 `activity` 做完（反之亦然）。

**下載**：`GET /api/prep-sessions/:id/turns/:turn_id/kit?format=docx`（`format` 省略也是 DOCX；其他值 → 400「format 需為 docx。」）。一份 DOCX，每部分從新的一頁開始：

1. **教學流程**：規劃的標題、學習目標（分成「內容目標」「語言目標」兩組，各自編號；每個目標是中文一行、附課綱代碼，英文斜體在下一行；語言目標前面標類別「〔學習策略〕」，下一行是「支持內容目標 1：學生要用……，才能……」；教師給的目標標「（教師提供）」；舊規劃照舊是一張中文清單）、關鍵字彙、教材與教具、高層次問題、背景連結、每一步（階段｜標題（分鐘）、`分組：小組｜語言技能：說、讀`、`Bloom：理解、應用`、教學思路、分工、教師巡視、鷹架、引起動機的選項、課堂用語、卡住了怎麼辦）、複習與評量、對應的課綱條目。舊規劃沒有的部分不印。
2. **學生版（A 版）**、**學生版（B 版）**、**學生版（C 版）**（學習單的每個版本；學生頁面不印程度名稱，見「差異化學習單」）：和 `GET /api/worksheets/:id/export?audience=student` 印的一樣（各版本自己的支持，沒有 Bloom 標記）。
3. **教師版**：差異化學習單是每個版本一份教師版（「教師版（基礎版＝A 版）」…），附各版本的答案、評分說明、依據、Bloom 標記與分層說明；改版前的分層練習照舊：所有版本的題目各一次、依序編號，附答案、依據與 Bloom 標記（〔Bloom：分析 Analyze〕）與區塊的 Bloom 摘要，另印版本與層次的對應（「基礎版：記憶＋理解＋應用（附提示）；…」）。

- 用的是學習單**目前**的版本（之後的修改、`revise` 都會反映）。檔名：`<對話標題>_教學套件.docx`（`Content-Disposition` 同學習單匯出，UTF-8 檔名）。
- 404：不是自己的對話、或這一輪不在這個對話；400：這一輪不是 `kit`；409：這一輪還在跑（「教學套件還在產生，好了之後再下載。」）。`failed` 的教學套件照樣可以下載成功的那一部分（缺的部分印一行說明）；兩部分都沒有 → 409。

### `resources`（找教學資源）

不呼叫模型。混合檢索：有教材時用「教材標題＋前兩段」，否則用 `topic`，取前 8 個課綱條目（知識庫課綱搜尋的同一套檢索，只列出有關聯的條目）。另外以關鍵字比對老師自己教材庫的教材（標題與內文），取前 5 份，不含這個對話的教材。兩者都沒有時 `note` =「知識庫裡沒有找到相關條目。」；`note` 最後一律是「外部資源（影片、網站）搜尋還沒有開放。」。`interaction_id` 為 null。

### 舊的 `ask` 與 `revise`（唯讀）

這兩種輪次已經不能新建（`POST /turns` 與 `POST /prep-sessions` 回 400），被「對話」（`chat`）取代，舊輪次照舊載入與顯示。`ask` 存的 `result` 是 `{ answer, follow_ups }`；`revise` 存的是 `{ reply, changed_block_ids, version_no, pictures }`，兩者存下來的 `progress` 也照舊顯示。後台 `prep_ask`、`prep_revise` 兩個提示詞與它們的 `ai_interactions` 紀錄保留（`prep_ask` 仍可在後台試產生）。

## 對話（`kind = "chat"`，Migration `0056_prep_chat.sql`）

底部的輸入框只有一個：老師問問題、要求修改，或兩者一起。設計與流程見 `docs/PREP_CHAT.md`；這裡只列介面。

- `POST /api/prep-sessions/:id/turns { kind: "chat", request, image_ids?, worksheet_id? }` → 202 與整個對話（背景執行，照舊輪詢）。沒寫 `kind` 也是 chat。`worksheet_id` 只在老師選了「不是最新的」那份時才送，必須是這個老師在這個對話裡的學習單（對話做的，或對話是為它開的；否則 404）；沒有時用最新的，對話還沒做出學習單時用它為之而開的那份（見「從學習單開啟備課對話」）。`POST /api/prep-sessions { kind: "chat", request }` 也可以開新對話。`ask`、`revise` 不能再新建（400）；舊輪次照舊顯示。
- `PrepKind` 多了 `"chat"`。`PrepTurn.result`（`kind = "chat"`）：

```ts
interface PrepChatResult {
  answer: string;
  follow_ups: string[];            // ≤3
  changes: Array<{ target: "block" | "picture" | "vocabulary"; block_id: string | null;
                   label: string; summary: string }>;   // 伺服器比對前後的學習單產生
  not_applied: Array<{ label: string; reason: string }>;
  version_no: number | null;       // 這一輪寫成的版本；沒有修改是 null
  undoable: boolean;               // 目前還能整輪復原
  tool_calls: number;
}
```
- 進度：`PrepTurn.progress` 每次工具呼叫一步（「讀 C 區」「修改 C 區」「重畫 C 區的圖」…）。
- `POST /api/prep-sessions/:id/turns/:turn_id/undo`：整輪復原，寫成一個新版本（`cause = "undo"`），回傳更新後的 `PrepTurn`。404 別人的對話；409（`{ error: { message } }`）沒有可復原的修改、或被改的區塊之後又改過。圖不復原。
- 模型：只用 OpenAI。AI 設定是國網（或示範用的 Anthropic）時，chat 輪次 `failed`，「這個功能需要 OpenAI 模型。…」。
- 紀錄：`ai_interactions`（`module = prep_chat`，每次模型呼叫一列，走 OpenAI Responses API；`input_snapshot.request` 記 `api: "responses"` 與實際送出的 `reasoning_effort`；`usage.cached_tokens`、`usage.reasoning_tokens`）；`usage_logs`：`prep_chat_tool`、`prep_chat_turn`、`prep_chat_undo`。

## 測試用假模型（`AI_PROVIDER=fake`）

| 標記（寫在請求或教材裡） | 效果 |
|---|---|
| `FAKE_BLOCK` | activity／ask：兩次都交出不能用的輸出 → `failed` |
| `FAKE_BLOCK_ONCE` | activity／ask：第一次不能用，重試成功 |
| `FAKE_PREP_NO_PLAN` | activity／kit：活動規劃兩次都不能用（不影響學習單的呼叫）→ `activity` 是 `failed`；`kit` 是 `failed`、學習單保留 |
| `FAKE_PREP_ONE_GROUP` | activity：兩次都沒有語言目標 → 重試後仍照樣 `done`，規劃只有內容目標 |
| `FAKE_PREP_ONE_GROUP_ONCE` | activity：第一次沒有語言目標，重試兩組都有 |
| `FAKE_PREP_FLAT` | activity：兩次都是每一步全班、沒有分工、只有「讀」→ 重試後仍照樣 `done` |
| `FAKE_PREP_FLAT_ONCE` | activity：第一次如上，重試有三種分組與聽說讀寫 |
| `FAKE_SIOP_BLOCK` | SIOP 自我檢核：兩次都不能用 → 檢核 `failed`（產出不受影響） |
| `FAKE_SIOP_PARTIAL_ONCE` | SIOP 自我檢核：第一次漏了最後一項，重試補齊 |
| `FAKE_SIOP_FAIL_FIRST` | SIOP 自我檢核：這一輪的第一次檢核逾時；之後再檢核（再試一次）就成功 |

假模型的活動規劃（第 4 版）有 3 個內容目標，第 2 個用「了解」開頭（伺服器拿掉）；5 個語言目標中伺服器留 2 個、學習策略排第一：一個支持被拿掉的內容目標、一個 `en` 寫成中文、一個的 `relation` 不是「學生要用……，才能……」，都拿掉。第一個內容目標引用第一個候選代碼和一個不存在的代碼（伺服器拿掉），發展活動寫 80 分鐘（限制成 50），只有引起動機以外的步驟也帶了選項（伺服器拿掉）；三步依序是兩人一組（兩人各做什麼）、小組（4 個角色與教師巡視）、個人（帶了一個角色，伺服器拿掉），合起來聽說讀寫都有；每一步的 `bloom` 順序打亂、有重複，發展活動寫了 4 個（伺服器留前 3 個並排序）；關鍵字彙有一個大小寫不同的重複字與一個中文字（伺服器拿掉），高層次問題有一題 remember（伺服器拿掉）。`fake_context` 帶了教師的內容目標或語言目標時，那一組只寫 1 個、文字前面加「（模型改寫）」（伺服器換回教師的原文）。假模型的自我檢核依序判斷每一項：第 3 項「部分符合」、第 17 項「未見」、其餘「符合」，理由提到產出種類。既有的 `FAKE_TIMEOUT`、`FAKE_ERROR`、`FAKE_RUNAWAY`、`FAKE_SLOW` 照舊（寫在教材裡的標記也會出現在自我檢核的訊息裡）。

## usage_logs 新事件

`prep_session_created`（`session_id`、`kind`、`material_id`、`class_id`、`unit_id`、`template_id`、`entry`、`ui_version`）、`prep_session_deleted`（`session_id`、`worksheet_ids`：一起刪除的學習單）、`prep_turn_created`（`session_id`、`turn_id`、`kind`）、`prep_kit_exported`（`session_id`、`turn_id`、`worksheet_id`、`version_no`、`has_plan`、`bytes`）、`prep_activity_exported`（`session_id`、`turn_id`、`bytes`）、`siop_check_rerun`（`session_id`、`turn_id`、`run_no`：教師按了再試一次、重新檢核或開始檢核）。對話做出的學習單照常記 `worksheet_created`（多了 `prep_session_id`）與 `worksheet_generated`。

## SIOP 自我檢核

規則見 `docs/SIOP_DESIGN_RULES.md` 第八節。`/create` 的產出做好後，Manna 依 SIOP 觀察量表檢核**產出上看得到的項目**，每項「符合／部分符合／未見」加一句理由，**不產生總分**；結果是給教師參考的建議。

**哪些產出**：`worksheet`（完整學習單、照我的學習單做）、`comprehension`、`tiered`、`activity`、`kit` 的輪次。輪次變成 `done` 的同一個交易裡開一筆檢核（`running`），在背景跑；所以 `PrepTurn` 一變成 `done` 就帶著 `siop_check`。`failed` 的輪次不檢核。教學套件是一筆檢核，看活動規劃加分層學習單。

**項目**（伺服器的 `prep::selfcheck::ITEMS`，依量表題號；合併的照規格合併）：

| 範圍 `scope` | 項目 |
|---|---|
| `page`：從產出判斷 | 1–2 內容目標與語言目標、3 概念適切、4 補充教材、5 依程度調整、6 有意義的活動、7–8 連結經驗與舊知、9 關鍵字彙、11 任務說明、13 學習策略、14 鷹架、15 高層次思考、16 互動、17 分組、19 母語支持、20 動手操作、21 應用、22 聽說讀寫、27–28 複習、30 評量 |
| `partial`：只看書面的那一部分（`note` 說明） | 12 讓概念清楚的技巧（只看得到書面的視覺輔助）、23–24 教學流程支持目標（只看得到教學流程是否對應目標）、29 回饋（只看得到是否設計回饋的時機） |
| `classroom`：需課堂觀察，AI 不評 | 10 教師語速與用語、18 等待時間、25 學生投入、26 節奏 |

`classroom` 的四項**不送給模型**（不在 prompt、不在 schema 的 enum），`rating` 永遠是 `null`。

**一次呼叫**（`siop_selfcheck` 第 1 版，`max_tokens` 3000），照 `worksheet_bloom_check` 的做法：schema 要求剛好 22 筆，每筆依序是 `id`（22 個題號的 enum，依項目順序）、`reason`（≤100，先寫看到了什麼）、`rating`（「符合」「部分符合」「未見」的 enum）。輸入：產出種類、班級特性、教材（學習單用它自己的教材快照，活動規劃用對話的教材；加段落標記）、**產出的文字版**（不是 JSON：活動規劃逐項列出目標與關係、關鍵字彙、教材、高層次問題、背景連結、每一步的分組／技能／Bloom／思路／分工／巡視／鷹架／選項／課堂用語，與複習評量；學習單列出教師寫的目標、版本、目標、每個啟用的區塊與它的作答指示、字彙、鷹架、每一題（作答方式、Bloom、在哪些版本、選項、答案、依據、基礎版提示）；學習單裡這裡不認得的欄位以「欄位名：值」照印，學習單之後加的欄位也會被看到；最多 16000 字）與 22 個項目。教材與產出在 `ai_interactions` 只記字數與雜湊。伺服器檢查：不是要檢核的題號、`rating` 不是三個之一的拿掉；同一題寫兩次留第一次；有漏的或沒寫理由的 → **重試一次**（temperature +0.4，附上問題）。重試還有漏的，漏的那幾項 `rating` 是 `null`（頁面寫「這次沒有判斷」）。一項都不能用、逾時或錯誤 → 這次檢核 `failed`，`error` 是中文原因；**產出完全不受影響**。

**儲存**：`siop_checks` 一次檢核一列：`turn_id`、`run_no`（這一輪的第幾次，從 1 起）、`status`（`running`｜`done`｜`failed`）、`items`（只存判斷過的 `[{ id, rating: "met"|"partial"|"not_seen", reason }]`）、`error`、`worksheet_id` 與 `worksheet_version_no`（檢核的是哪一版學習單）、`interaction_id`、`created_at`、`finished_at`。同一輪同時只有一次在跑（部分唯一索引）。每次都保留。`running` 超過 `3 × AI_TIMEOUT_SECS + 60` 秒（伺服器重啟中斷）在下次讀取時改成 `failed`（「這次檢核中斷了…請按「再試一次」」）。

```ts
interface SiopCheck {
  id: number; run_no: number;
  status: "running" | "done" | "failed";
  error: string | null;
  worksheet_version_no: number | null;   // 學習單與教學套件：檢核的版本；比 PrepTurn.worksheet.version_no 舊 → 學習單之後改過了
  items: Array<{                         // 量表全部 26 項（含 classroom），依題號順序
    id: string;                          // "1-2"、"3"…"30"
    name: string; question: string;      // classroom 的 question 是 ""
    scope: "page" | "partial" | "classroom";
    note: string;                        // partial：看得到的部分；classroom：為什麼要在課堂上看；page：""
    rating: "met" | "partial" | "not_seen" | null;   // null：classroom，或這次沒有判斷（running／failed 時全部是 null）
    reason: string;                      // ≤100，一句
  }>;
  interaction_id: number | null;
  created_at: string; finished_at: string | null;
}
```

**端點**（只能存取自己的對話；別人的、或這一輪不在這個對話 → 404）

- `GET /api/prep-sessions/:id/turns/:turn_id/siop-check` → 最新一次的 `SiopCheck`；這一輪沒有檢核 → 404「這一輪還沒有 SIOP 自我檢核。」。頁面在 `running` 時每 2 秒問一次。
- `POST /api/prep-sessions/:id/turns/:turn_id/siop-check`（body `{}`）→ 202，新的一次（`run_no` +1，`running`）。用於失敗後的「再試一次」、學習單改過之後的「重新檢核」，以及檢核功能之前做的輪次（`siop_check` 是 `null`）的「開始檢核」。新的一次的 temperature 比上一次高 0.1（最多 +0.4），閘道不會回快取的同一個答案。400：這一輪的種類沒有檢核（「這種產出沒有 SIOP 自我檢核。」）；409：這一輪不是 `done`（「這一輪還沒有完成，沒有可以檢核的產出。」）、這一輪的檢核還在跑（「SIOP 自我檢核還在進行，好了之後再試。」）。

**前端**：每個學習單、課堂活動、教學套件的結果下方有一個「SIOP 自我檢核」區塊。檢核中顯示「Manna 正在做 SIOP 自我檢核…」；完成後是收合的面板，打開是一句說明（這是建議、不是評分，由教師判斷）、每一項的題號、名稱、結果與理由（只能部分判斷的項目標「只能部分判斷：只看得到……」）、最後列出需課堂觀察的四項。失敗時說「這次的 SIOP 自我檢核沒有完成，產出不受影響。」與原因，附「再試一次」；學習單改過之後附「重新檢核」；沒有檢核的舊輪次附「開始檢核」。

## 試用真模型

prompt key：`prep_activity`（第 4 版）、`prep_ask`、`prep_revise`、`siop_selfcheck`（可在管理頁改版本）。程式進入點：`prep::run::start`（各輪次）、`prep::selfcheck::spawn`（自我檢核）；JSON schema 在 `prep::activity_schema`、`prep::ask_schema`、`prep::selfcheck::schema`；教學套件與課堂活動的 DOCX 在 `prep::kit`（`docx`、`activity_docx`，用 `worksheet::export::combined_docx`）。

---

# Phase 2.7：Bloom 認知層次與閱讀理解題／分層練習

以下為**新增**；既有端點只多了選填欄位與回應欄位，舊的學習單照常讀寫。Migration `0014_bloom.sql`。

學習單產生器多了兩種產出：**閱讀理解題**（`comprehension`）與**分層練習**（`tiered`）。兩者都依 Bloom 認知層次出題：每個層次一次模型呼叫，再由另一次呼叫獨立判斷每一題的層次。原本的完整學習單（`worksheet`）流程不變，只是 `tasks` 步驟的每一題也標上 Bloom 層次。

## Bloom（固定六個；伺服器只接受這些 id）

| id | 中文 | 學生要做的事 | 適合的作答方式 | 區塊標題 | 區塊的 `student_tasks` |
|---|---|---|---|---|---|
| `remember` | 記憶 | 回想或找出文本明白寫出的事實 | 選擇題、是非題、填空題、配對題、簡答題 | Find the Facts | 理解內容 |
| `understand` | 理解 | 解釋、改述、摘要、從上下文推知詞義 | 選擇題、填空題、簡答題、配對題 | Understand the Text | 理解內容 |
| `apply` | 應用 | 把文本的概念或語言用在新的情境 | 簡答題、填空題 | Use It | 字彙練習 |
| `analyze` | 分析 | 因果、比較、結構、目的、事實與意見 | 表格整理、圖像組織、簡答題、選擇題 | Look Closer | 推論／預測、比較／分類 |
| `evaluate` | 評鑑 | 根據證據判斷並說明理由 | 簡答題、段落寫作 | What Do You Think? | 評估／提出理由 |
| `create` | 創造 | 根據文本產出新的東西 | 段落寫作、簡答題 | Make Something New | 寫作 |

順序一律是 remember → create。表外的值（設定、題目、`bloom_counts` 的鍵）→ 400，訊息「「x」不是 Bloom 認知層次的選項（remember、understand、apply、analyze、evaluate、create）。」（在「請求內容格式不正確：」之後）。

## 型別變更

```ts
type Bloom = "remember" | "understand" | "apply" | "analyze" | "evaluate" | "create";
type WsOutput = "worksheet" | "comprehension" | "tiered";

interface WorksheetSettings {
  /* …既有欄位… */
  output: WsOutput;                       // 預設 "worksheet"（原本的流程）
  bloom: Bloom[];                         // 目標層次，依 Bloom 順序、去重；空陣列＝六個都出
  question_count: number | null;          // 3–30；null＝預設（閱讀理解題 8、差異化學習單 6）。完整學習單：逐段任務的核心題正好這麼多（#288），null＝依時間或段落
  bloom_counts: Partial<Record<Bloom, number>> | null;   // 每個層次的題數（各 0–12，合計 3–30）；有值時取代 bloom 與 question_count
  content_objective: string | null;       // 內容目標（≤300，一行一項，空字串變 null）；舊的 objective 讀成這一欄（見「SIOP 目標」）
  language_objective: string | null;      // 語言目標（≤300，一行一項）
}
interface WsItem {
  /* …既有欄位… */
  bloom: Bloom | null;                    // 這一題的 Bloom 層次；舊資料是 null。教師可以改或清空
  hint: string;                           // 提示或句子開頭，預設 ""；印在學習單最低的版本（有基礎版就是基礎版；只有一般版的閱讀理解題印在一般版）
}
interface WsBlock {
  /* …既有欄位… */
  bloom: Bloom | null;                    // 依 Bloom 層次產生的區塊：它的層次（重新產生時重跑這個層次）；其他區塊是 null
}
interface WorksheetState { /* …既有欄位… */ request: string; }   // 「教師的要求」（≤2000），沒有時是 ""
interface WsJob { step: "tasks" | "warmup" | "scaffolds" | "exit_ticket" | "template" | "bloom" | "bloom_check"; /* … */ }

// WsSheet（GET …/sheet 與匯出用同一份）
interface WsSheetItem { /* …既有欄位… */
  bloom?: Bloom | null;                   // 只有教師版有這個鍵（沒有層次時是 null）
  hint?: string;                          // 只有基礎版（學生版與教師版）、而且有提示時才有
}
interface WsSheetBlock { /* …既有欄位… */
  bloom_summary?: string;                 // 只有教師版：這個版本裡這一區題目的層次，例如「Bloom：記憶 2、理解 1」；沒有任何題目有層次時沒有這個鍵
}
```

- `WsItem.bloom`、`WsItem.hint` 在 `PUT …/:id { content }` 時重新驗證：層次不在表內 → 400；`hint` 最多 4000 字。
- `bloom_counts` 依 Bloom 順序回傳，值為 0 的鍵保留（「有指定、不出」）；只有值大於 0 的層次會產生。

## 端點變更

| Method | Path | 變更 |
|---|---|---|
| POST | `/api/worksheets` | 新增 `settings?`（**部分** `WorksheetSettings`：有給的欄位取代建議值，沒給的照今天的預設／版型預填）與 `request?`（≤2000） |
| PUT | `/api/worksheets/:id` | `settings` 改為**部分更新**：有給的欄位取代目前的值，沒給的不變（送完整的 `WorksheetSettings` 和以前一樣整份取代）；`minutes`、`question_count`、`bloom_counts`、`objective` 送 `null` 會清空。新增 `request?: string \| null`（`null` 或 `""` 清空） |
| PUT | `/api/worksheets/:id/material` | 換教材時，`output`、`bloom`、`question_count`、`bloom_counts`、`objective` 與 `request` 保留（不是依教材建議的） |

**驗證（400，訊息為中文）**

- `question_count` 不在 3–30 →「題數需為 3 到 30 題；也可以不填。」
- `bloom_counts` 有任一個不在 0–12，或合計不在 3–30 →「每個 Bloom 層次的題數需為 0 到 12 題，合計 3 到 30 題。」
- `objective` 超過 300 字 →「學習目標最多 300 字。」；`request` 超過 2000 字 →「給 Manna 的要求最多 2000 字。」
- `output` 不是三個值之一 →「「x」不是「要做什麼」的選項（worksheet、comprehension、tiered）。」
- **版型只用在完整學習單**：建立或儲存後，學習單有版型而 `output ≠ "worksheet"` →「版型只適用於完整學習單。」。要把有版型的學習單改成閱讀理解題，同一個請求送 `template_id: null`。

## 教師的要求與學習目標

> 學習目標已拆成 `content_objective`（內容目標）與 `language_objective`（語言目標），並成為學習單的 `content.objectives`；變數與帶入方式見「SIOP 目標」。下面是拆開以前的說明，`objective` 現在讀成 `content_objective`。

`request`（存在 `worksheets.request`）與 `settings.objective` 會送進這份學習單**每一次**模型呼叫：

- 新的 prompt（`worksheet_bloom_level`）有自己的變數 `{{teacher_request}}`、`{{teacher_objective}}`（沒有時是「（沒有）」）。
- 既有的 prompt（`worksheet_tasks`、`worksheet_warmup`、`worksheet_scaffolds`、`worksheet_exit_ticket`、`worksheet_template_section`）不必改：它們接在教材註記（`teacher_notes_for_ai`）同一段後面，各自一行「學習目標（教師寫的）：…」「教師的要求：…」。
- 兩者都列在工作的 `context`（「Manna 已帶入的資訊」），只顯示前 80 字。
- 例外：判斷層次的 `worksheet_bloom_check` 不帶這兩者，讓判斷不受教師期待影響。

## 產生：閱讀理解題（`output = "comprehension"`）

`POST …/generate` 建立一輪兩個工作：`bloom`（所有層次的出題呼叫）與 `bloom_check`（判斷、重出與第二次判斷）。後者維持 `running` 直到新版本存好（`phase`「正在把結果組合成學習單」）。

**題數分配**（`worksheet::bloom::plan`）

- `bloom_counts` 有值：照它（值大於 0 的層次）。
- 否則：層次＝`bloom`（空的＝六個），總題數＝`question_count`（沒有時 8）。每個層次至少 1 題，其餘從低的層次開始依序輪流加（記憶、理解、應用、分析、評鑑、創造、再回到記憶…）。8 題六個層次＝2、2、1、1、1、1；12 題＝各 2。題數比層次少時總數照舊（#288：老師填幾題就出幾題）：從最淺到最深平均挑那麼多個層次，各 1 題（3 題＝記憶、分析、創造；4 題＝記憶、應用、分析、創造；5 題＝記憶、理解、分析、評鑑、創造），`reasons` 寫「題數：共 N 題，比層次少，所以從淺到深挑 N 個層次，各 1 題。」

**作答方式**：每個層次可用的作答方式＝該層次適合的作答方式 ∩ 教師勾的 `answer_formats`；交集是空的就用教師勾的；教師沒勾就用該層次適合的全部。

**每個層次一次呼叫**（`worksheet_bloom_level`，鷹架 `SC-WS-BLOOM`），依 Bloom 順序一個接一個（同時跑時，「理解」會重問「記憶」剛出過的題目），`WsJob.phase` 例如「正在出『分析』層次的題目」。`max_tokens` = 400 + 300 × 題數（1500–6000）。

- 輸入：用途（閱讀理解題；差異化學習單用自己的 prompt，見「差異化學習單」，兩者的請求因此不同，閘道不會拿快取的題目回應）、層次的定義、英文題幹、可用的作答方式、題數、學校類型、班級特性、學習目標、教師的要求、加了段落代號（`[P1]`…）的教材、較低層次已經出好的題目（不要重複），以及教師註記（有勾「提供給 AI」時）。
- 輸出 schema（第 1 版；第 2 版把 `instructions` 換成 `steps` 與 `example`，見「差異化學習單」一節的 R5）（欄位照撰寫順序，每個字串與陣列都有上限）：`{ instructions ≤200, items: [正好 n 題] { answer_format: 該層次可用的作答方式（enum）, prompt ≤500, options ≤6×150, answer ≤400, evidence ≤300, paragraph_ids: ["P1"…]（enum，≤3）, hint ≤150 } }`。`paragraph_ids` 由伺服器換成教材的段落 id，聯集成區塊的 `paragraph_ids`。
- **檢查**（和照版型產生的 `evaluate_section` 同一套）：作答方式只能是這個層次可用的；選擇題至少 2 個不重複選項、答案必須是其中之一（只寫字母時換成該選項）；配對題至少 2 個選項；填空題要有 `___`；題幹不可含答案；音節題依字典修正；是非題沒給選項時補 True／False；超過題數由程式只留前面幾題。**記憶、理解**層次每一題都要有逐字依據：不是逐字的依據改成其中最長、至少 5 個字的逐字片段；找不到就算這一題沒通過。其他層次不需要依據，不是逐字的直接清空。
- 沒通過 → **修復一次**（temperature +0.4，附上沒通過的項目）；還是沒通過的題目拿掉；一題都沒有時，這個層次的區塊留空並在 `message` 說明。

**判斷層次**（`worksheet_bloom_check`，鷹架 `SC-WS-BLOOM-CHECK`，`max_tokens` = 300 + 80 × 題數（1000–3000））：所有層次出完後，一次呼叫獨立判斷每一題（不告訴模型原本的目標）：`{ items: [{ id: "Q1"…（enum）, bloom（enum）, reason ≤80 }] }`，每題一筆；漏掉的題目修復一次，之後仍沒判斷的維持目標層次。

- **不符**的定義：判斷的層次比目標低（任何一層；真模型實測 90 題有 9 題「理解」其實只是找事實），或比目標高 2 層以上。
- 不符的題目**重出一次**：每個受影響的層次一次呼叫（同一個 prompt，`phase`「正在重出層次不符的『評鑑』題目」），附上判斷的層次與理由；新題目取代原題、再判斷一次（只判斷新題目）。
- 仍不符（或重出沒有成功）的題目保留，`bloom` 改成判斷的層次，並在 `content.notices` 加一行，例如「第 7 題原本要出『評鑑』，Manna 判斷是『理解』，已改標為『理解』。」（題號是整份學習單依序的編號）。
- 判斷呼叫失敗時題目都標出題時的目標層次，`notices` 說明檢查沒有完成。

**組裝**（程式）：

- 每個層次一個區塊，依 Bloom 順序；`kind = "activity"`；`bloom` = 該層次；標題固定為該層次的名稱（記憶「Find the Facts」、理解「Understand the Text」、應用「Use It」、分析「Look Closer」、評鑑「What Do You Think?」、創造「Make Something New」）；字母不寫在標題裡，由學習單、編輯器與匯出依區塊順序印在前面（「A. Find the Facts」），教師調整順序後也不會對不上；`instructions` 是模型寫的一句英文（沒有時用預設句）；`student_tasks` 見上表；沒有鷹架、沒有暖身、沒有 Exit ticket。
- 題目：`origin = "ai"`，`bloom` = 層次（被改標的是判斷的層次），`hint` 照模型輸出，`levels` = 學習單的版本（`settings.levels`，沒有時是一般版）。
- 一個新的學習單版本（`cause = "generate"`）。
- `content.chosen`：`settings` 是實際用的（`levels`、`bloom` = 實際產生的層次、`question_count` = 總題數），`item_budget` = 總題數，`reasons` 第一條是「Bloom：記憶 2、理解 2、應用 1、分析 1、評鑑 1、創造 1」，再說明題數與版本怎麼決定。
- **產生設定**：閱讀理解題沒有暖身、Word bank（字詞表鷹架）和句型框架，設定頁也不顯示「產生設定」；學習單的 `settings.generation` 裡若有「加入暖身活動」「提供字詞表」「提供句型框架」（建立學習單時的預設，或先前選完整學習單時勾的），產生時不理會，`content.chosen.settings.generation` 也不列（`Output::unused_generation`），只留「顯示學習目標」等有作用的。學習單的 `settings` 原樣保留，改回完整學習單時照舊。設定頁選「閱讀理解題」時說明這一點，需要 Word bank 請改做差異化學習單（各版本附轉折詞）或完整學習單。

## 產生：分層練習（`output = "tiered"`）

> **已由「差異化學習單」取代**（見下一個大節）：三個版本題目相同、只差在支持。以下是改版前的規則，改版前存下的學習單照這個規則顯示與匯出。

和閱讀理解題相同，差別：

- 版本一律是基礎版、一般版、進階版（不論 `settings.levels`）；預設 12 題。
- 每一題的 `levels` 依它的 Bloom 層次（被改標的題目依判斷的層次）：

  | Bloom | 出現在 |
  |---|---|
  | 記憶 | 基礎版 |
  | 理解、應用 | 三個版本（核心） |
  | 分析 | 一般版、進階版 |
  | 評鑑、創造 | 進階版 |

- 每一題都請模型給 `hint`，印在學習單最低的版本（有基礎版就只印在基礎版；只有一般版時印在一般版，不會寫了卻哪一版都不印）。
- `content.chosen.reasons` 另加「基礎版：記憶＋理解＋應用（附提示）；一般版：理解到分析；進階版：理解、應用、分析到創造」。
- 投影時，依 Bloom 層次產生的區塊在某個版本裡沒有任何題目，就不出現在那個版本（區塊字母依序遞補）。

## 原本的完整學習單（`output = "worksheet"`）

流程不變。唯一的變更：`worksheet_tasks` 新增**第 2 版** prompt（第 1 版保留），多一條規則請模型為每一題標 `bloom`，schema 的題目多一個 `bloom` 欄位（六個 id 的 enum）。表外的值由伺服器丟掉（`bloom = null`）。暖身與 Exit ticket 的題目沒有層次。

## 單一區塊重新產生與復原

- 依 Bloom 層次產生的學習單（`content.chosen.settings.output` 是 `comprehension` 或 `tiered`）裡、有層次的區塊（`WsBlock.bloom`；沒有時依固定標題，再沒有時依多數題目的 `bloom`）：`POST …/blocks/:block_id/regenerate` 重跑那個層次的呼叫（題數＝區塊原本的題數；原本沒有題目時用分配的題數），其他區塊的題目列為不要重複；再**只判斷這個區塊**（不符的重出一次、仍不符的改標並加 `notices`）。工作是 `bloom` 與 `bloom_check`，`block_id` 為該區塊。標題保留原本的字母。
- 失敗時區塊維持原樣（`bloom_check` 為 `skipped`）。`undo` 照舊。
- 教師自己新增、沒有層次的區塊，用原本的流程重新產生。

## 學生版與教師版

- **教師版**：投影（`GET …/sheet`）的每一題有 `bloom`；DOCX／PDF 在題目後面印「〔Bloom：分析 Analyze〕」，每個區塊標題下印 `bloom_summary`（例如「Bloom：記憶 2」）。這些是中文字，所以教師版 PDF 需要中文字型（和教師備註一樣）。
- **學生版**永遠沒有 Bloom 標記（投影沒有 `bloom`、`bloom_summary` 這兩個鍵）。
- **基礎版**（學生版與教師版）在題目下方印「Hint: …」；投影的題目有 `hint`。其他版本沒有。
- 詞彙級別檢查會把基礎版印出的提示一起分析（位置寫「第 n 題提示」）。

## 測試用假模型（`AI_PROVIDER=fake`）

每個層次的呼叫依可用的作答方式輪流出題，題目根據各段的第一句；記憶、理解層次以那一句作為依據；每題都有提示。判斷呼叫一律判為目標層次。

| 標記（寫在教材裡） | 效果 |
|---|---|
| `FAKE_BLOOM_MISMATCH` | 判斷把第一個評鑑／創造題判為 `understand`，兩次判斷都一樣 → 重出一次後改標，`notices` 有一行說明 |
| `FAKE_BLOOM_NO_EVIDENCE` | 第一個記憶題的依據不在教材裡，只有第 1 次 → 修復呼叫改正 |
| `FAKE_BLOCK` | 每個層次的呼叫只用表外的作答方式 → 區塊留空並附說明 |

既有的 `FAKE_TIMEOUT`、`FAKE_ERROR`、`FAKE_RUNAWAY`、`FAKE_SLOW` 照舊。

## 資料

- `worksheets.request`（`TEXT NOT NULL DEFAULT ''`，≤2000）。`output`、`bloom`、`question_count`、`bloom_counts`、`objective` 在 `worksheets.settings`（JSONB）裡。
- `worksheet_jobs.step` 新增 `bloom`、`bloom_check`。
- `prompt_versions` 新增 `worksheet_bloom_level`（第 1 版）、`worksheet_bloom_check`（第 1 版）、`worksheet_tasks`（第 2 版）。`scaffolds` 新增 `SC-WS-BLOOM`、`SC-WS-BLOOM-CHECK`。
- 每次呼叫一列 `ai_interactions`（`module` = prompt key）；輸入快照裡的教材、已出過的題目與要判斷的題目只記字數與雜湊。

## usage_logs

`worksheet_created` 多了 `output`。依 Bloom 層次產生時，`worksheet_generated` 多了 `output`、`bloom`（`[層次, 題數]`）、`failed_blocks`、`relabelled`。

## 試用真模型

prompt key：`worksheet_bloom_level`、`worksheet_bloom_check`、`worksheet_tasks`（第 2 版）。程式進入點：`worksheet::ai::start_generation`（`settings.output` 是 `comprehension`／`tiered` 時走 `worksheet::ai::levels`）；題數分配、版本對應、不符的定義與 JSON schema 在 `worksheet::bloom`，檢查在 `worksheet::checks::evaluate_bloom_level`／`evaluate_bloom_check`。

## 備課對話（`0015_prep_bloom.sql`）

備課對話用上面的引擎做學習單，細節併入「Phase 2.6：備課對話」：

- 新的輪次 `comprehension`、`tiered`（`settings.output` 為該值的學習單，不用對話的版型）與 `kit`（教學套件：活動規劃＋差異化學習單，兩者都結束才不是 `running`；任何一個失敗是 `failed`，成功的部分保留）。
- 對話的出題選項 `options: { bloom?, question_count?, bloom_counts?, answer_formats?, objective? }`（建立與 PATCH 都可以給，用本節的驗證規則），和對話的「教師的要求」一起帶進對話做的每一份學習單（`settings` 的同名欄位與 `request`）；`objective` 也送進活動規劃。
- `prep_activity` 第 2 版：每一步多了 `bloom`（≤3，enum，依 Bloom 順序），prompt 多了 `{{teacher_objective}}`、`{{teacher_request}}`。
- 「接下來可以」只建議 `tiered`。建立該輪可帶同一備課的 `worksheet_id`，以已完成的一般版題目為設計參考。
- 教學套件下載：`GET /api/prep-sessions/:id/turns/:turn_id/kit?format=docx`，一份 DOCX：教學流程、每個版本的學生版、教師版（答案與 Bloom 標記）。
- 對話（`chat`）適用最新一份任何種類的學習單；改過的題目保留原本的版本（改版前的分層練習不會變成三個版本都有）。
- 資料：`prep_sessions.options`（JSONB，預設 `{}`）；`prep_turns.kind` 多三個值；`prompt_versions` 新增 `prep_activity` 第 2 版（第 1 版保留）。

---

# 差異化學習單（原名分層練習）與分步作答指示

依 `docs/SIOP_DESIGN_RULES.md` 第三節（T0–T9）與 R5 重新設計 `output = "tiered"`；`閱讀理解題` 的作答指示改成分步驟。Migration `0025_siop_differentiated.sql`。以下取代「Phase 2.7」中「產生：分層練習」一節；改版前存下的學習單照舊顯示與匯出（見最後「舊資料」）。

## 名稱

- 介面名稱「分層練習」改為**差異化學習單**，頁面標題讀作「來做一份 差異化學習單」；網址 `/create/tiered`、`output = "tiered"`、輪次 `kind = "tiered"` 都不變。
- 副標：「同一篇文章做成基礎／一般／進階三個版本。三個版本目標相同，差在提示與支持的多寡。」
- 按鈕名稱（「教師的要求」不算的那些，見 Phase 2.6）同時接受「差異化學習單」與舊名「分層練習」。伺服器的按鈕名稱（`turn.request`）是「差異化學習單」。
- 教學套件與錯誤訊息中的「分層學習單」改為「差異化學習單」（例如「教學套件的差異化學習單沒有完成：…」）。

## 三個版本怎麼不同（T1–T6）

- 三個版本（基礎版／一般版／進階版）用**同一組學習目標**（`content.objectives`，三版頂端都印；差異化學習單產生後 `show_objectives = true`）、**同一組題目**、**同樣的 Bloom 分布**。每一題 `levels` 都是三個版本。
- 差別只在每一題下方的**支持**與**預期的作答**，存在題目的 `tiers`（每個版本一份）。
- 預設 **6 題**（每個層次 1 題；以前的 12 題是分散到三個版本，現在每題三版都有）。`question_count`、`bloom_counts` 規則不變。
- 只用**開放式作答方式**：簡答題、段落寫作、表格整理、圖像組織（各層次適合的開放式作答方式 ∩ 教師勾的；交集是空的就用該層次適合的開放式全部）。教師勾的選擇題、是非題、配對題、填空題不用在差異化學習單。

```ts
type WsSupportKind = "cloze" | "word_bank" | "sentence_frame" | "sentence_starter" | "none";

interface WsItem {
  /* …既有欄位… */
  tiers: WsItemTier[];   // 差異化學習單：每個版本一份，依版本順序；其他題目 []（舊資料沒有這個鍵＝[]）
}
interface WsItemTier {
  level: WsLevel;
  support_kind: WsSupportKind;
  model_sentence: string;   // 克漏字與句型框架挖空前的完整範句（T4）；只在編輯器與資料裡，不印
  support: string[];        // 題目下方印的支持，一行一項；空格是 ___
  word_bank: string[];      // 字庫（克漏字與句型框架：從範句挖掉的字詞）
  answer: string;           // 這個版本預期的答案；只在教師版
  scoring: string;          // 這個版本的評分說明（中文）；只在教師版
}
```

- **支持形式**由多到少（T3）：`cloze` 預填大部分字詞的克漏字 → `word_bank` 字庫 → `sentence_frame` 句型框架 → `sentence_starter` 句首 → `none` 不給支持。各版本可用：

  | 版本 | 可用的形式 |
  |---|---|
  | 基礎版 | cloze、word_bank、sentence_frame |
  | 一般版 | word_bank、sentence_frame、sentence_starter |
  | 進階版 | sentence_starter、none |

  同一題由基礎版到進階版**嚴格遞減**。
- 支持不可以**指出答案位置**（「Look at paragraph 2.」「Read the second paragraph again.」「The answer is in line 3.」、`[P2]`、「第 2 段」），也不可以把題目改簡單（題目三版共用，只寫一次）。一般版與進階版的支持不可以寫出完整答案。
- **句型框架**（T4）：先寫範句（`model_sentence`），再把目標字詞換成 `___`，挖掉的字詞是 `word_bank`；程度越低句構越簡單。克漏字同樣從範句挖空。
- **句首不印字庫**（T3：字庫比句首的支持多）：`support_kind = sentence_starter` 時投影的 `support.word_bank` 一律是 `[]`；版本裡的 `word_bank` 留著（換回別的形式時用得到）。
- **編輯器換支持形式**：由這個版本的 `model_sentence` 與 `word_bank` 依固定規則做出新的支持（`web/src/lib/worksheet/support.ts` 的 `buildSupport`，同樣的輸入一定得到同樣的結果），寫進 `support`／`word_bank` 後照常自動儲存，所以預覽、列印與匯出印的都是存下來的這幾行；教師之後仍可以手改。預填克漏字＝範句挖掉字庫裡的字（字庫沒有範句裡的字時挖掉最長的 1–3 個實詞，加進字庫）；字庫＝只印字庫（沒有字庫時取範句的實詞）加作答線；句型框架＝範句保留代名詞、助動詞、連接詞、疑問詞、介系詞、think／feel 等框架字，其餘每一段換成一個 `___`（沒有字庫時挖掉的字詞成為字庫）；句首＝範句開頭幾個字加「…」。版本沒有範句（克漏字、句型框架、句首）或字庫與範句都沒有（字庫）時，形式照換、原本的支持不動，編輯器說明原因；教師可以在編輯器寫範句後按「依範句重做」。同一次編輯中換回先前用過的形式，會放回那個形式原本的那幾行。
- **答案**（T6）：每個版本各有 `answer` 與 `scoring`。基礎版可接受片語；一般版與進階版要 1–2 個完整句。題目本身的 `answer` 是進階版的答案（給 Bloom 判斷與舊的流程用）。
- **轉折詞**（T5）：每個層次的區塊依語言功能給轉折詞，基礎版最基本的幾個，一般版再加，進階版再加較正式的（例如 first, next, then → previously, subsequently）。印成各版本自己的字詞表鷹架（`kind = "字詞表"`，`levels` 只有那個版本），內容「Linking words for giving reasons: because, so, since」。
- **改寫文本**（T8）：任何版本印出「調整文本」（Simplified text）鷹架時，同一區的原文段落也一起印（投影的 `original_text`，先印原文，再印簡化文本當輔助）。這條規則對所有學習單都適用；差異化學習單的產生本身不寫改寫文本。

## 產生（`worksheet_tiered_level`）

流程與閱讀理解題相同（每個層次一次呼叫，依 Bloom 順序一個接一個，再一次判斷層次），差別：

- prompt key `worksheet_tiered_level`（第 1 版），鷹架 `SC-WS-TIERED`，`WsJob.phase` 例如「正在出『分析』層次的題目與三個版本的支持」。`max_tokens` = 800 + 900 × 題數（2500–8000）。
- 輸入多了學習單的學習目標（`content.objectives` 的中英文，`{{objectives}}`）。
- 輸出 schema（欄位照撰寫順序，字串與陣列都有上限）：

  ```
  { items: [正好 n 題] {
      answer_format（enum，開放式）, prompt ≤500, evidence ≤300, paragraph_ids（enum，≤3）,
      advanced: Version, standard: Version, basic: Version },   // 先寫進階版的完整答案
    steps: [2–5 × ≤150], example ≤300,
    linking_words: { function ≤80, basic ≤4×30, standard_more ≤4×30, advanced_more ≤4×30 } }
  Version = { support_kind（該版本可用的 enum）, model_sentence ≤300, support ≤4×200,
              word_bank ≤10×40, answer ≤400, scoring_zh ≤150 }
  ```

- **檢查**（`worksheet::checks::evaluate_tiered_level`）：題目本身照閱讀理解題的檢查（作答方式、題幹不含答案〔用進階版的答案比〕、記憶與理解的逐字依據…）；再檢查三個版本：
  - 形式是該版本可用的，而且由基礎版到進階版嚴格遞減 → 否則拿掉這一題。
  - 指出答案位置的那一行支持拿掉（並要求修復）。
  - 克漏字／句型框架要有 `___`、範句與字庫；字庫裡不在範句的字詞拿掉；句首要有一行；`none` 的支持清空 → 不合格的拿掉這一題。
  - 每個版本要有答案；一般版與進階版的答案不是完整句（簡答題、段落寫作）或沒有評分說明 → 要求修復，題目保留。
  - 一般版、進階版的支持寫出了完整答案 → 拿掉這一題。
  - 步驟少於 2 個 → 要求修復，之後仍不夠時由程式寫步驟；寫出答案的步驟或範例拿掉。轉折詞依版本累加，基礎版沒有時要求修復。
  - 沒通過 → 修復一次；還是沒通過的題目拿掉（缺一個版本就不是差異化的題目）。
- **判斷層次**：每一題只判斷一次（三版題目相同，Bloom 分布也相同）；重出用同一個 `worksheet_tiered_level` 呼叫。
- **組裝**：每個層次一個區塊；題目 `levels` = 三個版本、`tiers` = 三個版本、`hint = ""`；區塊 `instructions = ""`，作答步驟是程序鷹架（`steps`，三個版本都印，`auto = false`；模型沒給時程式寫，`auto = true`）；範例是「作答示例」鷹架（基礎版、一般版）；轉折詞見上。`content.chosen.reasons` 加分層說明：「差異化學習單：三個版本的學習目標、題目與 Bloom 分布相同，只差在支持的多寡。…」。
- 單一區塊重新產生照舊（重跑 `worksheet_tiered_level`）。
- **用對話修改學習單**：新加的題目出現在三個版本；改過的題目只有在題目文字沒變時保留各版本的支持，題目變了就沒有 `tiers`（三版印同樣的題目、沒有支持），可以重新產生那一區。

## 學生版只印 A／B／C（T0、T9）

```ts
interface WsSheet { /* …既有欄位… */
  version_code: string | null;   // 這個版本的中性代號 "A"／"B"／"C"（依學習單版本的順序）；只有一個版本時 null
  tiering_note?: string;          // 只有差異化學習單的教師版：分層說明
}
interface WsSheetItem { /* …既有欄位… */
  support?: { kind: WsSupportKind; heading: string; lines: string[]; word_bank: string[] };  // 這個版本的支持；字庫依字母排序
  scoring?: string;               // 只有教師版
}
interface WsSheetBlock { /* …既有欄位… */
  original_text?: string[];       // 這個版本印了簡化文本時，同一區的原文段落
}
```

- **學生版**（預覽、DOCX、PDF、檔名、教學套件標題）只印中性代號，不印基礎／一般／進階：
  - DOCX／PDF 的姓名欄後面印「Version A」；PDF 頁尾「Version A · 1/2」（只有一個版本時頁尾只有頁碼）。用「Version」是為了和區塊字母（「A. Find the Facts」、舊的「Part A · …」）分開。
  - 檔名 `<檔名>_A版_學生版.docx`（只有一個版本時 `<檔名>_學生版.docx`）。
  - 題目下方印這個版本的支持：「Sentence frame: …」「Fill in the blanks: …」「Start like this: …」，字庫印「Word bank: a  /  b」。
- **教師版**保留程度名稱：橫幅「Teacher reference · Basic version (students' sheet: Version A) · …」、PDF 頁尾「Basic (Version A) · 1/2」、檔名 `<檔名>_基礎版_教師參考版.docx`；每題印這個版本的「Answer: …」「Scoring: …」，橫幅下印分層說明。
- 代號的順序存在學習單內容的 `student_order`（`Content.student_order`）：學習單**第一次產生時隨機排**（例如基礎版＝B、一般版＝C、進階版＝A），重新產生時沿用，所以學生不會從「A」猜出哪一版支持最多（T9）。教師版、教學套件與預覽照這個順序印對應（「教師版（基礎版＝B 版）」）。沒有 `student_order` 的舊學習單（或它沒有剛好列出學習單的版本時）照版本在學習單的順序：基礎版＝A、一般版＝B、進階版＝C。這個規則適用於所有有兩個以上版本的學習單（完整學習單、照我的學習單做也是）。
- **字詞表放在學習單最後**：內容的 `vocabulary_at_end`（`true` 時才有這個鍵；預設各區各印各的）。為 `true` 時，投影（`GET …/sheet`、DOCX、PDF、教學套件、詞彙級別檢查）把各區的字詞表合成一張（同一個字只列一次）放在 `end_words`，印在最後一區之後（標題「Key Vocabulary」），各區的 `vocabulary` 是空的；區塊內容裡的 `vocabulary` 不動（編輯、重新產生照舊）。重新產生整份學習單時沿用這個選擇。只是內容的一個欄位，老師勾選後和其他編輯一樣由 `PUT /api/worksheets/:id` 存成新版本。
- **教學套件**：學生部分的標題「學生版（A 版）」「學生版（B 版）」「學生版（C 版）」；差異化學習單的教師部分是每個版本一份教師版，標題「教師版（基礎版＝A 版）」…（各版本的支持、答案與評分說明不同）。改版前的分層練習照舊印一份合併的教師版與舊的對應說明。
- 編輯器與備課對話的預覽：學生版標示「Version A」，預覽的名稱是「A 版 學生版」；分頁（基礎版／一般版／進階版）與教師版照舊用程度名稱。

## 閱讀理解題的分步作答指示（R5）

- `worksheet_bloom_level` **第 2 版**（第 1 版保留）：不再寫一句 `instructions`，改寫 `steps`（2–5 個，依學生實際操作的順序，每個步驟一個陣列元素）與選填的 `example`（用不在學習單上的問題示範或部分完成的範例）；提示不可指出答案位置。
- 輸出 schema：`{ items: [正好 n 題] {…同第 1 版…}, steps: [2–5 × ≤150], example ≤300 }`。
- 區塊：`instructions = ""`；步驟是程序鷹架（和完整學習單同樣印成「Step 1: …」）；範例是「作答示例」鷹架（學習單的所有版本）。步驟少於 2 個 → 修復一次，之後仍不夠時由程式寫步驟。寫出答案的步驟或範例拿掉。
- 讀到第 1 版的輸出（只有 `instructions`）時照舊：那一句放在 `instructions`，步驟由程式寫。

## 舊資料

- 不需要資料 migration。改版前存的分層練習：題目沒有 `tiers`（讀成 `[]`），照舊依 `levels` 分到各版本、基礎版印 `hint`；學生版一樣只印 A／B／C；教學套件照舊印合併的教師版。
- 改版前存的閱讀理解題：區塊照舊印一句 `instructions`。

## 測試用假模型

`worksheet_tiered_level`：題目同閱讀理解題的假模型；三個版本依序輪流用（基礎版、一般版、進階版）＝（句型框架、句首、不給）、（克漏字、字庫、句首）、（字庫、句型框架、不給）；三個步驟、一個範例、轉折詞（記憶層次沒有）。`worksheet_bloom_level` 的假模型改成第 2 版的形狀（`steps`、`example`）。

| 標記（寫在教材裡） | 效果 |
|---|---|
| `FAKE_TIER_LOCATION` | 每一次呼叫：第一題的基礎版支持多一行「Look at paragraph 1 again.」→ 要求修復，那一行被拿掉 |
| `FAKE_TIER_FLAT` | 第 1 次：第一題的一般版和基礎版一樣多支持 → 修復呼叫改正 |
| `FAKE_BLOCK` | 只用表外的作答方式 → 區塊留空並附說明 |

## 試用真模型

prompt key：`worksheet_tiered_level`（第 1 版）、`worksheet_bloom_level`（第 2 版）、`worksheet_bloom_check`（第 1 版，不變）。程式：`worksheet::tiered`（形式、代號、schema）、`worksheet::checks::evaluate_tiered_level`、`worksheet::assemble::project`（三個版本的投影）。

---

# 圖像組織（Graphic organizers）

作答方式是「圖像組織」的題目可以帶一張**由程式畫的圖表**（不是 AI 產圖）：模型只選類型、寫標題與每一格的參考答案；伺服器檢查後在編輯器預覽、DOCX、PDF 用同一份投影畫出來。學生拿到空白或部分預填的圖表，教師版印出參考答案。依據：docs/SIOP_DESIGN_RULES.md Q2（教學鷹架：圖表組織）、A4（應用活動：完成圖表組織）、T3（基礎版支持最多）。Migration：`0029_graphic_organizers.sql`。

## 八種類型與版面

| `type` | 名稱 | 版面（family） | sections | 每格 cells |
|---|---|---|---|---|
| `t_chart` | T 字表 | columns：有標題的欄，一列一格 | 正好 2 | ≤ 6 |
| `kwl` | KWL 表 | columns | 正好 3（What I Know／What I Want to Know／What I Learned） | ≤ 6 |
| `venn` | 文氏圖 | venn：兩個交疊的圓（只屬於 A／兩者都有／只屬於 B） | 正好 3 | ≤ 5 |
| `sequence` | 順序鏈 | chain：編號方框加箭頭，一列三個 | 3–6 | ≤ 2 |
| `cause_effect` | 因果鏈 | chain | 2–6 | ≤ 2 |
| `problem_solution` | 問題與解決 | chain | 2–4 | ≤ 2 |
| `story_map` | 故事地圖 | rows：左欄標題、右欄作答（Setting／Characters／Problem／Events／Solution） | 正好 5 | ≤ 4 |
| `mind_map` | 心智圖 | web：中心詞在中間，分支在上下 | 3–6 | ≤ 3 |

選這八種：它們是 SIOP 教學鷹架與應用活動提到、高中英文閱讀學習單實際會用的圖表（比較、排序、因果、問題解決、記敘結構、讀前讀後、概念網）。魚骨圖、有分支的流程圖、有日期的時間軸、矩陣沒有收：需要自由版面或兩個以上的維度，表格類的需求已有「表格整理」。

## 資料

```ts
interface WsItem {
  // …
  organizer?: WsOrganizer | null;   // 只在 answer_format 是「圖像組織」時印出；舊題目沒有這個鍵 → 印空白方框
}
interface WsOrganizer {
  type: WsOrganizerType;            // 上表八種之一（存檔時不是這八種 → 400）
  title: string;                    // 印在圖表上方；"" 不印（≤ 200 字）
  center: string;                   // 只有 mind_map 用（≤ 100 字）
  sections: Array<{                 // ≤ 6
    label: string;                  // 欄標題、方框標題或分支（≤ 100 字）
    cells: Array<{                  // ≤ 6
      answer: string;               // 參考答案，只在教師版（≤ 300 字）
      given: string;                // 預填時學生版印的文字（≤ 300 字）
      prefilled: WsLevel[];         // 學生版印 given 的版本；[] 不預填。伺服器排成版本順序
    }>;
  }>;
}
```

- `PUT /api/worksheets/:id` 檢查上面的上限，超過回 400（「一個圖像組織最多 6 格。」等）。存檔不檢查各類型的最少格數（老師可以暫時刪到少於最少），也不調整格數；格數依類型調整只發生在模型的輸出與編輯器換類型時。
- 作答方式換成別的時 `organizer` 留著但不印（換回圖像組織就回來）。

## 投影（`GET …/sheet`、匯出）

**鷹架方框的版面**（issue #289，`assemble::layout_of`）：投影的 `blocks[].supports[]` 多一個選填的 `layout`，預覽、DOCX、PDF 都照它印：
- `{ kind: "fields", caption?: string[], rows: [{ label, given }] }`：組織圖。方框種類是圖像組織或部分完成的大綱，或標題有 organizer／chart／outline／map，而且有兩行以上「標籤: …」時。印成兩欄的表格：粗體的標籤，旁邊是給的字（`given`），空的就是留給學生寫的格子（至少兩行高）。第一個標籤前的其他行是表格上方的說明，之後的是要寫的一列。以前印成「Organizer: Message: Okay.」接一行行「Body signal: ___」，沒有地方寫。
- `{ kind: "checklist", items: string[] }`：檢核表。標題或種類寫明（Checklist、檢核），或兩行以上每一行都是「Did I …?」這類自我檢查時。每一行前面一個勾選框（DOCX 印 ☐，PDF 畫方框）。
- 同一區有一題表格整理，組織圖的標籤大多（六成以上）是那個表格的列標籤或欄名時，這個方框不印：學生不必寫兩次（`project::repeats_a_table`）。

**不跨頁**：PDF 在一個方框（含標題）或一題（題號、題目、選項、版本支持、提示、句型框架，加上第一行作答線或表格的第一列）放不下這一頁時換頁再印；比一頁還長的照常延續。DOCX 的題目、選項、支持、提示與句型框架段落設「與下段同頁」，所有表格的列設「不跨頁斷列」（`cantSplit`）。預覽的列印樣式加 `break-inside: avoid`。

**疊加式教師版**（issue #289，`assemble::overlay`）：`GET …/sheet`、`GET …/export` 加 `base=basic|standard|advanced`（只限 `audience=teacher`，要是這份學習單的另一個版本，否則 400）。印出 `level` 那一版，並標出它比 `base` 多的每一個鷹架：
- 題目以 id 對照：`items[].added: [{ part: "hint"|"frame"|"support"|"organizer", kind }]`。
- 方框以種類與文字對照：`supports[].added: kind`。字義註解以字對照：`glosses[].added: true`。
- `kind` 是 `hint`（💡 提示：提示、句型框架、版本的句首／句型／克漏字、引導問題與其他語言鷹架）、`organizer`（🗂 組織圖）、`example`（📝 作答示例）、`checklist`（✅ 檢核表）、`gloss`（📖 語詞說明：字詞表、字義註解、版本的字庫）。
- `overlay: { base_level, base_code, title, counts: [{ kind, icon, label, count, text }], warnings? }`：版本摘要卡。`title` 例如「一般版（B 版）＝進階版（C 版）＋以下鷹架」（A／B／C 每份學習單打亂，所以一定寫出程度名稱）；`counts` 只列有加上的種類，例如「提示 22 則」「組織圖 4 個」。
- `warnings` 是 #289 的自動檢查裡存好的學習單還可能不符合的項目：只在其中一版的題目（兩版題號會對不上）、作答行數比底稿少、提示可能洩漏答案（`checks::hint_gives_away`）。其他項目由組裝保證：題幹是同一題的、重複的組織圖不印、方框與題目不跨頁。
- DOCX：摘要卡是有框線的方框；加上的方框上面一行「💡 加上的提示」，加上的提示、句型框架、版本支持前面加圖示，都用該種類的顏色。PDF 的字型沒有 emoji：加上的部分旁邊畫一條該種類顏色的直線，摘要卡寫明各顏色（藍＝提示、綠＝組織圖、紫＝範例、青＝檢核表、棕＝語詞說明）。
- 檔名「…_疊加版（一般版＝進階版＋鷹架）_教師參考版.docx」。列印樣式預覽的教師版有「疊加對照」選單、「顯示這個版本加上的鷹架」開關（關掉就剩底稿的樣子）和「下載疊加版 Word／PDF」。

**題目的提示不可洩漏答案**（issue #289，`checks::hint_gives_away`）：提示可以縮小範圍（在哪一段）或提醒策略，但不可直接指出答案在哪個字的前後（「the word immediately before professor」）、透露答案有幾個字（「a two-word phrase」）或詞性（「Check the adjective that describes …」），也不可含有短答案（四個字以下）裡的字（選項字母、True／False 不算）。鷹架步驟的逐題提示與備課對話的 `edit_scaffolds`（`item_hint`）不通過時要求修復、這個提示拿掉；閱讀理解題的提示直接拿掉（記在 `check_results.repairs`）。

**每個版本的題目都相同**（issue #289）：`worksheet_tasks` 不再寫只給基礎版（`tier = support`）或只給進階版（`tier = challenge`）的題目：輸出的 schema 只允許 `core`，`0090_versions_same_questions.sql` 的提示詞寫明各版的題數、順序、題幹與作答要求都相同，想幫程度較弱的學生確認概念的地方寫成那一題的提示；舊格式的 support／challenge 題目被檢查拿掉（`items_wellformed`，記為已修正）。以前多出來的題目讓後面的題號在各版之間錯開。教師在編輯器手動取消某一題的版本仍然可以，疊加版的摘要卡會提醒。

`items[].organizer`（只有印出圖表的題目有）：

```ts
{ type, name /* "T-chart"… */, title, center,
  sections: [{ label, cells: [{ given: string /* 預填的字，空白格 "" */, answer?: string /* 只有教師版，空白格的參考答案 */ }] }] }
```

- 學生版：這個版本預填的格子印 `given`，其他格子空白（作答線或空格）；沒有 `answer`。
- 教師版：預填的格子一樣印 `given`；空白格印 `answer`（教師用的金色）。
- 有圖表的題目 `lines = 0`（圖表取代作答線）。題目層級的 `answer`（評分重點）照舊印在圖表下方。
- 沒有 `organizer` 的圖像組織題目（舊學習單）照舊印一個空白方框。

**DOCX**：Word 原生表格（固定欄寬，可以在 Word 裡改）。columns 與 rows 是表格；chain 是「方框｜→｜方框｜→｜方框」的表格，方框標題前加編號；**venn 用三欄表格近似**（A｜Both｜B，欄標題加底色），因為 Word 的圖形加文字在不同版本的 Word 裡位置不穩、也不好編輯；mind_map 是 3 欄的表格，中心格加底色，分支在上下兩列，中間的列放 ↖ ↑ ↗／↙ ↓ ↘ 箭頭。
**PDF**：真的畫線：columns／rows 是格線（可以在列之間換頁），chain 是方框加箭頭，venn 是兩個橢圓、三區文字，mind_map 是方框與從中心拉出的線。標題和圖表的第一部分一起換頁。
**編輯器與對話頁預覽**：同樣的版面（CSS grid＋SVG）；手機寬度時順序鏈改成直排、箭頭朝下。

## 模型輸出

四個提示詞的 schema 多一個 `organizer`，放在 `options` 後面、`answer` 前面；其他作答方式的題目填 `null`（`anyOf: [organizer, null]`）：

| prompt key | 新版本 | schema 何時有 `organizer` |
|---|---|---|
| `worksheet_tasks` | 4 | 一律（模型可以選任何作答方式） |
| `worksheet_bloom_level` | 3 | 這個層次能用的作答方式有圖像組織時 |
| `worksheet_tiered_level` | 2 | 同上；格子用 `prefill_in` |
| `worksheet_template_section` | 3 | 版型這一區的作答方式有圖像組織（或沒有指定）時 |

（版本號是「目前最新版 + 1」，上表是 main 上的情形。新版本＝前一版全文＋一段圖像組織的規則。）

```
organizer: { type: enum(八種), title: ≤80, center: ≤60,
             sections: [2–6] { label: ≤40, cells: [1–6] { answer: ≤120, prefilled: boolean } } }
差異化學習單的 cell：{ answer: ≤120, prefill_in: "none" | "basic" | "basic_standard" | "all" }
```

伺服器的整理（都不會多花一次修正呼叫，記在 `check_results.repairs`，檢查名 `organizer_wellformed`）：

- 不在八種裡的 `type` → 改成容得下輸出的類型：有 `center` → mind_map；2 格以下 → t_chart；其他 → sequence。
- 格數超過類型的上限 → 刪掉後面的；不到下限 → 補空的格子；格子裡的空格超過上限 → 刪掉後面的；沒有標題的格子用類型的預設標題；`center` 只留給 mind_map。
- 每一段文字壓成一行、去掉 Markdown、截到上限。
- 預填的格子印它的答案（`given = answer`）；答案是空的格子不預填。`prefilled: true` → 三個版本都預填；`prefill_in` → 對應的版本（一定包含基礎版，所以基礎版的預填最多）。
- 每個版本至少留一格給學生寫：某個版本每一格都預填時，預填版本最少的那一格（同樣少時取最後一格）改成不預填。
- 不是圖像組織的題目帶了 `organizer` → 拿掉。圖像組織的題目沒有 `organizer` → 照舊印空白方框。
- 完整學習單（`worksheet_tasks`）的圖表含中文 → `english_only` 不通過（會修正一次），拿掉圖表印成方框。照版型的區塊依版型的指示語言，不檢查。
- 修改學習單（`worksheet_block_revise`）的 schema 沒有 `organizer`：題目保留原本的圖表。

## 編輯器

- 圖像組織的題目在題目下方畫出圖表，標題、中心詞、每一格的標題與空格都直接在圖上改；「圖表類型」可以換（老師寫的標題留著，還是預設標題的跟著換成新類型的預設，格數依新類型調整）；「加一格」「刪除這一格」「＋空格」「×」在類型的範圍內。
- 學生版的檢視改預填的文字，每一格有「預填」勾選：差異化學習單的題目只改目前的版本，其他題目改全部版本；勾起來時空的預填文字先填入參考答案。教師版的檢視改參考答案。
- 作答方式換成圖像組織、題目還沒有圖表時，自動建立一張 T 字表（Topic A／Topic B，可以改）。舊的圖像組織題目顯示「這一題印成空白方框。改成圖表」。

## SIOP 自我檢核

`render_worksheet` 在圖像組織題目下多一行：`圖像組織：因果鏈（cause_effect）｜標題：…｜Cause：It rained.〔預填：基礎版〕｜Effect：…`，第 4 項（補充教材）與第 14 項（鷹架）看得到類型、標題與預填的格子。

## 測試用假模型

每一題圖像組織依題號輪流用八種類型（`fake_organizer`）：標題依類型、答案取自段落的字、第一格預填（差異化學習單：第一格三版都預填，第二格只有基礎版）。`FAKE_ORG_BAD`：完整學習單與閱讀理解題的圖表類型是 `fishbone`、8 格各 3 個空格、全部預填（伺服器改成順序鏈、6 格各 2 個空格、留一格給學生寫）。

## 試用真模型

gemma 可能：把 `organizer` 寫給不是圖像組織的題目（會被拿掉）、圖像組織題目給 `null`（印方框）、把好幾格寫在同一個字串、預填太多格（程式留一格）、選和題目不搭的類型（例如說明文用 story_map）。看 `ai_interactions` 的 `check_results.repairs` 中 `organizer_wellformed` 的紀錄。

# Phase 2.8：照我的學習單做

以下為**新增**；既有端點只多了選填欄位與回應欄位。Migration `0016_mimic.sql`。

老師上傳一份自己以前的學習單（範本），Manna 讀出它的設計（就是「我的版型」，Phase 2.5），再照同樣的樣式為這節課的課文出題。以前要先到 教材庫 → 我的版型 做好版型才能用；現在建立備課對話時直接給範本，一步完成。範本誤放在課文的位置時，Manna 也認得出來。照版型做的學習單，每一題也標上 Bloom 層次。

## 教材看起來是不是學習單（`looks_like_worksheet`）

`Material`（教材庫清單、上傳與貼上的回應、`GET /api/materials/:id`）多一個欄位：

```ts
interface Material { /* …既有欄位… */ looks_like_worksheet: boolean; }
```

- 由程式依文字計分，不呼叫模型（`materials::detect`）。**分數 ≥ 3 就是學習單**：

  | 分數 | 條件 |
  |---|---|
  | +2 | 至少 3 個作答空格：連續 3 個以上底線（`___`、全形 `＿＿＿`）或空的作答括號（`（　）`、`( )`、`()`） |
  | +1 | 表頭欄位：`Name`、`Class`、`No.`、`Date`（首字大寫或全大寫）或 `姓名`、`班級`、`座號`，後面接冒號（`:`／`：`）、底線或行尾 |
  | +1 | 至少 4 行以題號開頭：`1.` `2)` `(3)` `（4）` `A.`…`H)`（前面可以有作答括號，例如 `(  ) 1.`；`3.5 million` 這種小數不算） |
  | +1 | 任務或段落詞：`Task`、`Part`、`Activity` 後面接數字、A–H、羅馬數字、冒號或行尾；`Worksheet`、`Exit ticket`、`Warm-up`（不分大小寫）；`學習單`、`練習` |
  | +1 | 至少 25% 的非空白行有問號（`?`／`？`） |

- 什麼時候算：貼上、修改貼上的文字、上傳（用擷取出來的文字）時計算並存在 `materials.looks_like_worksheet`；網址教材是 `false`。這個欄位在 0016 之前的教材是空的，**第一次讀取時**（清單或單一教材）用同一套規則算好並存起來（`updated_at` 不變）；migration 不另外寫一份 SQL 版本的規則。
- 前端用它提示「這份看起來是一份學習單。要照它的樣式為新課文出題嗎？」；**不會**擋住把它當課文產生。

## 從範本建立備課對話

`POST /api/prep-sessions` 新增 `template_material_id?: number`：老師的學習單範本，教材庫裡自己的、有文字的教材。

- 只能和 `kind: "worksheet"` 一起用，否則 400「範本只適用於完整學習單」。同時給了 `template_id` 時以 `template_id` 為準，`template_material_id` 完全不看（也不檢查）。
- 範本的檢查和 `POST /api/worksheet-templates` 相同（400）：不是自己的或不存在 →「找不到這份教材。」；圖片、影音、網址 →「這份教材沒有文字可以讀…」；讀不到文字 →「這份檔案讀不到文字（可能是掃描檔）…」；超過 30000 字 → 400。任何一項不合格，整個請求 400，什麼都不建立。
- **版型**：沿用老師由這份教材做出的最新一個 `ready` 版型；沒有的話，沿用一個還在讀取（`extracting`）的（同一份範本不會同時讀兩次）；都沒有就建立一個新的版型，和 `POST /api/worksheet-templates` 同樣的新增與抽取（標題是教材標題＋「版型」，記 `worksheet_template_created`，多了 `prep_session_id`）。讀取失敗的版型不沿用。這個版型就是對話的 `template`（`PrepSession.template` 照舊回傳）。
- **第一輪**：版型還在讀取時，這一輪是 `running`、沒有學習單（`worksheet: null`），等版型讀好才建立學習單並照版型產生（和用 `template_id` 時一樣）；之後照舊，學習單產生完就是 `done`。版型已經 `ready` 時，學習單立刻建立。
- **讀取失敗**：這一輪 `failed`，`error` 就是版型的 `error`（中文）；版型維持 `failed`，可以在版型頁按「重試」。在對話裡按「再試一次」（同樣 `kind: "worksheet"` 的新一輪）也會重新讀取這個版型（等同 `POST …/retry`，記 `worksheet_template_retried`，多了 `prep_session_id`），新的一輪同樣等它讀好；原本的教材已刪除時，這個請求 400「原本的學習單檔案已經刪除，無法重試；請重新上傳。」。
- 等待中的版型被刪除時，這一輪 `failed`（「這次要照著做的版型已經刪除了…」）。伺服器重啟會中斷讀取：版型照 Phase 2.5 的規則改成 `failed`，這一輪跟著 `failed`。
- 201 的回應在讀取開始之前讀出，所以新版型的第一輪一定是 `running`、`template.status = "extracting"`。

```ts
interface PrepTurn {
  /* …既有欄位… */
  template: { id: number; title: string; status: "extracting" | "ready" | "failed" } | null;
}
```

- `template`：`worksheet` 輪次照著做的版型（這一輪開始時對話的版型）與它**現在**的狀態；其他輪次、沒有用版型、或版型已刪除時是 `null`。`status = "extracting"` 時 `worksheet` 一定是 `null`。資料存在 `prep_turns.template_id`（刪除版型時變成 null；0016 之前做的輪次依學習單的 `template_id` 補上）。
- `prep_session_created` 多 `template_material_id`。按鈕或工具名稱「照我的學習單做」也不算「教師的要求」。

### `entry`（研究紀錄用）

`POST /api/prep-sessions` 可帶 `entry?: "home" | "create"`：哪一頁開始這個對話（首頁的快速框、或 `/create/:tool`）。只寫進 `prep_session_created` 的 `entry`，並固定帶 `ui_version: 5`（#288 的首頁：拿掉「或直接跟 Manna 說」，「Manna 幫我設計」可以選「學生什麼時候做？」〔邊讀邊做〕＝`worksheet`、〔讀完再做〕＝`comprehension`，並填題數＝`options.question_count`；`4` 是三張卡片「AI 幫我設計」「照我的範本設計」「我想逐步設計」加上「直接跟 Manna 說」的首頁，`3` 是只有前兩張卡片的首頁，`2` 是導覽改版後六張卡片的首頁）。其他值（別的字串、別的型別）一律忽略，記成 `null`，不是錯誤；舊的客戶端不帶 `entry` 也照常。沒有資料表變動。

## 照版型產生：每一題的 Bloom 層次

`worksheet_template_section` **第 2 版**（第 1 版保留）：

- 每一題多一個 `bloom`（schema 是六個 id 的 enum，放在 `answer` 之後），規則文字和 `worksheet_tasks` 第 2 版的第 13 條相同。題目保留它（`WsItem.bloom`）；表外的值丟掉（`null`）。教師版與匯出照 Phase 2.7 印出 Bloom 標記與區塊的 `bloom_summary`，學生版沒有。
- `scaffold` 改成**字串陣列**（每行一項，≤6 行、每行 ≤200 字）：gemma 想換行時會直接結束 JSON 字串。伺服器把各行用換行接起來，照舊變成一個鷹架（程序鷹架依行拆成 `steps`）；讀到舊的字串格式也接受。
- prompt 另外寫清楚各作答方式的格式（配對題的左欄寫在同一行、右欄放 `options`；是非題的 `options` 是 True／False），並要求其他文字欄位不換行。schema 的每個字串與陣列都有上限，欄位照撰寫順序。
- 假模型：每一題都有層次（段落寫作是 `create`，其他依序 `remember`、`understand`、`analyze`），`scaffold` 是陣列。新標記 `FAKE_TPL_BAD_BLOOM`（寫在教材）：每個區塊第一題的層次不在六個之內 → 伺服器丟掉。

## 課文位置放了學習單時的訊息

教材不再因為段數超過 40 而被拒絕（見「長教材」），所以這則附加訊息只剩「教材沒有段落」的拒絕可以接在後面（實際上不會發生：沒有段落就沒有可偵測的文字）。教材看起來像學習單時，網頁在產生前就問（`looks_like_worksheet`，「照這份的樣式做」／「不用，當成課文」）。

## 其他

- `prep_turns` 的「學習單產生完就是 `done`」改成「學習單的產生**開始過**而且結束」：學習單剛建立、產生還沒開始的那一瞬間，不會被輪詢誤判成 `done`（開始失敗時由開始的程式把這一輪設成 `failed`）。
- 資料：`materials.looks_like_worksheet`（BOOLEAN，0016 之前的列第一次讀取時補上）、`prep_turns.template_id`、`prompt_versions` 新增 `worksheet_template_section` 第 2 版。
- 程式進入點：偵測 `materials::detect::looks_like_worksheet`；對話等版型 `prep::run::start`（`spawn_after_template`）；schema `worksheet::template::section_out_schema`。

**抽取提示詞 `worksheet_template_details` v2**：逐段（`per_paragraph = true`）的區塊，`item_count` 是「每一段」的題數，不是全部題數。真模型實測時，一份「每段各問一題、共 4 題」的範本被讀成每段 4 題，套到 5 段的新課文就出了 20 題。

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
| GET | `/api/browse/materials` | `area=reference\|mine`（預設 `reference`）、`q`、`category`、`tag`（可重複，全部都要符合）、`file_type`、`fits_lesson=true`、`sort=relevance\|new\|title`（有搜尋字時預設 `relevance`，否則 `new`）、`cursor`、`limit`（預設 24，最多 60） | `MaterialBrowse`。`area=reference` 有搜尋字且語意索引可用時，還會找出**內容相近**的平台教材（規則見 `docs/SEARCH.md`「語意搜尋」）：它們也算在 `total` 與 facets 裡，`match` 是 `{ fields: ["similar"], snippet }`（`snippet` 是最相近的一段，約 110 字，超過加「…」）；`sort=relevance` 時關鍵字排名與向量排名融合，`new`、`title` 照指定排序。嵌入失敗、逾時或沒設定模型時只用關鍵字，不回錯誤。`area=mine` 不做語意搜尋 |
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
| `OCR_TIMEOUT_SECS` | 每一頁請求的時限，預設 120 |
| `OCR_MAX_PAGES` | 每個檔案最多辨識幾頁，預設 40；其餘略過並註明 |
| `OCR_CONCURRENCY` | 全站同時辨識的頁數（全域 semaphore），預設 2；同時處理的檔案數也以此為上限 |

設定有誤只會關掉 OCR 並在啟動日誌警告。Docker 映像安裝 `poppler-utils`（`pdftoppm`、`pdfinfo`）。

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

# 學習單的圖片

以下為**新增**；既有端點只多了回應欄位。Migration `0021_worksheet_images.sql`。設計見 `docs/WORKSHEET_BLOCK_EDIT_RESEARCH.md` §6（本期做的是 §10 的第 2 期：圖片位置＋OpenAI 產圖；第 3 期「從範例裁圖」還沒做，見最後）。

學習單（一般學習單與「照我的學習單做」）的區塊可以有圖。寫區塊的文字模型在同一次結構化輸出裡多寫 `image_slots`：這裡需要什麼圖、替代文字、圖說。區塊通過檢查並存檔後，伺服器在背景用 OpenAI 的 Image API 產圖（固定的風格前綴，圖裡不放字），存進教材檔案儲存，顯示在學習單、DOCX 與 PDF。產不出來或不該產的位置印成空框，教師版寫明這張圖的用途。老師可以逐張「重畫」（可附一句說明）、「換成我的圖」或「拿掉」。

## 設定（環境變數，README「學習單的圖片」）

| 變數 | 說明 |
|---|---|
| `IMAGE_PROVIDER` | `none`（後端程式沒設時的預設）、`openai`（`docker-compose.yml` 也就是正式環境的預設；要關掉就在 Coolify 設 `none` 再重新部署）、`fake`（測試；`AI_PROVIDER=fake` 且沒設這個變數時的預設） |
| `OPENAI_API_KEY` | `openai` 必填；沒有時圖片關閉並警告 |
| `IMAGE_BASE_URL` | 預設 `https://api.openai.com/v1`；必須是 http(s) |
| `IMAGE_MODEL` | 預設 `gpt-image-2.5-flare` |
| `IMAGE_QUALITY` | `low`／`medium`（預設）／`high`／`xhigh`／`max`／`auto`（`xhigh`、`max` 只有 2.5／2.6 系列） |
| `IMAGE_SIZE` | 預設 `1536x1024`；`auto` 或 `寬x高`，兩邊都是 16 的倍數、16–3840、長寬比 1:3 到 3:1 |
| `IMAGE_TIMEOUT_SECS` | 預設 180 |
| `IMAGE_CONCURRENCY` | 全站同時產圖的張數（全域 semaphore），預設 2 |
| `IMAGE_MAX_PER_WORKSHEET` | 每份學習單自動產生的圖最多幾張（依學習單順序），預設 6；`0` 表示一律不自動產圖 |
| `IMAGE_MAX_REGENERATIONS` | 每份學習單「重畫」的次數上限（所有圖合計），預設 10 |

設定有誤只會關掉圖片並在啟動日誌警告。`ImageConfig` 的 `Debug` 不印金鑰；錯誤只帶 HTTP 狀態（被擋下時另帶 OpenAI 的固定錯誤碼 `moderation_blocked`），不帶回應內容或網址。

**圖片關閉時什麼都不變**：送給文字模型的請求不含 `image_slots` 與圖片規則（閘道快取與以前相同），學習單沒有圖片位置。

## OpenAI Image API（依官方文件，2026-11-17 查核）

- 端點 `POST {IMAGE_BASE_URL}/images/generations`，`Authorization: Bearer {OPENAI_API_KEY}`。
- 送出：`{"model","prompt","n":1,"size","quality","output_format":"jpeg","output_compression":90,"moderation":"auto","safety_identifier"}`。
  - GPT Image 模型一律回傳 base64：`data[0].b64_json`；`response_format`、`url`、`style` 對它們不支援，所以不送。
  - `gpt-image-2.5-flare` 接受：`background`（`transparent`／`opaque`／`auto`）、`quality` 到 `xhigh`／`max`、任意合規的 `寬x高`、`output_format` `png`／`webp`／`jpeg`（另有需另外開通的 `gif`、`svg`）、`output_compression`（jpeg／webp）、`moderation` `auto`／`low`、`n` 1–10、`stream`／`partial_images`、`safety_identifier`（≤128 字）。我們固定用 JPEG（Word 與 PDF 都能放，官方也說比 PNG 快）、`moderation: auto`（不用 `low`）。
  - `safety_identifier` 是教師 id 的 SHA-256 雜湊（`manna-teacher:<id>`），不是姓名或研究編號。
- 回應：`{ created, data: [{ b64_json, generation_id }], usage: { input_tokens, input_tokens_details: { image_tokens, text_tokens }, output_tokens, output_tokens_details: { image_tokens, text_tokens }, total_tokens } }`（`generation_id` 與 `usage` 的形狀依主持人以正式金鑰實測：1024x1024、low 的一張 PNG 約 1.29 MB 的 base64，usage 20／196／216 tokens；當時沒有被組織驗證擋下）。`usage` 只記數字。
- 被安全機制擋下：`error.type = "image_generation_user_error"`、`error.code = "moderation_blocked"`（可能附 `moderation_details`）。只看 `code`，不重試，給老師一般性的說明；`moderation_details` 不記錄（錯誤內容一律不留）。
- 重試：429、5xx、連線中斷各重試一次（間隔 2 秒）；**逾時不重試**（官方說複雜的圖最多約 2 分鐘，逾時的那張可能已經計費）。
- 官方指南：使用 GPT Image 模型前，組織「may need to complete the API Organization Verification」；沒驗證會回 403（老師看到「產圖服務暫時無法使用（HTTP 403）」）。

## 圖片位置（`image_slots`）

```ts
interface WsBlock {
  /* …既有欄位… */
  image_slots?: WsImageSlot[];     // 最多 2 個；沒有時 JSON 裡沒有這個欄位
}

interface WsImageSlot {
  id: string;                      // 伺服器給的，整份學習單唯一：r1b2-p1；重新產生的區塊換新 id（r1b2-r3p1）
  kind: "scene" | "object" | "icon";   // 舊的學習單可能還有 "photo_needed"：現在一樣會產圖（照插圖畫）
  purpose_zh: string;              // ≤80，給老師看：這張圖在這裡做什麼
  prompt_en: string;               // ≤300，給產圖模型：只描述畫面
  alt_en: string;                  // ≤120，替代文字
  caption: string;                 // ≤80，印在圖下方（"" 表示沒有）；字放這裡，不畫在圖裡
}
```

- **誰寫**：圖片開啟時，
  - 一般學習單的逐段任務步驟（`worksheet_tasks`）：每個區塊最多 1 個（一次呼叫寫全部區塊，輸出預算有限），schema 放在 `items` 之後；
  - 照版型產生（`worksheet_template_section`，「照我的學習單做」）：每個區塊最多 2 個，放在最後（先寫區塊，再寫需要的圖）。版型的來源範例是掃描檔、OCR 數到圖（`materials.ocr_pages[].pictures`）時，規則多一行告訴模型範例裡有幾張圖。需要教師自己素材的區塊（`needs_external_material`）通常不會要圖，假模型也不給；
  - 暖身、Exit ticket、閱讀理解題／分層練習、備課對話的「改學習單」不寫圖片位置（改學習單會保留區塊原本的圖片位置）。
- **schema**：每個字串有 `maxLength`、陣列有 `maxItems`，屬性依寫出順序，`kind` 是 enum（scene／object／icon）。圖片規則（prompt key `worksheet_image_slots`，可在管理頁改）以「圖片位置：…」附在 user 訊息後。
- **伺服器清理**（`images::clean_slots`，不會因此多一次修正呼叫）：字串截到上限；寫了網址或 e-mail 的拿掉；模型仍寫出 `photo_needed` 時改成 `scene` 照常產圖（沒有畫面描述就用替代文字）；沒有畫面描述也沒有替代文字的拿掉；重複的拿掉；超過上限的只留前面；`alt_en`／`purpose_zh` 空的由其他欄位補。**需要真實照片的改成 `photo_needed`**：提到地圖、國旗、肖像、名人、總統、國王、歷史、戰爭、地標、紀念碑、商標、品牌、照片，或出現連續兩個大寫開頭的字（`Eiffel Tower`、`Taylor Swift`；`Mrs. Lin` 這種有句點的稱謂不算）。`photo_needed` **從不產圖**，只留空框請老師放。
- **存檔**：`PUT /api/worksheets/:id` 送回的 `image_slots` 照樣檢查：每區最多 2 個、id 1–40 字元且整份唯一、各欄位不超過上限、`kind` 只能是四個值之一，否則 400。編輯器的存檔會原樣送回；老師改區塊、搬移、逐區修改都會保留。
- **重新產生區塊**：圖片開啟時，新區塊用模型新寫的位置（新 id，所以會產新圖；舊圖還在，按「復原上一版」就回來）；圖片關閉時保留原本的位置與圖。

## 產圖

**所有圖片位置都會產圖**（主持人 2026-11-17 決定）：以前地圖、國旗、真實人物、地標、歷史這類「需要真實照片」的位置會跳過、留給老師；現在一律由 AI 畫成插圖，畫得不對由老師重畫、換圖或拿掉（`0026_images_always_drawn.sql`：`worksheet_image_slots` 第 2 版拿掉 `photo_needed`）。舊學習單裡已經被跳過的位置可以直接按「重畫」。

1. 學習單或單一區塊產生完、存檔後（`cause = generate`／`regenerate`），伺服器依學習單順序看每個啟用區塊的圖片位置；從沒有圖片紀錄的位置各新增一筆（`images::enqueue`）：
   - 圖片關閉 → `skipped`；沒有檔案儲存 → `skipped`；
   - 這份學習單自動產生的圖已達 `IMAGE_MAX_PER_WORKSHEET` → `skipped`（「…已經到上限；這一張可以按「重畫」，或上傳自己的圖。」）；
   - 其他 → `queued`，開一個背景工作。
2. 背景工作（`images::job`）：等全站的產圖名額（`IMAGE_CONCURRENCY`）→ `running`。工作開始時這個位置已不在學習單上（區塊被重新產生了）就 `skipped`，不呼叫模型。
3. 提示 = 固定風格前綴（prompt key `image_style` 的 system_text）＋ user_template（`Picture: {{description}}{{teacher_note}}`）：
   > Simple flat vector illustration for a Taiwanese senior-high English worksheet. Clean outlines, soft limited palette, plain white background, one clear subject, classroom-appropriate. No text, letters, numbers, labels, logos, watermarks or brand names anywhere in the picture. No real or famous people.

   重畫時老師的說明附在後面（`Teacher's note: …`）。每張圖記下用的是第幾版風格。
4. 解碼後重新編碼：轉正、最長邊縮到 1536 px、透明處變白、存成 JPEG（品質 85），去掉 EXIF 等所有中繼資料；存到 `worksheet-images/w<學習單>/<圖片 id>-<亂數>.jpg`。
5. 失敗（逾時、HTTP 錯誤、被擋下、讀不出圖、存不進去）→ `failed`，`message` 是給老師的一句話；學習單印空框。

## 型別

```ts
type WsImageStatus = "queued" | "running" | "done" | "failed" | "skipped" | "removed";

interface WsSlotImage {             // 一個圖片位置目前的圖
  slot_id: string;
  block_id: string;
  status: WsImageStatus;            // skipped：沒有送去產圖；removed：老師拿掉了
  source: "generated" | "upload" | "none";
  image_id: number | null;          // done 時才有
  width: number | null;             // 存好的 JPEG 的像素
  height: number | null;
  message: string | null;           // 為什麼沒有圖（給老師看）
  updated_at: string;
}

interface WorksheetImages {
  enabled: boolean;                 // 這個環境有沒有開 AI 產圖
  regenerations_left: number;
  slots: WsSlotImage[];             // 只有有紀錄的位置；沒有紀錄的位置視為空框
}

interface WorksheetState {
  /* …既有欄位… */
  images: WorksheetImages;
}

interface WsSheetBlock {            // GET /sheet 的投影
  /* …既有欄位… */
  images?: WsSheetImage[];          // 印在作答指示之後；沒有時沒有這個欄位
}

interface WsSheetImage {
  slot_id: string;
  status: Exclude<WsImageStatus, "removed">;   // 拿掉的不印
  image_id: number | null;
  width: number | null;
  height: number | null;
  alt: string;
  caption: string;
  ai_generated: boolean;
  purpose?: string;                 // 只有教師版
  message?: string | null;          // 只有教師版
}
```

## 端點（都只限學習單的擁有者；別人的 → 404，未登入 → 401）

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/worksheets/:id/images` | – | `WorksheetImages`（產圖中時前端每 2 秒問一次） |
| GET | `/api/worksheets/:id/images/:image_id` | Bearer 權杖（`If-None-Match` 選填） | 200 `image/jpeg`；304。`ETag` 是圖的 SHA-256，`Cache-Control: private, max-age=3600`，`Vary: Authorization`，`X-Content-Type-Options: nosniff`。舊的（被換掉的）圖也讀得到 |
| POST | `/api/worksheets/:id/image-slots/:slot_id/regenerate` | `{ hint?: string }`（≤200 字，不能有網址） | 202 `WorksheetImages`（這個位置 `queued`） |
| POST | `/api/worksheets/:id/image-slots/:slot_id/upload` | `multipart/form-data`，欄位 `file`：png、jpg、webp、gif，≤10 MB（與教材圖片相同的檔頭檢查） | 200 `WorksheetImages`（`done`，`source = "upload"`） |
| DELETE | `/api/worksheets/:id/image-slots/:slot_id` | – | 200 `WorksheetImages`（`removed`） |

- **重畫**：圖片關閉 → 503；沒有檔案儲存 → 503；沒有這個位置 → 404；這張正在產生 → 409；這份學習單的重畫次數用完 → 409（「…已經重畫 10 次，到上限了；可以上傳自己的圖。」）。自動產生時因上限被略過的位置也可以重畫（算在重畫次數裡）。
- **換成我的圖**：不是圖片 → 400；檔頭與副檔名不符或讀不出來 → 400；沒有檔案儲存 → 503。上傳的圖同樣轉成 JPEG（最長邊 1536 px，去掉中繼資料）。這張正在產生時直接取代（產圖工作在下一次寫入時停下）。
- **拿掉**：這個位置不再印出；重畫或上傳就會回來。
- 這三個動作都只動那一張圖，**不會產生新的學習單版本**，也不受「Manna 正在產生這份學習單」的限制。每次都新增一筆紀錄成為目前的圖，舊的保留。
- `GET /api/worksheets/:id`、`/sheet`、`/export` 讀取時，開始超過 `IMAGE_TIMEOUT_SECS × 2 + 120` 秒、這個程序也沒有在做的產圖改成 `failed`（「產圖中斷了…」）。

### 加一張圖（issue #355）

上面的重畫／換成我的圖／拿掉都對「已經有的位置」做；這一期可以給一個區塊**新增**一個位置（`MAX_SLOTS_PER_BLOCK = 2`），圖由老師上傳或由 Manna 畫。與那三個動作不同，這兩個端點**會產生新的學習單版本**（`cause = "pictures"`），也受「Manna 正在產生這份學習單」的限制。

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| POST | `/api/worksheets/:id/blocks/:block_id/pictures` | `{ description, caption? }` | 202 `WorksheetState`（新位置 `queued`） |
| POST | `/api/worksheets/:id/blocks/:block_id/pictures/upload` | `multipart/form-data`，欄位 `file`、選填 `caption` | 200 `WorksheetState`（`done`，`source = "upload"`） |

兩個都回 `WorksheetState`，也就是與 `GET /api/worksheets/:id` 相同的 JSON：`content.blocks[i].image_slots` 多一個位置，`images.slots` 也列出它（`queued`，之後 `running`／`done`，`IMAGE_PROVIDER=fake` 直接 `done`）。

- **`description`**（請 Manna 畫必填）：`crate::text::collapse_ws` 後是空的 → 400「請寫一句要畫什麼。」；超過 `PROMPT_CHARS`（300）→ 400（`max_chars_400("要畫什麼", &description, PROMPT_CHARS)`）；有網址（`names_a_resource`）→ 400「要畫什麼不能有網址。」
- **`caption`**（選填，預設 `""`）：`collapse_ws`；超過 `CAPTION_CHARS`（80）→ 400（`max_chars_400("圖說", &caption, CAPTION_CHARS)`）；有網址 → 400「圖說不能有網址。」
- **上傳**：`file` 的檔頭檢查與大小上限同「換成我的圖」，`caption` 的檢查相同。沒有檔案 → 400「請選擇要上傳的圖片。」；不是圖片 → 400「只能上傳圖片（.png、.jpg、.webp、.gif）。」；位元組讀不出來 → 400「這張圖讀不出來（可能已損壞），請換一張。」

**錯誤的順序**（上面的內文檢查之後）：

1. 不是自己的學習單 → 404（`store::owned`）。
2. 請 Manna 畫：圖片關閉 → 503「這個環境沒有開啟 AI 產圖；請上傳自己的圖。」（`MSG_DISABLED`）。兩個都是：沒有檔案儲存 → 503（`state.storage()?`）。
3. Manna 正在產生這份學習單（`ws_ai::is_running`）→ 409「Manna 正在產生這份學習單，好了之後再加圖。」；有配合新課文調整在跑 → 409（`crate::worksheet::ai::adapt::ensure_not_adapting`）。
4. 最新的內容裡沒有這個區塊 → 404「找不到這個區塊。」
5. 這個區塊已經有 2 個位置 → 409「這一區已經有 2 個圖片位置了；可以在原本的圖上按「重畫」或「換成我的圖」。」
6. 只有請 Manna 畫：這份學習單自動產生的圖已達 `state.images.config().max_per_worksheet` → 409「這份學習單自動產生的圖已經到上限（{max} 張）；可以上傳自己的圖。」（算的方式同 `enqueue`：`source = 'generated'` 且不是重畫的列，依 `slot_id` 去重）。

**新位置**：`kind` 一律 `SlotKind::Scene`；id 用 `actions::unique_slot_id(&content, block_id, &format!("a{}", latest.version_no + 1), 1)`（整份學習單唯一）；加在區塊 `image_slots` 的**最後**。

| | `purpose_zh` | `prompt_en` | `alt_en` | `caption` |
|---|---|---|---|---|
| 請 Manna 畫 | `clip(description, PURPOSE_CHARS)` | `description` | `clip(description, ALT_CHARS)` | 老師填的 |
| 上傳我的圖 | 「老師上傳的圖」 | `caption` | `clip(caption, ALT_CHARS)` | 老師填的 |

**寫入**（一個交易；`store::lock_latest` 鎖住學習單並取回最新版）：

1. 圖片列。請 Manna 畫：INSERT `worksheet_images`（`source 'generated'`、`status 'queued'`、`started_at clock_timestamp()`）`RETURNING id, started_at`，commit 後 `job::spawn(state, id, started_at)`。上傳：位元組在交易**外**檢查並重新編碼（同 `replace_with_upload`），再寫一筆 `source 'upload'`、`status 'done'`、`current TRUE`（`storage_key(ws.id, id)`、`content_type`、位元組、長寬、SHA-256）。
2. 新的學習單版本：內容加上新位置、`content.normalise()`，`store::insert_version` 帶 `VersionSource::Pictures { action: "add", block_id, block_ids: vec![block_id], slot_id, image_id, hint: String::new() }`（`cause = "pictures"`），接著 `store::set_version_pictures(…, saved.version_no, &undo::snapshot_json(&undo::snapshot(&mut *tx, ws.id).await?))`。
3. 一筆 `worksheet_block_history`，讓「復原上一版」把這張圖拿掉：`block` 是前一個區塊、`after_block` 是後一個、`version_no` 是新版本、`picture_undo = PictureUndo { slots: vec![SlotChange { slot_id, added: true, before: None, after: Some(image_id) }] }.to_json()`。
4. `log_usage(&mut *tx, teacher_id, "worksheet_image_added", json!({ worksheet_id, block_id, slot_id, source, version_no, … }))`；上傳多記 `original_bytes`、`stored_bytes`、`width`、`height`，產圖多記 `description_chars`。**從不記描述文字、圖說或圖。**

**修改歷程與復原**：`cause = "pictures"`、`action = "add"` 的版本在修改歷程顯示「加了一張圖」。剛加完就按「復原上一版」（`POST /api/worksheets/:id/blocks/:block_id/undo`），這個區塊回到沒有該位置的樣子，那一張圖的列不再是 `current`。

**重畫沒有描述的位置**：`prompt_en` 是空的、老師的說明也是空的（例如上傳時沒填圖說）→ `regenerate()` 回 400「這張圖沒有畫面描述；重畫時請寫一句要畫什麼。」

**前端**：區塊工具「更多…」在「重新產生」後面多一項「加一張圖」（鎖住時不能按），打開 `AddPictureDialog`（標題「在 {region} 加一張圖」），關閉時焦點回到「更多…」的按鈕。對話框問「圖從哪裡來」，兩個選項：「上傳我的圖」（預設勾選）與「請 Manna 畫」；圖片關閉時沒有這兩個選項，只有上傳的欄位與一句「這個環境沒有開啟 AI 產圖，可以上傳自己的圖。」。這一區已經有 2 個位置時，對話框只有「這一區已經有 2 個圖片位置了。可以在原本的圖上按「重畫」或「換成我的圖」。」與「知道了」（對話框右上角的 × 已經叫「關閉」）。送出前檢查：上傳沒選檔 →「請選擇要上傳的圖片。」；請 Manna 畫但描述（trim 後）是空的 →「請寫一句要畫什麼。」。`useWorksheet` 的 `addPicture` 會先存未儲存的編輯（失敗 →「沒有儲存成功，所以還沒加上圖：{failed}」）；`onAdd` 回傳訊息就用 `ErrorText`（`role="alert"`）顯示、對話框留著，回傳 `null` 才關閉。

## 學習單與匯出

- `GET /api/worksheets/:id/sheet`：每一區的 `images` 依區塊裡的圖片位置排列，`done` 的帶 `image_id`，其他是空框；拿掉的不列。
- **DOCX**：圖放在作答指示之後，置中，最寬 4.2 吋、最高 3 吋（維持長寬比），是 Word 原生的內嵌圖片（`word/media/imageN.jpeg`，有替代文字）；下面是圖說（斜體）。沒有圖的位置是一個置中的虛線框（約 10 × 4.6 cm），教師版框裡寫「請放一張圖：用途」。教師版在 AI 產的圖下面標「AI-generated picture」（英文，所以教師版 PDF 不會因此需要中文字型）。
- **PDF**：同樣的位置與規則（`krilla` 開啟 `raster-images`）；圖最寬為內文寬的 62%、最高 210 pt。
- `usage_logs` 的 `worksheet_exported` 多了 `pictures`（印出的圖與框）與 `pictures_embedded`（實際放進去的圖）。
- 教學套件（`/prep-sessions/:id/turns/:turn_id/kit`）的學習單是分層練習，沒有圖片位置，不受影響。

## 前端

- **編輯器**（`/worksheets/:id`）與**備課對話的學習單預覽**：圖在作答指示之後（`SlotPicture`），圖片用帶權杖的請求取得（object URL）。產圖中顯示「Manna 正在畫這張圖…」並每 2 秒問一次；沒有圖時是虛線框，寫出用途與原因。教師版在 AI 產的圖下面標「AI 生成」。
- 每張圖的工具：「重畫」（展開一個選填的說明欄，例如「改成晴天」）、「換成我的圖」、「拿掉」，以及「還能重畫 n 次」。`photo_needed` 沒有重畫；圖片關閉時只有上傳與拿掉。拿掉後編輯器留一行「這一區的圖已經拿掉了（不會印出）」與工具，可以再放回來。
- 這些動作不經過自動存檔。

## 紀錄

- **`ai_interactions`**（`module = "worksheet_image"`，`scaffold = SC-WS-IMAGE`，`prompt_version_id` = 用的 `image_style` 版本）：每一次呼叫一筆，重試是 `attempt = 2`、`retry_of`。`input_snapshot` 只有學習單、圖片、位置的 id、`kind`、是否重畫、**提示的字數與 SHA-256**、老師說明的字數與 SHA-256、風格版本、請求設定（model、size、quality、n、output_format、output_compression、moderation）；`output` 只有圖的位元組數、SHA-256 與 `usage` 的 token 數。**從不記提示文字、老師的說明或圖。** 被擋下是 `blocked`，逾時 `timeout`，其他 `error`（`error_detail` 只有狀態）。
- **伺服器日誌**：只有 id、張數、位元組數、長寬、耗時。
- **`usage_logs`**：`worksheet_images_queued`（`queued`、`skipped` 張數）、`worksheet_image_finished`（狀態、失敗種類、位元組數、耗時）、`worksheet_image_regenerated`（說明字數、已用次數）、`worksheet_image_uploaded`（原檔與存檔位元組數、長寬）、`worksheet_image_removed`。
- **`worksheet_images`**：每筆嘗試的狀態、來源、說明（老師打的字，重啟後續做需要）、提示的字數與 SHA-256、模型與設定、風格版本、存檔位置、大小、長寬、SHA-256、`interaction_id`。

## 重啟

啟動時（應用程式只跑一個實例），上一個程序留下的 `queued`／`running` 一律接手：換一個新的 `started_at`（每一次寫入都以它為條件，所以舊容器若還在跑，下一次寫入就停）再產一次。圖片或檔案儲存現在沒有開啟時改成 `failed`（「系統更新後無法繼續產這張圖…」）。（`images::recover`）

## 測試用假模型

- `IMAGE_PROVIDER=fake`：回傳一張 48 × 32 的 PNG（顏色依提示而定），回應形狀與正式 API 相同（`data[0].b64_json`、`generation_id`、`usage` 20／196／216）。提示裡的標記：`FAKE_IMG_FAIL`（HTTP 503，兩次都失敗）、`FAKE_IMG_BLOCKED`（`moderation_blocked`）、`FAKE_IMG_TIMEOUT`（逾時）、`FAKE_IMG_SLOW`（2 秒）。
- 假文字模型（請求有 `image_slots` 時）：逐段任務的第一個區塊一個 `scene` 位置；教材有 `FAKE_IMG_PHOTO` 時第二個區塊要一張地圖（描述帶 `FAKE_IMG_FAIL`，這張會失敗、留空框）；版型的每個區塊一個（需要教師素材的區塊除外）。教材裡的 `FAKE_IMG_*` 標記會帶進畫面描述。

## 費用與上限

- 每份學習單：自動產生最多 `IMAGE_MAX_PER_WORKSHEET`（6）張，重畫最多 `IMAGE_MAX_REGENERATIONS`（10）次；以研究文件的估價（`medium`、1536x1024 約 US$0.041–0.053 一張），一份學習單最多約 16 張、US$0.85；一般情況（3 張、重畫一半）約 US$0.2。
- 每位老師每月的上限還沒有做（研究文件 §11 第 3 點待主持人決定）。

## 還沒做（之後的期）

- **從老師的範例找出圖（第 3 期）**：抽版型時讀出範例裡的圖（OCR 的 `Picture` bbox 已存在 `materials.ocr_pages`；DOCX 的 `word/media` 與有文字層的 PDF 還沒讀），用視覺模型描述，對應到版型區塊的圖片位置；裝飾性的圖可以直接裁用。目前版型沒有「這一區有圖」的資訊，所以照版型產生時是由文字模型依每一區的內容判斷要不要圖；範例是掃描檔（OCR 數到圖）時，圖片規則後面多一行「這位老師的範例學習單裡有 N 張圖…」當提示（`images::sample_pictures`）。
- 圖放在某一題旁邊（研究文件的 `position: item:<id>`）：目前一律放在區塊的作答指示之後。
- Openverse／Wikimedia 搜圖、用第一張圖當參考讓整份風格一致（`/v1/images/edits`）、每位老師每月上限、「有 N 張 AI 產生的圖還沒看過」的匯出提醒、把換掉的舊圖換回來的介面、刪除學習單時清掉圖檔（學習單目前只有軟刪除）。

## 程式進入點

`worksheet::images`（`client`：設定、請求與回應、假模型；`job`：背景工作；`clean_slots`、`enqueue`、`regenerate`、`replace_with_upload`、`remove`、`decorate`、`bank_for`、`recover`）、`worksheet::export::{docx_with_images, pdf_with_images}`、`routes::worksheets::{images_state, image_file, regenerate_image, upload_image, remove_image}`；前端 `web/src/components/worksheet/SlotPicture.tsx`。測試 `api/tests/worksheet/worksheet_images.rs`、`web/src/__tests__/worksheetImages.test.tsx`。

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

`POST /api/auth/google/register`，body `{ school_track: "general" | "vocational" | "comprehensive"; display_name?: string; public_name?: string }`，要帶註冊票 cookie（`public_name` 規則同 `PUT /api/me/public-name`）。

- `school_track` 必填（一般、技職、綜高三選一），之後要改得找主持人；沒帶或值不對 → 400。`display_name`（稱呼）選填，規則和 `PUT /api/me/display-name` 相同（最多 20 字，不能有換行或控制字元）→ 400。**這兩項先檢查，填錯不會用掉票。**
- 票已用過、過期、不是註冊票 → 401。「開放註冊」在發票之後被關掉 → 403（票不作廢，重新開放後還能用）。這個 Google 帳戶同時已在另一個分頁註冊完成 → 409。
- 建帳號：`role = teacher`、`consent_scope = pending`、`identity_map` 一列（`google_sub_hash`、加密的 Email）。研究編號沿用 `T-{西元年}-{流水號}`，年份用台灣時間，流水號三位數起（`T-2026-001`），取同一年現有最大號＋1；在交易裡用 advisory lock，同時註冊不會撞號。
- 帳號只在這一步建立，和 session 同一個交易：不會留下半途而廢的帳號。成功回 `{ token, teacher }`，票作廢並清掉 cookie。

## 存什麼

| 欄位 | 內容 |
|---|---|
| `identity_map.google_sub_hash` | `sub` 的 SHA-256（hex），UNIQUE。不用金鑰，所以加密金鑰出問題時登入照常 |
| `identity_map.email_enc` | Google 回的 Email（轉小寫），AES-256-GCM（`IDENTITY_KEY`，每筆隨機 nonce；格式：版本位元組＋12 位元組 nonce＋密文） |
| `identity_map.assigned_email_enc` | 主持人指定、還沒有人用來登入的 Email，同樣加密；綁定成功就清掉 |
| `teachers.disabled_at` | 停用時間 |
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

- **登入頁 `/login`**：先讀 `GET /api/auth/config`。`google: true` 時主按鈕是依 Google 品牌規範的「使用 Google 帳戶繼續」（白底、灰框、四色 G，`web/src/components/GoogleButton.tsx`），一句說明（開放註冊時「第一次使用會建立新帳號」，關閉時說明只有已有帳號的老師能登入）和「隱私說明」連結。`google: false` 時顯示「目前無法登入：這個站還沒有設定 Google 登入。請聯絡計畫團隊。」；讀不到這個端點時顯示「連不上伺服器，請稍後重新整理再試。」。`?error=` 依上表顯示中文說明（`web/src/lib/googleLogin.ts`）；`?next=` 照伺服器的規則檢查後帶給 Google 登入。
- **`/login/google`**：呼叫一次 `finish`（React 重跑 effect 也只呼叫一次，票只能用一次）。已有帳號：存 token 後進 `next`（`/dashboard` 是獨立頁面，整頁導過去）。新帳號：「完成註冊」畫面——學校類型（普高／技高／綜高，必選）、稱呼（選填）、隱私說明摘要與完整說明的連結；送出後進首頁。票過期或被拒時顯示伺服器的訊息和「回到登入頁」。
- **隱私說明 `/privacy`**：不需登入，Google 的 OAuth 同意畫面也連到這頁。存了什麼（Email 加密、只有主持人看得到；Google 帳戶編號的雜湊；研究編號、學校類型、稱呼；備課內容，研究資料只用研究編號）、不存什麼（姓名、頭像、Google 密碼；只向 Google 要 Email 與帳戶編號）、聯絡與刪除方式（`PRIVACY_CONTACT`，文字由主持人提供）。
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

# 學習單：逐區修改與註記

設計見 [WORKSHEET_BLOCK_EDIT_RESEARCH.md](WORKSHEET_BLOCK_EDIT_RESEARCH.md) §4–§5。Migration `0020_worksheet_block_revise.sql`（兩張新表、prompt `worksheet_block_revise` 第 1 版、鷹架 `SC-WS-BLOCK-REVISE`）。既有端點只多了選填欄位；舊的學習單照常讀寫。

`0044_block_revise_scaffolds.sql`：**「改這一區」涵蓋整區，鷹架、字詞表與 Glossary 也在內**（見「一次修改」）；`worksheet_block_revise` 新增一版提示詞（接在當時最新的文字後面，舊版保留；使用者訊息不用改，這些內容在 `{{block_detail}}` 裡），`SC-WS-BLOCK-REVISE` 的 `support_form` 補一句。建議卡（`WsProposal.changes.extras`）列出鷹架、字詞表與 Glossary 的修改，「採用」整個區塊一起寫入，復原與修改歷程用的是整個區塊，所以一併還原。編輯器的字詞表上方也有「刪除」（整張表，不經 AI）。

教師在產生好的學習單上指定**一個區塊**（或選取區塊裡的一段文字），寫下註記或一句話，Manna 只改那一區。結果是一個**修改建議**（proposal）：學習單在教師按「採用」之前完全不變；採用後寫成一個新版本（`cause = "revise"`），被取代的區塊放進 `worksheet_block_history`，所以「復原上一版」照常可用。

## 資料

- `worksheet_comments`：教師的註記。錨點 = `block_id` + `field`（`block`／`title`／`instructions`／`item`）+ `item_id`（`field = item`）+ 欄位文字中的 UTF-16 位移（選字時才有）+ `quote`／`prefix`／`suffix`。`share_with_ai`（「提供給 AI」）預設 `true`；`status` = `open`（待處理）／`applied`（已依此修改）／`dismissed`（已略過）；`proposal_id` = 套用它的那次修改。註記**不是學習單的一部分**：投影（`/sheet`）、DOCX、PDF 都沒有它。
- `worksheet_block_proposals`：一個區塊的修改建議。`base_block` 是送給模型時的區塊原樣；`round` 是這一區第幾次請 Manna 改；`status` = `running`／`proposed`／`accepted`／`rejected`／`stale`／`failed`；`decided_at` 在採用、放棄（或關掉失敗的那一個）時寫入。一份學習單同時只有一個 `running`（partial unique index）：同一份學習單的不同部分同時呼叫會互相重複（`docs/WORKSHEET_BLOCK_EDIT_RESEARCH.md` §5.4）。
- 修改**不是**學習單的背景工作（`worksheet_jobs`）：它在採用前什麼都不寫，所以不鎖編輯器、不讓預覽變成進度條。

## 型別

```ts
type WsCommentField = "block" | "title" | "instructions" | "item";
interface WorksheetComment {
  id: number; worksheet_id: number;
  block_id: string; field: WsCommentField; item_id: string | null;   // 建立時的位置
  quote: string; note: string; share_with_ai: boolean;
  status: "open" | "applied" | "dismissed"; proposal_id: number | null;
  anchor: {                                  // 每次讀取時重新定位
    status: "ok" | "moved" | "lost";         // lost：區塊或題目已經不在了
    block_id: string | null;                 // null：區塊不在了（例如重新產生了整份）
    item_id: string | null; start: number | null; end: number | null;
  };
  created_at: string; updated_at: string;
}
interface WsProposal {
  id: number; worksheet_id: number; block_id: string;
  status: "running" | "proposed" | "accepted" | "rejected" | "stale" | "failed";
  instruction: string; comment_ids: number[]; whole_block: boolean; round: number;
  reply: string;              // Manna 說它改了什麼（≤200，含沒有通過檢查而維持原樣的說明）
  error: string | null;       // failed／stale 的原因
  base_version_no: number;
  before: WsBlock;            // 送給 Manna 時的區塊
  block: WsBlock | null;      // 改好的區塊（proposed 之後）
  changes: { title: boolean; instructions: boolean;
             items: Array<{ id: string; change: "kept" | "modified" | "new" | "removed" }>;
             // 鷹架、字詞表、Glossary 裡改了、新增或刪除的（沒變的不列；舊的伺服器沒有這一欄）
             extras?: Array<{ group: "scaffold" | "word" | "gloss";
                              id: string;       // 鷹架的 id；字詞表與 Glossary 是字（小寫）
                              label: string;    // 鷹架的種類（句型框架…）或字
                              change: "modified" | "new" | "removed" }> } | null;
  interaction_id: number | null; accepted_version_no: number | null;
  created_at: string; finished_at: string | null; decided_at: string | null;
}
```

`WsSheet` 的每一題多了 `id`（題目在學習單裡的 id，註記錨在它上面）。

## 端點（皆需登入；只能存取自己的學習單、註記與修改，其他人的回 404）

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/worksheets/:id/comments` | – | `WorksheetComment[]`，依區塊、題目、位置排序（區塊不在了的排最後） |
| POST | `/api/worksheets/:id/comments` | `{ block_id, field?, item_id?, start?, end?, quote?, note?, share_with_ai? }` | `WorksheetComment`。`field` 省略時有 `item_id` 是 `item`，否則 `block`。`start`／`end` 是欄位文字（學生版印出的、去掉頭尾空白的標題／作答指示／題幹）中的 UTF-16 位移；引文與前後文由伺服器從學習單取。位移對不上而有 `quote` 時，伺服器在欄位裡找那段文字；找不到就照存 `quote`、標在整個欄位（例如分層練習印出的標題是「Part B · …」，存的是「Part A · …」）。區塊或題目不在最新版本 → 400；`note` > 2000、`quote` > 500 字 → 400；一份學習單最多 500 則 |
| PATCH | `/api/worksheets/:id/comments/:cid` | `{ note?, share_with_ai?, status?: "open" \| "dismissed" }` | `WorksheetComment`。`applied` 只由「採用」設定（400） |
| DELETE | `/api/worksheets/:id/comments/:cid` | – | `{ deleted: true }`（只刪註記） |
| POST | `/api/worksheets/:id/blocks/:block_id/revise` | `{ instruction?, comment_ids?, whole_block? }` | 202 `WsProposal`（`running`）。要有 `instruction`（≤2000）或註記：`comment_ids` 的每一則都要在這一區、`open`、`share_with_ai`（否則 400）；兩者都沒給時用這一區所有待處理、提供給 AI 的註記，一則都沒有 → 400。區塊不在 → 404；學習單正在產生 → 409；已有修改在跑 → 409（「Manna 正在改另一區…」）。這一區還在等決定的建議先放到一旁（`proposed` 記為 `rejected`，並寫一筆 `teacher_decisions` reject），所以「再改一次」就是再送一次 |
| GET | `/api/worksheets/:id/proposals` | – | `WsProposal[]`：每一區最新的那一個，只列還在等教師的（`running`、`proposed`，以及還沒關掉的 `failed`、`stale`） |
| GET | `/api/worksheets/:id/proposals/:pid` | – | `WsProposal`（輪詢用） |
| POST | `/api/worksheets/:id/proposals/:pid/accept` | `{}` | `{ proposal, pictures, worksheet: WorksheetState }`。在一個交易裡：確認最新版本裡這一區**和 `before` 完全相同**（之後被改過 → 這個建議變成 `stale`，回 409，什麼都不寫）→ 新版本（`cause = "revise"`，`source` 見「復原與修改歷程」）→ 舊區塊進 `worksheet_block_history`（附 `proposal_id`、採用後的區塊 `after_block`）→ 這次用到的註記標成 `applied` → 同一輪的其他建議關閉 → `teacher_decisions` 記 `adopt`。其他區塊之間改過不影響。可以採用的是 `proposed`，或「再改一次」放到一旁、同一輪還沒結束的 `rejected`（見「同一輪的各次建議」）；其他 → 409；學習單正在產生 → 409 |
| POST | `/api/worksheets/:id/proposals/:pid/reject` | `{}` | `WsProposal`。`proposed` → `rejected`（記 `teacher_decisions` reject），註記維持待處理；`failed`／`stale` 只是關掉（「知道了」）。`running` 或已經決定過 → 409 |

### 同一輪的各次建議（`0034_append_only_history.sql`）

「再改一次」不會讓前面的建議消失。這一區從上次改動以來（`base_block` 相同、還沒採用也沒放棄）的所有建議叫**同一輪**：

- `WsProposal.earlier`（只在 `GET /proposals` 的每一項上，沒有就省略）：同一輪較早的建議（`rejected`、`proposed` 內容都還在，舊的在前）。前端在建議框標題做「‹ 第 2 次（共 3 次） ›」，預設顯示最新一次，每一次各有自己的差異、說明、要求與圖片動作。
- `worksheet_block_proposals.set_aside_at`：被「再改一次」放到一旁的時間（`status = rejected`，仍保留 `proposed` 內容）；`round_closed_at`：這一輪結束的時間（採用其中一次，或教師按「放棄」「知道了」）。結束後那一輪的建議都不能再採用（409「這個修改已經處理過了。」）。
- 採用一個較早的建議：用同一個 `accept` 端點。一樣要求這一區和那個建議的 `before` 完全相同，否則 **409「這一區之後改過了，這個版本不能直接採用。」**，什麼都不改（同一輪的其他建議不受影響）；Manna 還在改這一區 → 409。成功時：被採用的記 `accepted`；還在 `proposed` 的最新一次記 `rejected` 並寫一筆 `teacher_decisions` reject（「採用了同一輪的另一次建議」）；其他已被放到一旁的只記 `round_closed_at`。**先前「再改一次」那筆 reject 原樣保留，只新增一筆 `adopt`**（同一個 `ai_interaction` 先有 reject 再有 adopt，晚採用的資料也留著）。圖片動作照採用的方式執行。
- 「放棄」結束整輪；「再改一次」用目前顯示的那一次的要求再問，新的一次加進同一輪。
- 研究紀錄：`usage_logs` `worksheet_block_revise_accepted` 的 payload 多 `attempt_no`（採用的是第幾次）、`attempts`（同一輪共幾次）、`attempt_proposal_ids`（同一輪的 proposal id，舊的在前）。

## 一次修改（`worksheet_block_revise`）

背景一次呼叫（重試一次），經過與備課對話相同的呼叫與紀錄（`generation::call`：每次嘗試一列 `ai_interactions`、`max_tokens` 一定設、重試時溫度 +0.4 並列出沒通過的檢查、教材只記字數與雜湊）。`max_tokens` = 1000 + 220 × 可寫的題數（2500–6000）。第 n 次修改同一區（`round`）溫度從 0.2 起每次 +0.1，訊息裡也寫明「這是第 n 次、上一次的改法教師沒有採用」，所以請求一定不同（閘道會快取相同的請求）。

**輸入**：這一區的標題、作答指示和每一題（代號 `Q1`、`Q2`…，附學生版題號、作答方式、Bloom 層次、選項、參考答案），**以及學生版這一區印出來的其他部分，各有代號**：鷹架 `S1`…（程序鷹架列出每一步；句型框架、引導問題、作答示例等列出內容，附印在哪些版本與標題）、字詞表 `W1`…（學生版的 Word／Meaning／級別 表格，每一列一個字，附級別或「指示用語」與解釋）、Glossary `G1`…。每一類沒有時寫明「（沒有）」，所以模型說「這一區沒有」時對得上看到的內容（`block_detail`，`ai/revise.rs::extras_detail`）；這一區的註記（`[Q2]「引文」→ 註記`、`[作答指示]`、`[整區]`；只有這次用到的）；可以修改的範圍；其他區塊的標題與題幹（唯讀，避免重複）；學習單的學習目標（不得修改）；照版型做的區塊附上版型的指示語言、指示語寫法、題型樣式與設計習慣；依 Bloom 層次產生的區塊註明固定層次；需要教師提供素材的區塊註明不得編造；班級特性、教師寫的學習目標與要求、勾了「提供給 AI」的教材註記；教材（段落標記）。不送學生資料。

**輸出 schema（依寫出順序）**：`{ title ≤150, instructions ≤500, items ≤max(n+6, 12): [{ source: enum("Q1"…, "new"), keep: boolean, answer_format: enum, prompt ≤600, options ≤6×150, answer ≤400, bloom: enum }], scaffolds: [{ source: enum("S1"…, "new"), action: enum("keep","change","remove"), kind: enum, content ≤1200, steps ≤12×300 }], words: [{ source: enum("W1"…, "new"), action: enum, word ≤60, meaning ≤200 }], glossary: [{ source: enum("G1"…), action: enum("keep","remove") }], picture_actions, reply ≤200 }`。`title`／`instructions` 寫空字串表示不改；`keep` 為 true 的題目只寫代號與標籤，內容寫空字串。`scaffolds`、`words`（最多比現有的多 5 筆）、`glossary` 只需列出要改、要刪或要新增的；沒列出的一律保留（所以輸出被截斷也不會誤刪）。`max_tokens` 另加 400 + 90 × 鷹架、字詞與 Glossary 的筆數（上限 4000）。

**伺服器怎麼組回去**（`worksheet::revise::merge`，從存著的區塊出發，只換模型改的地方）：

- `keep: true` 的題目**原封不動**沿用存著的那一題（id、教師改過的字、`levels`、`hint`、`purpose`、`origin` 都不變），不採用模型抄回的文字。
- 修改的題目保留 id、`levels`、`hint`、`purpose`，換掉作答方式、題幹、選項與 Bloom 層次；參考答案變了才換答案與依據。內容和原本一樣的不算修改。`origin` 改成 `ai`。差異化學習單的題目只有在題幹沒變時保留各版本的支持與答案（`tiers`），題幹變了就沒有 `tiers`。新題目有新 id（`<block>-p<proposal>n<k>`），出現在學習單的所有版本（差異化學習單每一題都在三個版本）。依 Bloom 層次產生的區塊，每一題都用那個層次。
- 模型看不到的欄位（教師備註、`template_section_id`，以及之後加的欄位，例如圖片）全部沿用。
- **鷹架、字詞表、Glossary 也是這一區的一部分**（Issue：教師說「不要單字表格」三次，Manna 三次回答「這一區沒有單字表格」，因為以前送給模型的只有標題、指示與題目，輸出也沒有放鷹架的欄位）。範圍開放（整區）時模型可以：
  - 鷹架（`worksheet::revise::merge_scaffolds`）：`remove` 刪除；`change` 程序鷹架換 `steps`（空白步驟拿掉，1–12 步）、其他鷹架換 `content`（不可為空），id、種類、`levels`、標題保留，`origin` 改成 `ai`，內容沒變不算修改；`new` 新增，`kind` 只能是句型框架、引導問題、作答示例或清楚的分步指示及完成順序，`levels` 是這份學習單的版本，id 是 `<block>-p<proposal>s<k>`，一次最多新增 5 個。
  - 字詞表（`merge_words`）：`remove` 刪一列（每一列都 remove 就是整張表不見）；`change` 只能換 `meaning`（不可為空；換的是英文字義 `definition`，原來的中文字義 `meaning_zh` 清空，切到中文時再補），**標了指示用語（`task_word`）的列解釋由程式決定，模型寫什麼都不採用**，字與級別不動；`new` 新增一個字：要是英文字或片語（≤60 字元）、有解釋、**真的出現在教材或這一區的文字裡**（容許詞尾變化）、表裡還沒有，**級別由程式查詞彙表（`vocabulary::word_level`），不用模型寫**，`paragraph_id` 與例句取自第一個出現的段落；一次最多新增 5 個。
  - Glossary（`merge_glosses`）：只能 `remove`。
  - 沒通過上面任一項的修改：該項維持原樣（新增的不加入）、列進重試的問題、`reply` 後面註明「（鷹架 S2 的修改沒有通過學習單的檢查，維持原樣。）」。
  - 範圍只有標在題目／標題／作答指示上的註記時，三者一律沿用，模型寫什麼都不採用。
- **「這一區沒有 X」的回覆檢查**（`false_absences`，沒有新的檢查名稱，併在 `checks` 的問題裡）：`reply` 在「沒有／找不到／看不到／不存在…」之後 6 個字內出現字詞表（單字表、字詞表、字彙表、word table…）、Glossary、程序鷹架（步驟）、句型框架、引導問題、作答示例或鷹架的名稱，而改完之後這一區**還有**那一部分 → 失敗：重試時會告訴模型「回覆說這一區沒有字詞表，但這一區有…」。「沒有改動鷹架」這類說明做了什麼的句子不算。重試後仍是 → 這個建議 `failed`，訊息說 Manna 誤以為這一區沒有那一部分、可以再改一次或直接按旁邊的「刪除」，**不會把那句話轉告教師**（有其他修改時 `reply` 改用預設的「已依你的註記修改這一區。」）。
- **範圍由程式決定**：有一句話、整區的註記或 `whole_block: true` → 整區都可以改（可以新增、刪除、調整順序；模型沒列出的題目就是刪除）。只有標在題目／標題／作答指示上的註記 → 只有那幾處可以改，其他題、標題、作答指示不論模型寫了什麼都沿用原樣，模型沒列出的題目放回原位，題目順序維持；新題目可以加，排在它在模型輸出裡跟著的那一題後面。
- 修改與新題目用照版型產生時的同一套檢查（`evaluate_section` 的每一題檢查：固定標籤、選擇題答案在選項內、題幹不含答案、需要教師素材時不得寫出網址或影片、音節依字典）。沒通過 → 重試一次；重試後還是沒通過的那一題維持原樣（新題目不加入），`reply` 後面註明「（第 5 題的修改沒有通過學習單的檢查，維持原樣。）」。
- 結果和原本完全一樣 → 沒有建議，`failed`：模型的 `reply` 是澄清問題時照實轉告（「Manna 沒有改動這一區：…」）；所有修改都沒通過檢查時說明。逾時、供應商錯誤同樣是 `failed` 並附原因。
- 伺服器重啟會中斷：`running` 超過 `2 × AI_TIMEOUT_SECS + 60` 秒的在下次讀取時結束為 `failed`。

## 註記給模型

- 逐區修改：只有這次用到的註記（見上）。
- **重新產生整份學習單**：所有待處理、提供給 AI 的註記，接在教材註記之後，標題寫明是「教師在上一版學習單上的註記…不是教材原文…不得寫進學生版」，每則寫出它的區塊標題與題號。Job 的「Manna 已帶入的資訊」把它算進「教師註記（提供給 AI）」。重新產生後原本的區塊不在了，註記的 `anchor.block_id` 變成 `null`，前端列在「找不到位置的註記」。
- 備課對話底部的對話（`prep_chat`）沒有變，不讀學習單註記。

## 編輯器存檔的版本檢查

編輯器的自動儲存一律帶 `base_version_no`（它上次看到的 `version_no`）。伺服器在鎖住學習單後比對：最新版本不是那一版、而且這次的 `content` 和最新版本不同 → 409「這份學習單在你編輯的同時有了新的版本（例如在備課對話採用了 Manna 的逐區修改），所以你最近的修改沒有存進去。請重新載入，再改一次。」，**標題、設定等其他欄位也不存**。送的內容和最新版本相同不算衝突。沒有 `base_version_no` 的請求照舊（後存的蓋掉先存的）。編輯器在送出修改與採用之前先存檔（`flush`）。

## 測試用假模型（`AI_PROVIDER=fake`）

假模型修改註記指到的第一題（沒有指定就是第一題）：題幹後面加 " (easier r<round>)"、Bloom 層次 `remember`；其他題 `keep: true`。標記寫在註記或指示裡：

| 標記 | 效果 |
|---|---|
| `FAKE_REVISE_TOUCH_ALL` | 每一題和標題都改（" (touched)"）：範圍限定時由程式還原 |
| `FAKE_REVISE_ADD` | 在最後加一題 |
| `FAKE_REVISE_DROP` | 少列最後一題：範圍允許時刪除，否則放回 |
| `FAKE_REVISE_BAD` | 兩次的修改都用了固定標籤以外的作答方式 → 維持原樣，`failed` |
| `FAKE_REVISE_BAD_ONCE` | 只有第一次如此，重試成功 |
| `FAKE_REVISE_NOTHING` | 全部 `keep`，`reply` 是一個問題 → `failed` 並轉告 |

既有的 `FAKE_TIMEOUT`、`FAKE_ERROR`、`FAKE_RUNAWAY`、`FAKE_SLOW` 照舊。

## usage_logs 新事件

`worksheet_comment_created`（`worksheet_id`、`comment_id`、`field`、`selection`、`share_with_ai`）、`worksheet_block_revise_started`（`worksheet_id`、`block_id`、`proposal_id`、`round`、`comments`、`instruction`（布林）、`whole_block`、`origin`）、`worksheet_block_revise_accepted`（加 `version_no`、`origin`、`auto`）、`worksheet_block_revise_rejected`（加 `status`、`origin`）。不含內容。

## 前端

- **備課對話的學習單預覽**：每一區的工具多了「改這一區」「加註記」，有待處理的 AI 註記時「依註記修改（n 則）」，採用過的區塊「復原上一版」。按「改這一區」，底部文字框前出現「針對 B 區 ✕」，送出就是這一區的修改（不是新的對話輪次）；拿掉標籤或切到「問 Manna」回到整份修改。選取學習單上的文字（標題、作答指示、題幹，或一題的選項）時，選取處下方浮出「已選取第 4 題的「…」 加註記」；選字會對齊整個英文字。新增註記可以「儲存註記」或「儲存並請 Manna 改」。修改進行中那一區顯示「Manna 正在改這一區…」，其他區照常；建議出現在那一區下方：修改的題目附原本的題幹（刪除線）、新增與刪除的題目有標示，下面「採用」「放棄」「再改一次」。採用後那一區重新載入並閃一下。註記列在所屬區塊下方，可以改內容、切換提供給 AI、略過或刪除。
- **編輯器（`/worksheets/:id`）**：區塊工具多了「改這一區」（區塊裡出現一個文字框）、「加註記」和「依註記修改」；每一題多了「註記」。建議與註記顯示在區塊上方；建議還在跑或等決定時，這一區不能編輯。自動儲存遇到 409 時，儲存狀態旁出現「重新載入」。
- 進入點：`web/src/components/worksheet/BlockRevise.tsx`（`useBlockRevise`、`ProposalPanel`、`NoteDraft`…）、`web/src/lib/blockRevise.ts`（`selectionOnSheet`）。

## 程式進入點

`routes::worksheet_revise`；`worksheet::comments`（錨點與註記）、`worksheet::revise`（schema、範圍、`merge`、建議的存取與 `accept`）、`worksheet::ai::revise`（背景呼叫與 prompt 內容）、`worksheet::checks::evaluate_revision`；`store::save_content_over`（存檔的版本檢查）。測試 `api/tests/worksheet/worksheet_revise.rs`、`web/src/__tests__/blockRevise.test.tsx`。

# 學習單：請 Manna 配合新課文調整

挑大題合成時選「請 Manna 配合新課文調整」（`mode: "adapt"`，見 [COMMUNITY.md](COMMUNITY.md)）後，合成的學習單每一區都標成 `pending`（`worksheet_compose_blocks.adapt`），Manna 一區一區用「改這一區」改成新課文，**每一區改好由伺服器自己採用**（同「採用」的函式，寫成新版本；老師不用按）。Migration `0078_worksheet_compose_adapt.sql`。

- **做法**：重用逐區修改，沒有新的提示詞或工作種類。每一區開一筆 proposal：`origin = "compose_adapt"`、`whole_block = true`、`instruction` 是伺服器固定的一段話（保留題型、題數與鷹架種類，內容改依新課文；網頁不顯示它，也不當成老師的習慣記進記憶）。一次一區（同一份學習單同時只有一筆 `running`，佇列開著時 job 在同一個交易建立）。proposal 結束後（`revise::run` 在 `finish` 之後、佇列工作失敗時、`GET` 輪詢時）伺服器依序：把 `proposed` 的採用、再開下一區。採用失敗或區塊在這期間被改過（`stale`）→ 那一區維持原樣，算「沒有成功」。區塊已不在最新版本 → `skipped`。全部處理完 → `status = "done"`。
- **`WsProposal.origin`**：`"teacher"`（預設）或 `"compose_adapt"`。建議卡把後者標成「配合新課文調整」。
- **`GET /api/worksheets/:id/compose-adaptation`**（只有擁有者，別人 404）→ `null`（不是這樣合成的）或 `{ status, finished, total, pending, running_block_id, adjusted, failed, failed_block_ids, skipped }`：`status` = `running`／`done`／`cancelled`；`finished` 為真才算結束（停止後要等正在改的那一區完成）；`adjusted` 是已採用寫進學習單的區數；`failed` 與 `failed_block_ids` 是沒有成功、內容維持原樣的區（可以按「改這一區」再試）；`skipped` 是被刪掉或停止前還沒輪到的區。網頁每 2 秒問一次，這個 GET 也會在沒有別的東西推進時開始下一區（伺服器重啟後的保險）。
- **`POST /api/worksheets/:id/compose-adaptation/cancel`**（只有擁有者）→ `{ cancelled: bool }`：`pending` 全標 `skipped`；正在改的那一區照常完成並採用。沒有在跑時什麼都不做（`cancelled: false`）。
- **守門**：調整進行中（`finished` 之前，含停止後等最後一區），老師自己的「改這一區」、整份產生、區塊重新產生、換教材、改段落選擇都回 409「Manna 正在配合新課文調整這份學習單，完成或停止後再試。」；對已完成的建議按採用／放棄不受限。網頁在這段期間把學習單設成唯讀，每一區寫入後重新載入。
- **回到調整前**：每一區是一個新版本，也可以用該區的「復原」；合成當下的版本就是調整前，在版本紀錄找得到（結束橫幅會提示）。
- **研究紀錄**：`worksheet_block_revise_started`／`_accepted`／`_rejected` 多 `origin`；`_accepted` 多 `auto`（伺服器自己採用為 `true`）；`community_compose_adapt_finished`：`worksheet_id`、`total`、`proposed`（有結果的區數）、`applied`（已採用）、`failed`、`skipped`、`cancelled`。都沒有任何文字。
- **fake provider**：新課文含 `FAKE_REVISE_NOTHING` → 每一區都失敗、內容不變、`status = "done"`；`FAKE_ERROR`、`FAKE_TIMEOUT` 同樣讓每一區失敗。測試：`api/tests/community/community_compose_adapt.rs`。

# SIOP 目標：內容目標與語言目標（G1–G3）與完整學習單的 E1、Q4、V2

依據 `docs/SIOP_DESIGN_RULES.md`。`0022_siop_objectives.sql` 只新增 prompt 與鷹架，沒有改資料表。

## G1：兩個欄位

- 原本一格的「學習目標（選填）」拆成兩格：**內容目標**（`content_objective`）與**語言目標**（`language_objective`），都是選填，各 ≤300 字。一行一項（R1：各一項為原則，最多兩項；教師自己寫的不限制）。伺服器把每一行前後空白去掉、拿掉空行，用 `\n` 接起來；空的是 `null`（不存）。超過 300 字 →「內容目標最多 300 字。」／「語言目標最多 300 字。」
- 出現在：`WorksheetSettings`（`POST`／`PUT /api/worksheets` 的 `settings`，部分更新時送 `null` 清空）、`PrepSessionOptions`（`POST`／`PATCH /api/prep-sessions` 的 `options`）、`CreatePrepSessionRequest.options`。
- **舊資料**：`worksheets.settings`、`prep_sessions.options` 裡的 `objective` 讀成 `content_objective`（舊的一格沒有分內容或語言，範例與用法都是內容目標）；舊的前端送 `objective` 也一樣。回應只有新的兩個欄位。同時送 `objective` 與 `content_objective` 是 400（重複欄位）。資料庫裡的 JSON 不改寫，下一次存檔時才換成新名稱。
- `/create` 的六種產出不再把目標當成「教師的要求」再送一次：`request` 一律是工具名稱（不算教師的要求）。

### 帶進 prompt

| 變數 | 內容 |
|---|---|
| `{{teacher_content_objective}}` | 內容目標，多項用「；」接起來；沒有是「（沒有）」 |
| `{{teacher_language_objective}}` | 語言目標，同上 |
| `{{teacher_objective}}` | 兩組合成一行，給拆開以前的 prompt 版本：「內容目標：…｜語言目標：…」（只有一組就只有那一組）；沒有是「（沒有）」 |

- 每個帶目標的呼叫三個變數都有。prompt 版本的文字用到兩個新變數之一時，另一個也一定送到（沒寫在文字裡就接在訊息最後，標題「內容目標（教師寫的或採用的）」「語言目標（教師寫的或採用的）」），不再附 `{{teacher_objective}}`；兩個都沒用到時附 `{{teacher_objective}}`（標題「學習目標（教師寫的）」）。所以 `prep_activity` 第 3 版、`worksheet_bloom_level` 第 1 版照樣拿到兩組目標（合成一行），新版改用兩個變數即可。
- 各產生器的原則：教師寫的或採用的目標要**照原句使用，不要改寫**。

### 學習單的結構化目標（`content.objectives`）

- 建立學習單（`POST /api/worksheets`，或備課對話的學習單輪次）時，兩個欄位變成學習單的目標：`{ id: "teacher-c1" | "teacher-c2" | "teacher-l1" …, type: "content" | "language", text, student_facing_en（和 text 相同：印在學習單最上面「Today I can …」的那一行）, origin: "teacher", sop_id: null }`，接在從課例帶入的目標後面。
- 有這些目標、請求沒有指定 `settings.generation`、也沒有版型時，`generation` 加上「顯示學習目標」（T1：目標印在最上面，三個版本相同）。
- `PUT /api/worksheets/:id` 的兩個欄位有變（而且沒有正在產生）：學習單的 `teacher-*` 目標換成新的（請求有帶 `content` 就換在它上面，否則換在最新版本上，存成新版本）；原本沒有目標、現在有 → `generation` 加上「顯示學習目標」。課例帶入的目標、教師在學習單上自己加的目標不動。
- 產生時：學習單已有 `teacher-*` 目標 → 照學習單上的（教師可能在學習單上改過字）；沒有（拆開以前存的學習單）→ 依欄位加上。完整學習單的四個步驟以 `O1`、`O2`… 看到它們（`{{objectives_summary}}`，例如「O1（內容目標）：I can …」），不再另外附「學習目標（教師寫的）」；閱讀理解題／分層練習與照版型產生依上表拿到變數或合成的一行。產生出來的版本保留這些目標。
- 前端：學習單「要做什麼」頁的「學習目標」是兩格（`settings` 的兩個欄位）；「從課例帶入的內容」只列不是 `teacher-` 開頭的目標。

## G2、G3：教師沒寫目標時，Manna 先草擬

`POST /api/objective-drafts`（登入即可，同步回應，通常兩次呼叫約 10 秒）。

```ts
interface ObjectiveDraftRequest {
  kind: "comprehension" | "tiered" | "activity" | "kit" | "worksheet";   // 照我的學習單做是 worksheet；也接受 assessment
  material_id?: number;            // 自己的或平台的教材（要有文字；OCR 還在讀 → 409，同建立對話）
  material?: { title?: string; text: string };   // 貼上的文字：只用來草擬，不存進教材庫
  class_id?: number;               // 自己的班級，帶入班級特性（不是自己的 → 404）
  request?: string;                // 教師的要求（≤2000；只是工具名稱的不算）
  stage?: "content" | "language";  // 先決定內容目標，再依它擬語言目標：預設 "content"（只擬內容目標）；"language" 只擬語言目標
  content?: string[];              // stage "language" 必填：教師已決定的內容目標（1–2 句，取前 2 句，各 ≤300 字）；stage "content" 不可帶
  avoid?: string[];                // 「換一組」「換掉沒勾的」：要換掉的句子（最多 8 句），不要重複
  keep?: { code: "C1" | "C2" | "L1" | "L2"; text: string }[];   // 「換掉沒勾的」：教師留下來的目標（最多 3 個、每個代號一個；text 是她現在的句子，改過的也算），新的要和它們搭配；沒有 keep ＝ 整組重擬
}
interface ObjectiveDraftResult {
  interaction_id: number | null;   // 顯示的這一輪草擬；教師的決定記在這一筆
  status: "shown" | "blocked" | "timeout" | "error" | "disabled";
  message: string | null;          // 沒有草稿、或只剩一組時說明
  objectives: ObjectiveDraft[];    // 通過 R1 與 R3 的草稿（只有 stage 要的那一種）；語言目標學習策略在前
  hidden: number;                  // 這一輪沒有通過檢查、沒有列出的數量
  context: AiContextItem[];        // 「Manna 已帶入的資訊」
}
interface ObjectiveDraft {
  index: number;                   // 在這一次呼叫輸出裡的位置＝決定的 item_index（語言目標從 0 起算）
  kind: "content" | "language";
  code: string;                    // "C1" "C2" "L1" "L2"
  text: string;                    // 給學生的 "I can …"（採用時放進欄位的句子）
  zh: string;                      // 給老師的中文（以動詞開頭）
  category?: "strategy" | "function" | "structure" | "vocabulary";   // 語言目標才有（R2 的四類）
  supports?: string;               // 語言目標支持的內容目標代號
  relation_zh?: string;            // 語言目標才有：「學生要用……，才能……」
  check_zh: string;                // 下課前怎麼檢核
}
```

**先內容目標、再語言目標**：語言目標是為了達成內容目標，學生需要用什麼語言（要讀、聽、說、寫出什麼成果，老師看到成果就知道學生有沒有學會內容目標），所以內容目標決定之後才擬語言目標，每次請求只擬一種。第一次請求（`stage: "content"`）擬內容目標；教師決定之後，第二次請求（`stage: "language"`、`content` 帶她留下的內容目標，代號依序是 C1、C2）擬語言目標，`supports` 只能是這些代號，審查（R3）時它們當作已決定的上下文、不再判斷。`objective_draft` 第 2 版起 user template 有 `{{stage_note}}`（說明這次要寫哪一組、語言目標要依哪些內容目標推導）；一次只擬一種，所以輸出 schema 另一組的陣列是空的（`maxItems: 0`）。前端：「請 Manna 擬內容目標」與「產生」（兩格都空）先擬內容目標，按「用勾選的 N 個內容目標，請 Manna 擬語言目標」才擬語言目標（或「只用勾選的 N 個內容目標」略過）；語言目標欄旁的「請 Manna 依內容目標擬語言目標」在內容目標欄有字時才能按。

缺教材或貼上的文字是空的、`kind` 不對、`stage` 不是 content／language、`stage: "language"` 沒有 `content`（或 `stage: "content"` 帶了 `content`）、`keep` 的代號不對／重複／超過 3 個／句子是空的 → 400；沒有開啟 AI → 200 `status: "disabled"`（前端直接產生）。

**流程**（`objectives::draft`；每次呼叫各一列 `ai_interactions`，教材只記字數與雜湊）：

1. **草擬**（`objective_draft`，鷹架 `SC-OBJ-DRAFT`，`max_tokens` 1500）。輸入：用途（工具，例如「閱讀理解題（依 Bloom 認知層次出題…）」；不同工具的請求因此不同）、學校類型、班級特性、教師的要求、這位老師最近 3 次草擬的語言目標類別、以教材做混合檢索的前 8 個課綱條目、加段落標記的教材（全部段落，不設上限；`paragraph_ids` 選了的話只有選的）。輸出 schema（欄位照撰寫順序，每個字串都有上限）：`{ content_objectives: [1–2] { zh ≤100, en ≤180, check_zh ≤100 }, language_objectives: [1–2] { category（enum 四類）, supports（"C1"｜"C2"）, zh ≤100, en ≤180, relation_zh ≤160, check_zh ≤100 } }`——先寫內容目標，再從內容目標推出語言目標。
2. **R1 規則檢查**（程式，`objectives::check_rules`），每一項各自判斷，不合格的拿掉：`en` 是英文、以 "I can" 開頭（"Students will be able to …" 改成 "I can …"）、不超過 30 個字、主要動詞（I can 後的第一個字與 and／or 後的字）不是 learn、know、understand 等看不到表現的動詞；`zh` 有中文、開頭（去掉「學生能」）不是了解、理解、知道、學會…；語言目標的類別是四類之一、`supports` 是通過的內容目標、`relation_zh` 寫成「學生要……才能……」；不重複。**R2**：有學習策略時排到語言目標的第一個——除非最近兩次草擬的語言目標都以策略為主（這時 prompt 請模型這次改用其他三類，讓一個單元的語言目標有變化；「單元」以這位老師最近的草擬近似，備課對話沒有單元）。規則檢查後一組都沒有時，同一次呼叫**重試一次**（temperature +0.4，附上問題）。
3. **R3 審查**（`objective_check`，鷹架 `SC-OBJ-CHECK`，`max_tokens` 900），和 `worksheet_bloom_check` 一樣一次呼叫逐項判斷：`{ items: [正好 n 筆] { id（enum：這一輪的代號）, reason ≤100, problems: ("not_core" | "not_assessable" | "activity" | "not_readable" | "not_needed" | "no_relation")[] } }`。後兩種只用於語言目標（用在內容目標上不算）。有任何問題的草稿**不顯示**；語言目標支持的內容目標沒通過，它也不顯示；審查漏掉的項目重試一次後仍沒判斷的不顯示；審查呼叫失敗 → 這一輪都不顯示（G3）。
4. **再草擬一次**：這次要的那一種沒有通過的草稿時，伺服器再草擬一輪（附上沒通過的原因，並列出已通過、可以照原句保留的目標），一樣經過 2、3。有要的那一種的那一輪優先，否則留下通過較多的一輪。沒有被選的那一輪的草擬記錄標成 `blocked`。
5. 顯示的那一輪的草擬記錄：有草稿是 `shown`，沒有是 `blocked`；`check_results` 記下 `r1_rules`、`r3_judge`、每一項的審查（`verdicts`）、顯示了哪些（`shown`）與程式的修改（`repairs`）。

**教師的決定**：用既有的 `POST /api/ai/:interaction_id/decision`（`interaction_id` 是回應的那一筆、`item_index` 是草稿的 `index`）：

| 教師 | 送出 |
|---|---|
| 採用（或沒選、按「全部採用並產生」） | `{ decision: "adopt" }` |
| 修改（改草稿的句子） | `{ decision: "revise", revised_content: 改後的句子 }`（沒改字就是 adopt） |
| 改寫（不要這句，自己寫） | `{ decision: "reject", reason: "better_idea", revised_content: 自己的句子 }`；留空＝不放這一項：`{ decision: "reject" }` |
| 不用目標，直接產生 | 每一項 `{ decision: "skip" }` |

**每一項各自勾選**（前端）：每一項有「使用」勾選（預設勾；沒勾的變淡、還是可以改）。按鈕「用勾選的 N 個目標(產生)」只用勾了的（沒勾任何一項時按鈕關閉，說明「不用目標，直接產生」才是出口）；沒勾的目標不放進欄位。決定照每一項的狀態送：沒勾＝`skip`；勾了沒改字＝`adopt`；勾了改了字＝`revise`；勾了但清空＝`reject`（和以前一樣）。只勾了一種目標時（只有內容目標或只有語言目標）在按鈕旁提醒 R1（兩種各寫一個以上，語言目標用來支持內容目標），不擋——是否採用由教師決定（G2）。

**換掉沒勾的**：有勾也有沒勾的時候，「換一組」變成「換掉沒勾的」，只重擬沒勾的。請求帶 `avoid`（沒勾的句子）與 `keep`（勾了的，句子是她現在的版本）；伺服器照常整組草擬並經過 R1、R3 檢查，`{{avoid_note}}` 另外說明留下來的目標（照教師的句子、不重複、不衝突、語言目標仍要說明支持哪個內容目標），不需要新的 prompt 版本。前端把新的草稿放進沒勾的位置（同一種、先取代號相同的），勾了的原地不動（改過的字也留著）、全部重新勾選。紀錄：沒勾而被換掉的在換的當下記 `skip`（記在原本那一輪）；留下的在最後用的時候記 `adopt`／`revise`（也記在原本那一輪，`item_index` 是原本的）；新的記在新的那一輪。`objectives_drafted` 事件多 `kept`（留下的代號），`again` 也是 true。全勾或全沒勾時還是「換一組」（整組重擬，沒有 `keep`）；換不成（失敗、沒有草稿）就維持原樣並說明，不記任何決定。

決定送出後才建立備課對話，目標放在 `options.content_objective`／`language_objective`；記錄失敗不擋產生。

**前端**：`/create` 的六種工具與首頁的快速輸入（選了工具、不是直接問 AI 時）在兩個目標都空著時，按「產生」／送出先草擬：出現「Manna 先幫你草擬目標」，每一項顯示學生版句子、中文、（語言目標）類別與「學生要用…才能…」、怎麼檢核，可以採用、修改、改寫或重選；「全部採用並產生」一鍵完成；另有「不用目標，直接產生」「換一組」（有勾有沒勾時是「換掉沒勾的」）「收起」。教師自己寫了任何一個目標就不草擬（在草擬時開始寫，草擬就收起）。`usage_logs` 新事件 `objectives_drafted`（`kind`、`status`、`shown`、`hidden`、`again` 等，沒有文字）。

## 完整學習單的三條規則

### E1：Exit ticket 檢核所有目標

- `worksheet_exit_ticket` 第 2 版：「教師確認的目標」的每個代號（內容與語言目標都算）至少出現在一題的 `objective_refs`，一題可以檢核兩個目標；檢核語言目標的題目要學生真的用到那個語言。
- 檢查新增 `covers_every_objective`：有目標沒被任何一題檢核 → 修復一次（附上沒檢核到的代號）；還是沒有 → 照樣使用，並在 `content.notices` 加一行「Exit ticket 沒有檢核到語言目標「I can …」。可以在 Exit ticket 加一題，或按它的「重新產生」。」（重新產生 Exit ticket 也一樣）。

### 學習目標不是題目

- **提示詞**（`0060_objectives_not_items.sql`，各加一版：`worksheet_template_section`、`worksheet_tasks`、`worksheet_warmup`、`worksheet_exit_ticket`、`worksheet_bloom_level`、`worksheet_tiered_level`、`worksheet_block_revise`、`sop_paragraph_tasks`、`sop_warmup`、`sop_exit_ticket`）：學習目標只說明這一課要學生學會什麼，不可以寫成題目、空格、選項或答案（例如把「I can explain how …」挖空，或在前面加「Complete the self-assessment statement:」）；自我評量是學生自己檢查、沒有標準答案（勾 can-do 方框、1–4 分自評、寫出自己現在會做什麼），可以引用目標；照版型時 section 標「自我評量」但作答方式要標準答案（填空、選擇、是非、配對）→ 出新教材內容的題目。Exit ticket 的「檢核目標」是出能看出有沒有達成的題目，不是把目標句挖空。
- **檢查** `not_a_copy_of_objective`（`checks::copied_objective`；照版型、完整學習單的任務與 Exit ticket 的形成性評量、閱讀理解題、差異化學習單、逐區修改、備課對話的修改、逐步設計第 5、7 步）：題目與任一個目標（教師的原文與 `student_facing_en`）有**連續 6 個字**相同（不分大小寫與標點；空格可以對應任一個字，也會用答案填回去再比；中文每 2 個字算 1 個字；整段也逐字在教材裡的不算，那是教材的克漏字），而且這個目標洩漏了答案：相同的那一段包含空格（空格挖掉的是目標裡的字，前面加了「Complete the … statement:」也一樣）、答案只是那個目標裡的幾個字（最多 4 個），或是非題的敘述大部分（三分之二）就是目標 → 修正呼叫一次，說明「第 N 題 照抄了學習目標（…）：學習目標只供理解教學重點，學生在學習單上方已看得到，請換成一題針對課文內容的題目。」；修正後仍是 → 拿掉這一題。沒有答案的題目（自評、反思，答案是空的或「Answers will vary.」）可以引用目標；和目標有共同字詞、但答案不在目標裡的課文題目（例如目標「I can explain why Mrs. Lin kept the umbrella stand.」底下的「Mrs. Lin kept the umbrella stand because ______.」）照常通過。
- 已經讀好的版型不會自己改（「重試」只用在讀取失敗的版型；版型編輯頁的學生任務只能看、不能改）：要讓版型不再把學習目標讀成「自我評量」，請用同一份範例學習單再建立一個版型（`POST /api/worksheet-templates`，備課對話會用同一份範例最新的版型），或用 `PUT /api/worksheet-templates/:id` 改掉那一區的 `student_tasks`。在那之前，產生時的提示詞與檢查一樣會擋下照抄目標的題目。

### Q4：逐段任務的順序

- `worksheet_tasks` 第 3 版（第 1、2 版保留）：每個區塊多一個 `practice`（schema 是四個固定標籤的 enum，寫在 `info_function` 之後）：示範 → 共同練習 → 同儕練習 → 獨立應用，依區塊順序不可倒退；第一個區塊示範（老師放聲思考先做第一題）、最後一個獨立應用；兩個區塊時是示範、獨立應用；四個以上區塊時四個都要有。同一版也要求每個語言目標由一個示範或共同練習的區塊教到（R4）。
- 檢查新增 `practice_in_order`（只在整份產生時；在依段落重排區塊之後判斷，階段跟著區塊走）：不合 → 修復一次，並先由程式依位置重新標好（`Practice::for_position`：1 個區塊＝獨立應用；2 個＝示範、獨立應用；3 個＝示範、同儕練習、獨立應用；4 個以上依比例分成四段）；修復後仍不合就用程式標的。對其他檢查沒有影響：題數、資訊處理功能、段落涵蓋與順序都照舊（示範區塊的示範寫在作答指示，不寫在題目裡，所以「題幹不可含答案」不受影響）。
- `WsBlock.practice?: "model" | "guided" | "peer" | "independent"`（只有完整學習單的活動區塊有；其他沒有這一欄）；區塊的 `teacher_notes` 第一行是這個階段的教學說明（例如「教學順序：示範——老師先放聲思考，做第一題給學生看，再讓學生接著做。」）。單一區塊重新產生保留原本的階段（prompt 也會說明）。

### V2：作答指示的功能詞

- 程式（`worksheet::task_words`，不呼叫模型）在完整學習單產生後（四個步驟；照版型與閱讀理解題／分層練習不做）找出學生要照著做的文字（區塊的作答指示、題目、分步驟指示）裡的學術功能詞，例如 compare、summarize、explain、infer、support your answer、in your own words、according to、main idea、give reasons、evidence（固定的 30 個詞與它們的詞形），依出現順序最多 8 個，列在暖身的字彙表（關鍵字後面；沒有暖身時放在第一個活動區塊）。已經是關鍵字的不重複列。每個詞在 `TASK_WORDS` 裡有固定的詞性、固定的英文字義（不超過 15 個字、比該詞簡單、不用該詞本身）與固定的中文提示（例如 compare「比較（找出相同與不同）」）。
- `WsVocab.task_word: true`（一般關鍵字沒有這一欄；Key Vocabulary 的 Academic 欄），`definition` 是英文字義、`meaning_zh` 是中文提示、`pos` 是詞性，`level` 照詞彙表；學習單投影的 `SheetWord` 也有 `task_word`。重新產生區塊後依當時的指示重列。編輯器的「級別」欄顯示「指示用語」。
- **舊內容**：以前指示用語的 `definition` 是中文提示、沒有 `pos`／`meaning_zh`。讀進來時（`Vocab` 的反序列化）`task_word` 為真、`meaning_zh` 空、`definition` 是中文的列，中文移到 `meaning_zh`，`definition` 換成固定的英文字義、`pos` 補固定詞性，所以每一處讀到的都是新的樣子。
- 學生版預設是英文；老師把字詞表切到中文時才有中文（見「Key Vocabulary」）。

### Key Vocabulary（字詞表）

- **版面**：標題「Key Vocabulary」；分成兩欄：Content（課文的關鍵字）與 Academic（作答指示的功能詞，`task_word`）；每一欄是一張 `Word | POS | Meaning` 的小表。螢幕上（編輯器與預覽）左右並排、窄螢幕上下疊；PDF 兩欄並排（超過一頁時下一頁重印欄標題）；DOCX 用一張無框線的兩格版面表，每格放一張 `Word | POS | Meaning` 的表（所以 Word 裡也是左右並排）。其中一欄沒有字時只印另一欄，滿版寬度。教師版在 Content 的字後面加「(Level n)」。
- **資料**（學習單內容）：`Vocab.pos`（`n.`、`v.`、`adj.`、`adv.`、`prep.`、`conj.`、`pron.`、`det.`、`aux.`、`interj.`、`phr.`；空＝未知，不印）、`Vocab.meaning_zh`（簡短繁體中文字義；空＝還沒有）；`definition` 仍是英文字義。都是選填，舊內容照常讀。`Content.vocabulary_language`（`"zh"` 時才有這個鍵；沒有＝英文）：整份學習單印哪一種字義，和 `vocabulary_at_end` 一樣是內容的一個欄位，老師勾選後由 `PUT /api/worksheets/:id` 存成新版本；重新產生時沿用。兩種字義都留在每一列，所以來回切換不會遺失任何一種；投影（`GET …/sheet`、DOCX、PDF、教學套件）把選定語言的字義放在 `SheetWord.definition`（選中文而這個字沒有中文字義時，印英文字義），並帶 `pos`。
- **關鍵字的詞性與中文字義**：暖身的提示詞（`worksheet_warmup`、`sop_warmup`）與 JSON schema 每個關鍵字多回 `pos`（這個字在 `context_sentence` 裡的詞性）與 `meaning_zh`。伺服器檢查詞性（`key_vocab::resolve_pos`）：先正規化成固定集合；詞彙表（`vocabulary_items.pos`，如 `n./v.`）有這個字時，模型的詞性必須是表裡給的其中一個，否則表裡只給一個就用那一個，給多個則保留模型正規化後的值。候選字彙清單每一行附「詞彙表詞性」。`meaning_zh` 沒有中文就丟掉（留空）。「改這一區」新增的字：詞性只在詞彙表只給一個時填，中文字義留空；改了英文字義的字，中文字義清空，切到中文時再補。老師存檔時（`relookup_levels`）沒有詞性的字、字詞表鷹架的字也用同樣的規則從詞彙表補詞性。
- **切到中文補字義**（`POST /api/worksheets/:id/vocabulary-meanings`，`tables: true`）：沒有中文字義的字（舊學習單、老師新增的字）用**一次**模型呼叫補上，沿用 `worksheet_vocab_gloss`（字義、詞性、英文解釋；logged 成一筆 `ai_interactions`）；指示用語的中文提示是固定的，不用模型。沒有缺的就不呼叫。AI 關閉或失敗時不擋住切換：那些字印英文字義，回應的 `notice` 說明。
- **字詞表鷹架（Word bank）**：學習單上畫在表下面的「Word bank」是暖身區塊的 verbal 鷹架（`kind = "字詞表"`）。`Scaffold.bank`（`{ lang?, words: [{ word, pos?, definition?, meaning_zh?, show_meaning? }] }`）把它存成一個個字：每個字**一定印詞性**（`plain (adj.)`；還不知道詞性的字只印字）；老師勾選的字（`show_meaning`）才在旁邊印字義，語言是這個字詞表鷹架自己的 `bank.lang`（`"zh"`／預設英文）。沒有勾選時是一行、逗號隔開；有勾選時每個字一行，勾選的字寫成 `plain (adj.): easy to see`。`content` 仍是同樣的字用逗號隔開（與 `bank` 同步，所以讀 `content` 的地方照舊）。舊的純文字字詞表讀進來就是它的字（`parse_word_list`；「Linking words for …: …」這類不是一串單字的沒有 `bank`，照原文印）。詞性與字義：產生（與重新產生區塊）後伺服器先用詞彙表的詞性（只給一個時；-ed／-ing 結尾、只能靠原形查到的字不用原形的詞性，因為它常是形容詞：annoyed 以前被標成 v.，issue #289），其餘整份學習單**一次**模型呼叫補上（同一個 `worksheet_vocab_gloss`）；舊學習單在編輯器第一次打開、或勾選一個沒有字義的字時補（`banks: true`）。失敗或 AI 關閉時照樣印（沒有詞性的字只印字），`notice` 說明；產生時的 `notice` 放進 `content.notices`。這是產生步驟之後的一次伺服器端補齊，字詞表的提示詞（`worksheet_scaffolds`、`sop_scaffolds`）仍照舊只列字，不改它們的 schema。
- **不重複 Key Vocabulary**：字詞表鷹架的字都已經在 Key Vocabulary 表裡時（不分大小寫、去頭尾空白，不論表放在各區或最後），投影不印它（預覽、教師版與學生版、複製、DOCX、PDF 一致）；儲存的內容不動，所以以前產生的學習單也不再印。多了表裡沒有的字就整個照印。提示詞（`worksheet_scaffolds`、`sop_scaffolds`）也告訴模型不要重複。
- **「改這一區」**：模型看到字詞表鷹架每個字的詞性、英文與中文字義和有沒有勾選（`extras_detail`）。要增減字就改鷹架的 `content`（逗號隔開的字）；留下的字保留原有詞性、字義與勾選（`Scaffold::set_text`），新加的字之後補。勾選哪些字與字義語言是老師在編輯器上自己選的，模型不能改。
- **提示詞版本**（`0054_key_vocabulary.sql`）：`worksheet_warmup`、`sop_warmup`（pos、meaning_zh 的規則）、`worksheet_scaffolds`、`sop_scaffolds`（不要重複 Key Vocabulary 的字）與 `worksheet_block_revise`（字詞表鷹架與 Key Vocabulary 的說明）各加一版。

## 測試用假模型（`AI_PROVIDER=fake`）新增的標記（寫在教材文字裡）

| 標記 | 效果 |
|---|---|
| `FAKE_OBJ_TWO` | 草擬兩個內容目標與兩個語言目標，學習策略在第二個（伺服器排到第一個） |
| `FAKE_OBJ_VAGUE` | 第一次草擬的內容目標用 understand（規則拿掉，連同它的語言目標，同一次呼叫重試） |
| `FAKE_OBJ_R3` | 第一輪審查把語言目標判成 `not_needed`（伺服器草擬第二輪，通過） |
| `FAKE_OBJ_R3_ALWAYS` | 每一輪審查都把語言目標判成 `no_relation`（只顯示內容目標） |
| `FAKE_BLOCK` | 草擬的學生版句子都是中文（沒有可用的草稿） |
| `FAKE_WS_EXIT_PARTIAL` | Exit ticket 兩次都只檢核第一個目標（E1：加提醒） |
| `FAKE_WS_PRACTICE_OFF` | 逐段任務第一次全部標成獨立應用（Q4：修復後照順序） |
| `FAKE_WS_PRACTICE_ALWAYS` | 兩次都全部標成獨立應用（伺服器依位置重新標） |
| `FAKE_WS_NO_BLANK` | 逐段任務第一次的第一個填空題是完整的句子、沒有空格（修正呼叫後有空格） |
| `FAKE_WS_NO_BLANK_ALWAYS` | 兩次都這樣（伺服器把句子裡的參考答案換成 `______`） |
| `FAKE_WS_BLANK_LOST` | 兩次的第一個填空題都沒有空格，也沒有參考答案的字（伺服器改成簡答題） |
| `FAKE_WS_EXIT_FRAME` | Exit ticket 第一次的第一題只有句型框架（修正呼叫後是一般的題目） |
| `FAKE_WS_EXIT_FRAME_ALWAYS` | 兩次都這樣（框架印在 Exit ticket 的 Sentence frames 方框，這一題改成請學生用框架作答） |

## 程式進入點

`objectives`（欄位、變數、`content.objectives`、R1 規則、R3 審查的檢查）、`objectives::draft`（草擬流程）、`objectives::fake`、`routes::objectives`；`worksheet::checks`（`covers_every_objective`、`practice_in_order`）、`worksheet::task_words`、`worksheet::Practice`。測試 `api/tests/prep_sop/objectives.rs`、`web/src/__tests__/objectives.test.tsx`。

# 產生進度（進度表）

Migration `0027_generation_progress.sql`。產生東西時（學習單、閱讀理解題、差異化學習單、課堂活動、教學套件、評量、修改學習單、草擬學習目標），頁面顯示一個「進度」表：依序列出這次真正會做的步驟，做完的變灰、正在做的有橘點、還沒做的照常顯示；失敗的那一步附上原本就會顯示的錯誤文字。步驟由伺服器在工作進行時寫入（每換一步寫一次），不是前端的計時器。

## 型別

```ts
interface ProgressStep {
  key: string;      // 同一次產生裡不變：read、tasks、warmup、scaffolds、exit_ticket、template、bloom:<level>、bloom_check、pictures、curriculum、plan、siop、sample、revise、save、draft、check…
  label: string;    // 給老師看的繁體中文（見下表）
  status: "pending" | "running" | "done" | "failed";
  note?: string;    // 進行中的補充：「重試中」（同一步的第二次呼叫）、「重出層次不符的題目」、「再判斷一次」、「辨識掃描檔」
  count?: { done: number; total: number };  // 由好幾件組成的一步：配圖中（3／6）、照版型寫各區塊（2／8）、讀範本時的 OCR 頁數
  message?: string; // failed 的一步：原本的錯誤文字（例如工作的 message、這一輪的 error）
}
interface RunProgress {
  steps: ProgressStep[];       // 依執行順序；略過的步驟（沒勾暖身、圖片關閉…）不列出
  current: number | null;      // 正在做的那一步（教學套件兩部分同時進行時是第一個）；結束後是 null
  status: "running" | "done" | "failed";  // 還有步驟在做或還沒做 → running；之後有一步失敗 → failed，否則 done
  queue?: { job_id: number; ahead: number; eta_secs: number | null };  // 只在排隊中才有（見「AI 工作佇列」）
}
```

回傳的地方（都是頁面原本就在輪詢的回應）：

- `WorksheetState.progress`（`GET /api/worksheets/:id`、產生與重新產生的 202）與 `GET /api/worksheets/:id/jobs` 的 `progress`：這份學習單**最近一次**產生或單區重新產生的步驟。
- `PrepTurn.progress`（`GET /api/prep-sessions/:id` 等回傳整個對話的端點）：這一輪自己的步驟、它的學習單第一次產生的步驟、照版型的輪次在等的範本，以及 SIOP 自我檢核。**只有頁面還用得到的輪次才有**：還在進行的輪次、SIOP 自我檢核還在跑的輪次、結束不到 60 秒的輪次（頁面看得到結果：全部完成或失敗的那一步），以及做了學習單、結束時間還在圖片工作的逾時上限內（圖片開啟時約 8 分鐘：兩倍 `IMAGE_TIMEOUT_SECS` 加 120 秒）的輪次（配圖可能還在畫）。其他輪次一律 `null`，不為它們查資料庫；需要的那幾輪的學習單步驟與圖片張數各用一個查詢一起讀（`WHERE id = ANY(…)`），所以對話再長，每次輪詢多出的查詢最多兩個。頁面載入時已經結束的產生本來就不顯示進度表。
- `POST /api/objective-drafts` 多一個選填的 `progress_id`（頁面自己取，8–64 個英數、`-` 或 `_`；格式不對 400）；等待時 `GET /api/objective-drafts/progress/:progress_id` → `{ progress: RunProgress | null }`（只看得到自己的；還沒開始、別人的鍵或結束 15 分鐘後是 `null`）。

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
| 完整學習單 | 讀教材 → 寫逐段任務 → 寫暖身（有勾或沒有設定時）→ 寫鷹架 → 寫 Exit ticket → 配圖（圖片開啟時；沒有排到圖就拿掉） |
| 照版型／照我的學習單做 | （備課對話：讀你的學習單範本，OCR 時附頁數）→ 讀教材 → 照版型寫各區塊（n／m，三個同時寫）→ 配圖 |
| 閱讀理解題 | 讀教材 → 每個層次一步「出『記憶』題」…（依 Bloom 順序，一層一次呼叫）→ 判斷 Bloom 層次（重出層次不符的題目、再判斷一次寫在 note） |
| 差異化學習單 | 讀教材 → 每個層次「出『X』題與三版支持」（三個版本的支持在同一次呼叫裡寫，沒有另外一步）→ 判斷 Bloom 層次 |
| 單區重新產生 | 讀教材 → 重寫這一區的任務 → 寫鷹架 → 配圖；暖身：重寫暖身 → 寫鷹架；Exit ticket：重寫 Exit ticket；照版型：照版型重寫這一區 → 配圖；Bloom：重出『X』題 → 判斷 Bloom 層次 |
| 課堂活動 | 讀教材 → 找課綱條目 → 規劃教學活動（重試寫在 note）→ SIOP 自我檢核 |
| 教學套件 | 讀教材（兩部分共用一步）→ 找課綱條目 → 規劃教學活動 → 差異化學習單的各層次 → 判斷 Bloom 層次 → SIOP 自我檢核（活動規劃與學習單同時進行） |
| 評量、做學習單（備課對話） | 同完整學習單，最後加 SIOP 自我檢核（評量沒有） |
| 修改學習單 | 讀學習單 → 照你的指示修改 → 存成新版本 |
| 草擬學習目標（/create、首頁） | 讀教材 → 找課綱條目 → 草擬學習目標 → 檢查目標（第二輪時加「重新草擬沒通過的目標」「再檢查一次」） |

失敗的輪次：失敗的那一步之後還沒做的步驟不列出；沒有任何一步失敗時（例如教學套件的學習單沒有題目）把原因放在最後一步或「做差異化學習單」。

## 前端

`RunProgressPanel`（`web/src/components/RunProgress.tsx`）：標題「進度」、× 關閉（只關這一次產生）、`<ol>` 每步一行、正在做的那一步 `aria-current="step"`、`role="status"` 的 polite live region 說「進行中：寫暖身（第 3 步，共 5 步）」「全部完成」「沒有成功：寫暖身」。全部完成後面板自己消失，不用老師關（live region 留在面板外面，仍會說「全部完成」；頁面還在等這次產生的學習單載入時傳 `hideDone={false}` 先留著步驟）；失敗會一直留著直到老師關掉。頁面載入時已經結束的產生不顯示（頁面本來就會說結果）。顯示在備課對話底部輸入列、學習單頁的產生進度處，以及 /create 與首頁的草擬目標面板。

## 測試用假模型

教材文字裡放 `FAKE_PACED`：每一次呼叫先等 400 ms（在 `ai::execution::call_recorded`），測試可以一步一步看到進度（`api/tests/prep_sop/progress.rs`）。

# AI 工作佇列

設計與取捨見 [AI_REQUEST_CONTROL.md](AI_REQUEST_CONTROL.md)。Migration `0057_ai_jobs.sql`。環境變數 `AI_QUEUE_ENABLED`（**預設 `false`**）打開後，備課對話的輪次、整份學習單的產生、單區重新產生、逐區修改（提案）、課例 SOP 的各步驟、版型讀取與 SIOP 自我檢核不再當場開始，而是進資料庫的工作佇列（`ai_jobs`），由伺服器的分派器照規則分配；送出的端點照舊回 202（或 201），畫面照舊輪詢。關閉時一切照舊，下面的欄位與端點都不會出現。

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

# 我的作品：卡片預覽

`/prep`（我的作品）預設是卡片格狀：每張卡片上方是一張 A4 直式的預覽框。沒有資料表變動。

## 對話列表多兩個欄位

`GET /api/prep-sessions`（和 `GET /api/prep-sessions/:id` 的 `PrepSessionSummary` 部分）每個對話多：

- `preview_worksheet: { id, version_no } | null`：這個對話最近一個做出學習單的輪次的學習單（沒有被刪除的），與它最新的版本；沒有學習單（課堂活動、問 Manna、找教學資源）→ `null`。卡片用它的 `id` 去要預覽圖；`version_no` 讓前端在版本變了時換掉網址參數。
- `preview_text: string | null`：最後一輪的幾行字，卡片沒有學習單圖片、或圖片載入失敗時用（≤200 字，行與行之間 `\n`）：課堂活動與教學套件是計畫的標題與前 3 個步驟（`1. …`）；問 Manna 是老師的問題，接著回答的開頭；其他是老師的要求（沒有要求時是按鈕名稱）。輪次還在跑或失敗時沒有計畫／回答，就只有要求。

只有一個查詢：`prep_sessions` 左接兩個 `LATERAL` 子查詢（各自 `LIMIT 1`，走 `prep_turns (session_id, seq)` 的唯一索引），沒有 N+1。舊的客戶端會忽略這兩個欄位。單獨存在的學習單（沒有對話）用 `GET /api/worksheets` 既有的資料，卡片直接要 `/api/worksheets/:id/thumbnail`；它沒有文字預覽，失敗時卡片顯示標題。

## `GET /api/worksheets/:id/thumbnail`

學生版第 1 頁的預覽圖：最新版本、預設程度（這份學習單的第一個程度）、學生版，**含圖片**；走和 PDF 匯出同一條路（`export::pdf_with_images`，配上圖庫），再用 `pdftoppm` 取第 1 頁、縮到寬 480 px 的 JPEG（和教材預覽圖同一組函式，`state.thumb_slots` 限制同時進行的份數）。

- 只有學習單的主人看得到（別人的或不存在 → 404，同其他學習單端點）。
- **這不是匯出**：不寫 `worksheet_exported`，也不寫任何其他使用記錄。
- 學習單還沒產生，或這一刻還有產生工作在跑 → **409**（「這份學習單還沒產生…」「這份學習單還在產生中…」）。卡片這時顯示文字預覽（或標題），**不會重試**。伺服器沒有中文字型而學習單有中文 → 409。
- 沒有 `pdftoppm`、沒有檔案儲存空間 → 503，訊息同教材預覽圖；轉不出圖 → 404（「這份檔案轉不成預覽圖…」）。
- **快取鍵**（檔案儲存空間）：`thumbs/worksheets/<id>/v<version_no>-p<完成的圖片數>-<最新一張圖的 id>-<標題與教材文字的雜湊前 8 碼>-w480.jpg`。圖片是產生之後才陸續完成的（不會產生新版本），換圖、拿掉圖、改標題或教材文字也不產生新版本，所以鍵除了版本，還帶這個「印出來的頁面可能變了」的指紋；任何一項變了就是新的鍵、重新轉一次。
- **驗證**：`ETag: "w<id>-v<version_no>-<指紋>-w480"`，`Cache-Control: private, max-age=0, must-revalidate`，`Vary: Authorization`；`If-None-Match` 相符 → 304（不轉圖、不讀儲存空間）。每次都問一次，沒變就 304。
- **刪除**：刪除學習單（`DELETE /api/worksheets/:id`）時，盡力刪掉「目前狀態」的那一張預覽圖；失敗只記警告（`removing a worksheet preview failed`），不擋刪除。**舊版本、舊指紋的預覽圖不會清掉**（儲存空間沒有列出前綴的功能，它們也只是幾十 KB）。

測試：`api/tests/worksheet/mywork_previews.rs`（沒有 poppler 的機器上，需要圖片的部分改查 503；CI 會裝 poppler 並檢查圖片）。

## 復原與修改歷程（`0034_append_only_history.sql`）

**每一步都保留，復原不刪任何東西。**

- `worksheet_versions` 本來就只新增。新欄位：`source JSONB`（這個版本是什麼做的）與 `pictures JSONB`（那一步每個 slot 目前用的圖，`{ slot_id: worksheet_images.id }`，那一步的圖片都處理完才寫一次）。舊的版本兩欄都是 `null`。`cause` 多一個 `restore`（保留給「回到這一步」）。`GET /api/worksheets/:id/versions` 的每一項多 `source`。
- `source` 一定有 `cause`，再加上相關的編號：

  | `source.cause` | 其他欄位 |
  |---|---|
  | `block_proposal` | `proposal_id`、`interaction_id`、`round`、`block_ids`（`worksheet_versions.cause = "revise"`） |
  | `block_proposal_pictures` | 同上；只改了圖片的建議，內容與前一版相同（`cause = "revise"`） |
  | `prep_turn` | `turn_id`、`interaction_id`、`block_ids`（備課對話整份修改，`cause = "revise"`） |
  | `regenerate` | `interaction_id`、`block_ids` |
  | `vocabulary` | `block_ids` |
  | `undo` | `history_id`、`proposal_id`、`interaction_id`、`undone_version_no`（被復原的那一步寫成的版本）、`from_version_no`（復原前的最新版本）、`block_ids` |
  | `generate`、`edit`、`created` | 只有 `cause` |

- `worksheet_block_history`（復原用的堆疊）新欄位：`proposal_id`、`version_no`（那一步寫的版本）、`after_block`（那一步寫入的區塊，採用才有）、`picture_undo`（`{ slots: [{ slot_id, added, before, after }] }`：那一步動到的圖片位置，前後各用哪一列 `worksheet_images`）、`undone_at`、`undone_in_version_no`。只有 `undone_at` 為 `null` 的列才是堆疊（`WorksheetState.undoable`）。`worksheet_block_proposals.undone_at`：採用後被復原的時間（`status` 維持 `accepted`），`WsProposal.undone_at`。
- **採用現在一定是一步**：只改圖片的建議（以前不寫版本、不進歷史）也寫一個內容與前一版相同的版本（`source.cause = "block_proposal_pictures"`）和一列歷史，前提是圖片真的有變；圖片動作全部被略過就什麼都不寫。`accepted_version_no` 是那個版本。
- **復原（`POST …/blocks/:block_id/undo`）**，一個交易：取這一區最新一列沒復原的歷史 → 若那一列有 `after_block` 而這一區現在和它不同 → **409「這一區在採用之後又改過了，沒辦法直接復原到採用前；先把這一區改回採用後的樣子，再按復原。」**；若那一步動過的圖片現在已不是它留下的那一張（又重畫、上傳或移除過）→ **409「這一區的圖片在採用之後又動過了，沒辦法直接復原到採用前。」**；學習單正在產生 → 409。通過後：區塊（文字與圖片位置）換回採用前的樣子；圖片：那一步新增的 slot 隨區塊拿掉，重畫或移除的 slot 把**前一列** `worksheet_images` 設回 `current = TRUE`（現在那一列設為不是目前的；仍在畫的那一張結束）——**不呼叫圖片模型，也不刪任何一列**；寫新版本（`cause = "undo"`，內容沒變也寫）、`pictures` 快照、歷史那一列記 `undone_at`／`undone_in_version_no`、提案記 `undone_at`；有 `interaction_id` 時記一筆 `teacher_decisions` reject（「學習單：復原上一版」，和以前一樣）。重新產生、備課對話修改、字詞動作寫的歷史沒有 `after_block`，復原的行為和以前完全一樣。
- 研究紀錄：`usage_logs` `worksheet_block_undone` 的 payload：`{ worksheet_id, block_id, version_no, from_version_no, undone_version_no, proposal_id, interaction_id, pictures_reverted }`。
- 前端：採用之後，那一區下方出現「已採用 Manna 的修改。」與「復原」（`role=status`，焦點移到這則訊息），直到這一區又被任何動作改動（版本號變了）、再改、重新產生或復原；區塊工具裡的「復原上一版」照舊。

## 修改歷程與採用過往的版本（`0039_block_history_browse.sql`）

老師說「每一步修改的歷程都要保留」「可以採用過往拋棄的選項」。每一區的歷程是從**已經只新增的紀錄**推出來的，瀏覽不寫任何東西；只有「採用」會新增一個版本。

### 一步是什麼

| `kind` | `label` | 從哪裡推出來 |
|---|---|---|
| `original` | 原本 | 這一區第一次出現的版本（`created`／`generate`） |
| `proposal_adopted` | Manna 的提案（你採用） | `source.cause = block_proposal`／`block_proposal_pictures`（舊的 `revise` 版本若有提案的 `accepted_version_no` 指向它也算）；`proposal_id`、`undone`（採用後被復原） |
| `proposal_rejected` | Manna 的提案（沒採用） | `worksheet_block_proposals` 裡 `status` 為 `rejected`／`stale` 且有 `proposed` 的列（放棄、被「再改一次」放到一旁、過期）。**不是版本**：`version_no = null`、`proposal_id` 有值；`block` 是它會寫成的區塊，`picture_actions` 是還沒做過的圖片動作。還在等你決定的提案不列（在區塊下方處理） |
| `regenerate` | Manna 重新產生 | `regenerate`，或不是第一次的 `generate` |
| `prep_revise` | 備課對話修改 | `prep_turn` |
| `vocabulary` | 換字 | `vocabulary` |
| `manual` | 你手動修改 | `edit`。**間隔 5 分鐘以內的連續手動修改合成一步**（編輯器隨打隨存），顯示最後的樣子，較早的版本號在 `merged_version_nos`，仍可用 `version_no` 採用 |
| `pictures` | 改圖片 | 老師自己按的 重畫／拿掉／換成我的圖（見下） |
| `undo` | 復原 | `undo` |
| `restore` | 回到這一步 | `restore`（採用的結果） |

版本只在**這一區或這一區圖片位置的圖和前一版不同**時才算一步（別區的修改不會出現）。

### 老師自己按的圖片按鈕也是一步

`POST …/image-slots/:slot_id/regenerate`、`…/upload`、`DELETE …/image-slots/:slot_id` 成功之後，各寫一個內容與前一版相同的新版本：`cause = "pictures"`、`source = { cause: "pictures", action: "regenerate"|"upload"|"remove", block_id, block_ids, slot_id, image_id, hint }`。（採用提案或對話框 `revise` 做的圖片動作不另寫，屬於那一步。）為了不讓這些版本擋住編輯器，`PUT /api/worksheets/:id` 帶 `base_version_no` 時，只要「編輯器看到的那一版的內容」和最新版內容相同就不算 409。注意：詞彙檢查綁版本號，按過圖片按鈕後檢查會顯示過期，需重新檢查。

### 每一版都留圖片快照

`worksheet_versions.pictures`（`{ slot_id: worksheet_images.id }`）現在每個新版本寫入時就一併記下，產生／重新產生後才排進佇列的新圖會補進最新版（`enqueue`），備課對話修改的圖片動作做完後重寫。舊版本是 `null`：預覽的 `pictures = null`，採用時圖片維持現在的樣子（`adopt.pictures_unknown = true`）。

### API

| 方法 | 路徑 | 說明 |
|---|---|---|
| GET | `/api/worksheets/:id/blocks/:block_id/history` | `{ block_id, version_no, busy, steps: Step[] }`，新的在前。`busy`：Manna 正在產生學習單或在改這一區（暫時不能採用）。區塊不在最新版 → 404。記 `worksheet_block_history_viewed` |
| POST | `/api/worksheets/:id/blocks/:block_id/adopt` | `{ version_no }` **或** `{ proposal_id }`（兩個都給或都沒給 → 400）→ `{ version_no, kind: "version"\|"proposal", pictures: PictureOutcome[], worksheet: WorksheetState }` |

`Step`：`kind`、`label`、`at`、`version_no`、`proposal_id`、`current`（這一區現在就是這樣）、`detail`（一行說明）、`merged_version_nos`、`undone`、`adopted_later_version_no`、`block`（預覽用的區塊；提案是它會寫成的區塊）、`pictures`（`[{ slot_id, image_id, status, source, purpose_zh }]`，`image_id` 只有 `done` 才有，圖用 `GET /api/worksheets/:id/images/:image_id`；沒有紀錄時 `null`）、`picture_actions`、`adopt`：`{ possible, clean, warn_older, draws_pictures, pictures_unknown, reason }`。`clean` = 不用警告也不用先畫圖。

### 採用

一個交易、鎖學習單：

- **過往的版本**：這一區換回那一版的樣子（整個區塊），圖片：該版快照裡每個圖片位置的那一列 `worksheet_images` 設回 `current`（現在的那一列保留、不再是目前的；那一版沒有這個位置的圖就不留圖）。**不呼叫圖片模型、不刪任何一列。** 就是現在的樣子 → 409。
- **沒採用的提案**（`proposal_id`；已採用的 → 409「請在歷程裡找它採用後的那一步」；還在等決定 → 409）：提案的區塊換進來，新的圖片位置（`<block>-xh<新版本號>n<k>`）成為版本的一部分，之後和「採用」一樣執行 `picture_actions`（畫新圖、重畫、移除；結果在 `pictures`）。介面會先說「會用到 AI 產圖」。提案的 `before` 與現在這一區不同時 `adopt.warn_older = true`，介面先警告：「這個版本是根據比較早的內容改的，採用後會取代這一區之後的修改（之後的修改仍保留在歷程裡，可以再換回來）。」伺服器本身不擋。
- 寫新版本 `cause = "restore"`，`source = { cause: "restore", adopted_kind: "version", adopted_version_no, from_version_no, block_ids }`（提案是 `adopted_kind: "proposal"`、`proposal_id`、`interaction_id`、`round`、`warned_older`）；`worksheet_block_history` 多一列（`version_no`、`after_block`、`picture_undo`，所以「復原上一版」可以把這次採用也復原）；`pictures` 快照寫最後的狀態。
- 提案：`worksheet_block_proposals.adopted_later_at`／`adopted_later_version_no`（`status`、`decided_at` 維持當時的樣子）；`teacher_decisions` **新增**一列 `adopt`（原本的 `reject` 保留）。
- 學習單正在產生 → 409「Manna 正在產生這份學習單，好了之後再採用。」；這一區有提案在跑 → 409。別的老師的學習單 → 404。
- 研究紀錄：`worksheet_block_version_adopted`：`{ worksheet_id, block_id, from_version_no, version_no, kind, adopted_version_no, proposal_id, warned_older, pictures_restored }`；`worksheet_block_history_viewed`：`{ worksheet_id, block_id, steps }`。

### 前端

編輯器每區工具列與備課對話卡片的「修改歷程」按鈕開啟共用 `Dialog`（`BlockHistory.tsx`）：左邊步驟清單，右邊預覽（文字、圖片縮圖）、「‹ ›」逐步看、「採用這個版本」；需要警告或會畫圖時先在對話框內確認「仍要採用／先不要」。「已採用 Manna 的修改。〔復原〕」與「復原上一版」照舊。

## 改圖片與附上圖片（`0032_revise_pictures_and_uploads.sql`）

老師在備課對話說「B 區加一張蜜蜂在花上的圖」「這張圖重畫，不要有文字」，或附上截圖說明要改哪裡。兩條修改路徑（對話框的 `revise` 輪次、逐區的 `worksheet_block_revise`）的輸出多了 `picture_actions`，prompt 各多一版（`COALESCE(MAX(version_no),0)+1`：在當下最新的文字後面接上圖片規則與 `{{picture_rules}}`、`{{pictures_note}}`、`{{attachments_note}}`）。模型只提出動作，伺服器檢查，**採用／同意之前什麼都不畫、不移除**。

### `picture_actions` schema

`array, maxItems = 3`（沒開啟 AI 產圖時 `0`，prompt 也告知），每項（依寫出順序，全部必填）：

| 欄位 | 說明 |
|---|---|
| `action` | enum `add`／`redraw`／`remove` |
| `block_id` | `add` 用：要加圖的區塊（enum：這份學習單的 block_id 加 `""`；逐區修改只有這一區）；其他給 `""` |
| `slot_id` | `redraw`／`remove` 用：enum 為「目前的圖片」列出的 slot_id 加 `""` |
| `kind` | enum `scene`／`object`／`icon` |
| `purpose_zh` | `add`：這張圖做什麼（教師的語言）；`redraw`：這次要改什麼（教師的語言） |
| `prompt_en` | `add`：給產圖模型的英文畫面描述（≤300）；`redraw`：英文簡短說明要怎麼改（≤200，當作「Teacher's note」） |
| `caption` | `add`：圖說（≤80） |

模型讀到的「目前的圖片」：turn 層級是 `blocks_json` 每個區塊的 `pictures: [{slot_id, number, purpose, caption, prompt, state}]`；逐區修改是訊息裡這一區的圖片清單。規則文字用 `worksheet_image_slots` 最新版（圖裡不要字、不要真實人物與品牌、不要網址）；沒開啟產圖時改告知「picture_actions 一律給空陣列」。

### 伺服器檢查（`worksheet::images::actions::check`）

- 沒開啟 AI 產圖 → 全部丟掉，`reply` 後面加「（這個環境沒有開啟 AI 產圖，圖片的部分沒有處理。）」。
- 動作最多 3 個（多的丟掉）；每張圖最多一個動作；逐區修改只能動這一區。
- `add`：區塊要存在且啟用；內容走 `clean_slots`（字數上限、不可有網址、要有畫面描述、與已有的重複就丟掉）；一個區塊最多 2 個圖片位置（`MAX_SLOTS_PER_BLOCK`；「拿掉」的位置仍佔位）。`redraw`／`remove`：slot 要在這份學習單。`redraw` 的說明不可有網址、≤200 字。
- 丟掉的動作不會觸發重試；數量寫進 `reply`（「有 N 個圖片動作沒有通過檢查」）。通過的動作帶一行給老師看的 `text`：「加一張圖：…（B 區）」「重畫第 2 張圖：…（B 區）」「移除圖：第 1 張圖「…」（B 區）」。

### 確認流程

- **逐區修改**：`WsProposal.picture_actions`（`PictureAction[]`，含 `text`）隨建議一起顯示；只有圖片動作的建議也能採用（`block` 與原區塊相同、`changes` 全為 `kept`）。**採用**時，同一個交易把 `add` 的新 slot 加進區塊（和文字修改同一個新版本；沒有文字也沒有新 slot 時，圖片處理完才寫一個內容相同的版本，圖片真的有變才寫），交易後依序：`add` 的圖排進產圖佇列（`enqueue`，受每份學習單的自動產圖上限與 `IMAGE_CONCURRENCY` 限制）、`redraw` 走 `regenerate`（受 `max_regenerations` 限制）、`remove` 走 `remove`。回應 `{ proposal, pictures: PictureOutcome[], worksheet }`。放棄 → 什麼都不做。
- **對話框 `revise` 輪次**維持原本的做法：修改直接套用（寫成一個新版本，編輯器可以復原），所以圖片動作也**直接**執行（新 slot 與文字改動同一個版本，之後排進佇列；redraw、remove 緊接著做），結果寫在 `result.pictures` 與 `reply`（「圖片：加了 1 張圖、重畫了 1 張圖（畫好會自動出現）」）。`remove` 與 `重畫` 不會進版本歷史（和老師自己按按鈕一樣），要找回圖片按「重畫」。（逐區修改採用的圖片動作則會記錄，採用後可以復原，見「復原與修改歷程」。）
- `PictureOutcome = { action, text, status: "queued" | "removed" | "skipped", message }`。`skipped` 的原因（重畫已到上限、這張圖正在畫、沒有儲存空間、這一區已滿…）寫在 `message`；絕不讓整個修改失敗。畫好的圖照原本的方式出現（`GET /api/worksheets/:id/images` 輪詢）。
- 研究紀錄：`ai_interactions.output` 照舊存模型的原始輸出（含 `picture_actions`）；套用時寫一筆 `usage_logs` `worksheet_picture_actions_applied`：`{ worksheet_id, source: "prep_turn" | "block_revise", ref, add, redraw, remove, queued, removed, skipped }`。

### 附上圖片

先上傳、再送出（和教材、圖片的上傳一樣用 multipart 與 `state.storage`）：

| 方法 | 路徑 | 說明 |
|---|---|---|
| POST | `/api/prep-sessions/:id/images` | multipart 欄位 `file`：PNG／JPEG／WebP（副檔名與檔頭都要對，GIF 不收），≤ 5 MB（讀到超過就停）。轉正、長邊縮到 ≤ 1568 px、重新編成 JPEG（去掉 EXIF）後存在 `prep-images/s<session>/<隨機>.jpg`。201 `PrepImage { id, session_id, width, height, bytes }`。錯誤：副檔名不對／內容對不上／讀不出來／太大 → 400；還沒送出的圖已有 4 張 → 409；沒有儲存空間 → 503；別人的對話 → 404 |
| GET | `/api/prep-sessions/:id/images/:image_id` | 圖（JPEG，`private`、`nosniff`），只有該老師 |
| DELETE | `/api/prep-sessions/:id/images/:image_id` | 移除還沒送出的圖；已附在訊息上 → 409 |

送出：`POST /api/prep-sessions/:id/turns` 與 `POST /api/worksheets/:id/blocks/:block_id/revise` 多一個 `image_ids`（≤ 2；必須是這位老師、這個對話、還沒附到訊息上的；逐區修改用學習單所屬備課對話裡的圖，學習單不是在備課對話做的 → 400；超過 → 400「一則訊息最多附 2 張圖片」；`kind` 不是 `revise` 卻帶 `image_ids` → 400）。圖片附到該輪次（`prep_images.turn_id`）或該建議（`proposal_id`）；`PrepTurn.images` 與 `WsProposal.images` 回傳 `PrepImage[]`。24 小時沒人送出的圖由下一次上傳順手刪掉。刪除備課對話時先刪儲存空間裡的圖（失敗就不刪對話），資料列隨對話一起刪（`ON DELETE CASCADE`）。

**給模型**：圖是 user 訊息的圖片內容：OpenAI 相容 API 送 `[{type: "text"}, {type: "image_url", image_url: {url: "data:image/jpeg;base64,…"}}]`（沒有圖時仍是純字串，其他呼叫不受影響）；Anthropic 送 `image` 區塊（base64）接著文字。訊息文字多一句「教師附上了 N 張圖片」，prompt 說明圖片是用來指出要改哪裡、不要把學生的臉孔或姓名寫進學習單。輸出照舊用 strict JSON schema（沒有用 tool call）。

**研究紀錄**：`ai_interactions.input_snapshot.prep.attached_images = [{ id, bytes, original_bytes, width, height, sha256 }]`，沒有圖片內容；使用事件 `prep_image_uploaded`（大小與尺寸）、`prep_turn_created.images`、`worksheet_block_revise_started.images`。

### 測試用假模型新增的標記

| 標記 | 效果 |
|---|---|
| `FAKE_REVISE_NO_WORDS`／`NO_SCAFFOLDS`／`NO_GLOSS` | 逐區修改：題目全部 keep，刪掉每一列字詞表／每一個鷹架／每一筆 Glossary |
| `FAKE_REVISE_FRAME`／`ADD_FRAME` | 逐區修改：第一個句型框架與第一個程序鷹架的第一步加「 (reworded)」／新增一個句型框架 |
| `FAKE_REVISE_ADD_WORD`（加 `_BAD`） | 逐區修改：字詞表新增 umbrella（加 `_BAD` 時另有教材裡沒有的 zebra） |
| `FAKE_REVISE_CLAIM_NONE`（`_ALWAYS`） | 逐區修改：回覆說「這一區沒有單字表格」（只有第一次呼叫；重試時刪掉字詞表／兩次都說） |
| `FAKE_PREP_PIC_ADD`／`REDRAW`／`REMOVE` | revise：另外提出加圖（第一個有題目的區塊）／重畫第一張圖（「no text in the picture」）／移除最後一張圖 |
| `FAKE_PREP_PIC_BAD` | revise：四個不合格的動作（不存在的區塊、不存在的 slot ×2、含網址） |
| `FAKE_PREP_PIC_MANY` | revise：每個有題目的區塊兩個 `add`（超過 3 個，伺服器只留前 3 個） |
| `FAKE_PREP_PIC_ONLY` | revise：沒有文字修改，只有圖片動作 |
| `FAKE_REVISE_PIC_ADD`／`REDRAW`／`REMOVE`／`BAD`／`ONLY` | 逐區修改的同類標記 |
| （自動）請求帶圖片 | 假模型在 `reply` 後面加「（收到 N 張圖片）」 |

測試：`api/tests/revise_pictures.rs`；網頁：`web/src/__tests__/prepImages.test.tsx`。

### 沒做的

- 附圖只用在 `revise` 與逐區修改，「問 Manna」不收圖。逐區修改的建議卡只顯示附上的小縮圖（網頁）。
- 模型不能新增超過一區 2 個位置，也不能真正刪除位置（「移除」是不印）。
- 沒有用 tool call（gemma 支援，但其他呼叫都是 strict JSON schema，維持一致）。

## 教師長期記憶（Issue #82）

Phase 1 的確認／修改／停止使用與不可覆寫歷程，以及 Phase 2 的可重建 Graphiti 索引、
研究開關、模型轉發及完整端點契約，見 [TEACHER_MEMORY.md](TEACHER_MEMORY.md)。摘要：

| 方法／路徑 | 說明 |
|---|---|
| `GET /api/me/memories` | 本人全歷程（每項有 `kind`、`scope`；`kind=custom` 為自由習慣）、`enabled`（研究開關）、`max_active`（100）、`scopes`（適用範圍代碼與名稱）、`pending`（對話中偵測、還沒回答的建議）、`graph_enabled`、`index`（未設定索引時 `null`） |
| `POST /api/me/memories/preview` | `{text}`（1–1000 字）→ `{id, statement, kind, scope, replaces_id, replaces_statement}`；單次要求、含個人資訊、不支援 400 |
| `POST /api/me/memories` | `{candidate_id, confirmed: true}` → `{id}`，與有效習慣相同時 `{id, unchanged: true}`（不新增版本）；`{candidate_id, confirmed: false}` 取消預覽或「不用」→ `{ok, cancelled: true}`（記 `teacher_decisions` reject）；加 `edit: true`（「修改後記住」）記為 revise；過期／已確認／已取消／過時 409；已有 100 項有效習慣且不是取代時 409 |
| `GET /api/me/memories/candidates` | 對話中偵測到、等老師回答的建議（15 分鐘內）：`{candidates: [{id, kind, scope, statement, replaces_id, replaces_statement, source, prep_session_id, prep_turn_id, worksheet_id, proposal_id, created_at, expires_at, intro}]}`；可加 `prep_session_id` 或 `worksheet_id` 篩選。`source` 為 `prep_turn`、`block_revise` 或 `worksheet_request` |
| `POST /api/me/memories/candidates/{id}/shown` | 頁面已顯示這則建議（研究紀錄 `memory_candidate_shown`，只記一次） |
| `DELETE /api/me/memories/{id}` | 停止使用（只標失效） |
| `GET`／`PUT /api/admin/memory-settings` | PI；`{enabled}`，預設 false，切換寫 `usage_logs` |
| `GET /api/admin/memory-index` | PI；`{pending, failed, graph_enabled, providers_ready, compatible, sidecar}`，未設定索引時計數為 0 |
| `POST /api/admin/memory-index/rebuild` | PI；從正本完整重建（一般變更只索引被改的習慣） |

- `graph_enabled` 代表部署接線完整；`providers_ready` 依目前生效（含管理員覆蓋）的文字模型與 embedding 設定計算；`compatible` 獨立表示 sidecar 健康與介面相容。provider 不可用時仍保留 outbox 與待同步數，恢復可用後自動接續。
- 研究開關關閉時，任何產生步驟的提示詞與學習單檢查都不變。開啟時只有出題／內容產生步驟
  （`memory::HABIT_STEPS`）附加版本化提示詞 `teacher_memory_context`，`ai_interactions.input_snapshot.teacher_memory`
  記錄習慣、附加的原文（`system_appended`／`user_appended`）、提示詞版本與 Graphiti 排序 metadata。
- 選擇題／配對題的選項數檢查：預設不變；開關開啟且有確認的選項數習慣時，另外接受該數目。
- 對話中偵測（研究開關開啟時）：老師在備課對話打的訊息（含首頁快速輸入）、逐區修改的修改指示、建立學習單時的
  「教師的要求」，先經確定性的前置篩選（之後／以後／每次／一律／from now on…），命中才在背景呼叫
  `teacher_memory_extract`（使用該工作固定的模型，獨立一筆 `ai_interactions`，`input_snapshot.source` 記出處）。
  只有判斷為長期、支援、不含個人資訊的習慣才產生候選；候選一律要老師按「記住」才進入記憶。
  不處理教材、附件與註記。
- 自由習慣（`kind=custom`）：一句繁體中文（≤120 字）加 `scope`（`content`／`format`／`layout`／`language`／`scaffold`／`workflow`／`all`）。
  每位老師最多 100 項有效習慣；封閉類型各自仍只有一項有效值。
- 研究紀錄：`memory_detection_run`、`memory_candidate_detected`、`memory_candidate_shown`、`memory_confirmed`、
  `memory_candidate_dismissed`、`memory_candidate_edit_requested`、`memory_candidate_expired`（皆不含老師的文字）；
  `teacher_decisions` 記 adopt／reject／revise／no_response。
- `input_snapshot.teacher_memory.selection` 記錄這一步實際帶入與被排除的習慣、排序方式與分數。
- 模型轉發 `POST /api/internal/memory/v1/chat/completions`、`/embeddings` **不在公開連接埠**：
  只由 `INTERNAL_PORT`（預設 8081，設定索引時才開啟）提供，需 `X-Manna-Service-Token`（`GRAPHITI_TOKEN`）、
  job token、`X-Manna-Memory-Api-Version` 與領取時的 `X-Manna-Graphiti-Version`；欄位白名單、
  `n=1`、`max_tokens ≤ 8192`、embedding batch ≤ 64、每工作 300 次。

## 文字模型設定（後台管理 → 平台設定 → 文字模型）

`AI_PROVIDER`、`AI_MODEL`、`AI_EFFORT`、`AI_TIMEOUT_SECS` 現在是**預設值**：主持人可以在後台管理切換正式環境的文字模型，不必改 Coolify 環境變數、也不必重新部署。後台設定存在 `app_settings.ai_text_model`（`{provider, model, effort, timeout_secs}`），有就蓋過環境變數；刪除（「恢復環境變數預設」）就回到環境變數。金鑰與位址（`OPENAI_API_KEY`、`OPENAI_COMPAT_BASE_URL`、`OPENAI_COMPAT_API_KEY`）仍只能由環境變數設定。

可以切換：模型來源（`openai`＝OpenAI，需要 `OPENAI_API_KEY`；`openai_compatible`＝國網中心，需要 `OPENAI_COMPAT_BASE_URL`）、模型名稱、推理強度（只有 `openai` 用得到）、等待上限秒數。**不能**切換：embedding、OCR、圖片；也不能選 `anthropic`、`fake`、`none`（`anthropic` 受 `DEMO_MODE` 與境外資料規定限制，伺服器一律拒絕）。環境沒有設定金鑰或位址的來源不能選。

| 方法／路徑 | 說明 |
|---|---|
| `GET /api/admin/ai-model` | PI。`{active, source, changed_by, changed_at, env_default, providers, efforts, timeout_range}`。`active`／`env_default` 為 `{provider, model, effort, timeout_secs}`；`source` 是 `env`（環境變數預設）或 `admin`（後台設定，此時 `changed_by` 為設定者的研究編號、`changed_at` 為時間）；`providers` 是 `[{id, label, available, models, uses_effort}]`（`models` 是建議名稱：`openai` 為 `gpt-5.6-sol`、`gpt-5.6-terra`，`openai_compatible` 為 `gemma-4-31B-it`，再加上環境變數預設的模型；也可以自行輸入）；`timeout_range` 為 `{min: 30, max: 900}` |
| `PUT /api/admin/ai-model` | PI。`{provider, model, effort?, timeout_secs}`。先驗證（來源、模型名稱 1–100 字元且只含英數與 `. - _ : /`、`effort` 屬於 `low／medium／high／xhigh／max`、秒數 30–900；沒給 `effort` 沿用環境變數的值），再用**新設定**做一次很小的測試呼叫（最多等 120 秒）；選 `openai` 時再做第二次：備課對話的呼叫（Responses API、備課對話的工具與回答格式、選定的推理強度，最多等 120 秒），因為模型可能接受一般呼叫卻不接受「工具＋推理強度」。測試都成功才儲存並立刻生效，回傳與 GET 相同的內容加上 `test_latency_ms`；測試失敗或驗證不過回 400（中文原因，例如模型名稱可能打錯），**什麼都不儲存**，目前的模型不變 |
| `DELETE /api/admin/ai-model` | PI。刪除後台設定，回到環境變數預設，回傳與 GET 相同的內容；沒有後台設定時什麼也不做 |
| `GET /api/admin/ai-traffic` | PI。AI 請求流量，只有彙總（沒有老師內容、沒有每位老師的數字）。`{now, last_hour, last_7_days}`：`now` 為 `{max_running, running, queued, oldest_wait_secs, queue_enabled, quota_blocked_secs}`（來自 `ai_jobs` 與設定；佇列沒在用時為 0；`quota_blocked_secs` 是額度冷卻剩餘秒數，沒有冷卻為 `null`）。`last_hour` 為 `{jobs: {done, failed, cancelled}（一小時內結束的工作）, wait_secs: {p50, p95}（started_at − queued_at）, run_secs: {<kind>: {p50, p95}}（finished_at − started_at，只列有工作的 kind）, calls（ai_interactions 筆數）, errors（status 為 error／timeout）, rate_limited, quota, overloaded（依 error_detail 前綴 `rate_limited:`／`quota:`／`overloaded:`，可能與 errors 重疊）, tokens: {prompt, cached, completion, reasoning}, latency_ms: {p50, p95}}`。`last_7_days` 固定 7 筆（今天在最後，沒有資料的日子補 0），日期為 Asia/Taipei：`{date, calls, jobs（當天排入的工作）, prompt_tokens, cached_tokens, completion_tokens}`。百分位數為 `percentile_cont`，四捨五入到小數一位；沒有資料時為 0 |

- **生效時機**：新開始的 AI 工作立刻使用新設定；已經在跑的工作（例如正在產生的學習單）會用開始時的模型跑完，不會半途混用。每次呼叫與每個背景工作（學習單產生、備課對話的一輪及其 SIOP 自我檢核、版型讀取、區塊修改、課程 SOP 分析與目標、記憶索引同步）在開始時取一份設定快照，請求、逾時與 `ai_interactions` 的記錄都用這一份；一個備課對話的輪次（含事後由頁面輪詢觸發的自我檢核）沿用輪次開始時的設定。使用者在頁面按「再試一次」是新的工作，用當時的設定。伺服器重新啟動時會讀回後台設定（沒有就用環境變數），並在啟動記錄寫明使用哪一種來源；若後台設定的來源已不在環境中（例如金鑰被移除）會被忽略並改用環境變數。目前只有一個 API 實例，切換與這些快照都存在該實例的記憶體；若日後有多個實例，需要各自重新讀取 `app_settings`。
- **研究記錄**：每筆 `ai_interactions` 的 `provider`／`model` 是該次呼叫快照裡實際使用的值。測試呼叫也記成一筆，`module = admin_model_test`（`teacher_id` 是主持人、`input_snapshot` 是固定的測試題目與新設定、失敗時 `status = error／timeout` 並有 `error_detail`），不會混進教師的流程；OpenAI 的第二次測試是另一筆（`attempt = 2`，`input_snapshot` 另有 `tools` 與 `request.api = "responses"`）。`test_latency_ms` 只算第一次。
- **稽核**：每次儲存或恢復預設都寫 `usage_logs`（`event = setting_changed`、`payload = {key: "ai_text_model", from, to}`；儲存另有 `test_latency_ms`，恢復另有 `reset_to_env`）。
- `GET /api/config` 的 `ai_provider`、`ai_model`、`ai_enabled` 反映目前生效的設定。
- 逾時改成每次呼叫由快照決定，所以「執行中工作被視為中斷」的門檻（`n × AI_TIMEOUT_SECS + 60`）改用**自啟動以來用過的最長逾時**計算，避免主持人縮短逾時後把還在跑的工作誤判為中斷。
- 記憶索引（Graphiti）：每個索引工作在被領取時固定設定，模型轉發（sidecar 另開的 HTTP 請求）依工作的權杖查出該工作固定的來源、模型、推理強度與逾時，工作進行中切換不影響它。

## 每日 AI 用量上限（後台管理 → 模型與研究設定）

開放註冊（見「Google 登入」）之後任何人都能使用 AI 功能，原本只有「每人同時 2 個工作」的限制，所以加上每個帳號每天的上限。程式在 `api/src/ai/daily_limit.rs`；沒有新的資料表或 migration（設定存在 `app_settings.ai_daily_limit`，計數讀 `ai_interactions`）。

- **算什麼**：這個帳號今天（台灣時間 00:00 起）的 `ai_interactions` 筆數，也就是文字模型的呼叫次數（一份學習單大約 4–8 次，備課對話一輪 1–3 次；輸出沒通過檢查而重新產生的第二次也算）。配圖（`worksheet_image`）、文字辨識（`material_ocr`）、記憶索引（`teacher_memory_extract`、`memory_graph_extract`、`memory_graph_embedding`）有自己的限制，不算在內。
- **限制誰**：只有角色是 `teacher` 的帳號（用 Google 註冊的新帳號一律是 `teacher`）。主持人與其他工作人員角色（`kb_manager`、`ra`、`rater`、`engineer`）是主持人給的，不受限制。
- **在哪裡擋**：每一次呼叫送出前（`ai::execution::call_recorded`，以及備課對話的每一次呼叫），所以不論有沒有開工作佇列，所有 AI 功能都一樣。已達上限時**不送出**：這一筆 `ai_interactions` 照樣記下（研究上看得到「被擋下」），`status = error`、`error_detail` 以 `daily_limit:` 開頭，而且**不算進次數**。
- **老師看到的**：`你今天的 AI 使用次數已達上限，明天就會恢復。需要更多次數，請聯絡計畫團隊。`（`pipeline::MSG_DAILY_LIMIT`；`ErrorKind::DailyLimit`，狀態字串 `daily_limit`）。同步的協助（例如 `/api/core/assist`）回 `AiResult` 的 `status: "error"` 與這段 `message`；備課對話的輪次 `failed`、`error` 是這段文字；學習單的各步驟照原本「步驟失敗」的方式顯示這段訊息。正在跑的工作若在中途達到上限，之後的呼叫一樣被擋下。
- **隔天自動恢復**，不需要任何操作。

| 方法／路徑 | 說明 |
|---|---|
| `GET /api/admin/ai-daily-limit` | PI。`{ limit, default, reached_today }`：`limit` 是每個教師帳號每天最多幾次（0 = 不限制），`default` 是主持人沒設定時的值（200），`reached_today` 是今天被擋下過的老師人數 |
| `PUT /api/admin/ai-daily-limit` | PI。`{ limit }`，0 到 100000 的整數（0 = 不限制），其他 → 400。下一次呼叫就生效。寫 `usage_logs`（`setting_changed`，`{key: "ai_daily_limit", from, to}`）：這會改變研究中的老師能做的事。回傳與 GET 相同 |

前端：後台「模型與研究設定」的「每日 AI 用量上限」卡（`web/src/components/admin/AiDailyLimit.tsx`）：目前的上限、今天有幾位老師達到上限、改上限（0 = 不限制）。伺服器沒有這個端點時不顯示。測試：`api/tests/admin_ai/ai_daily_limit.rs`、`web/src/__tests__/admin.test.tsx`。

# 首頁

首頁（`/`）的資料與右上角的稱呼。介面規則在 [`DESIGN.md`](DESIGN.md)「Home」。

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

- `nav`：`prep_count` 是「備課」頁列出的東西數（備課對話、不屬於任何對話的有內容學習單、逐步設計或有七步內容的課例），`run_count` 是已結束的上課紀錄數，`reflections_pending` 是其中還沒補寫（`review_completed_at` 為 null）的數目。
- `recent_unit`：最近動過的單元。「動過」取單元的 `last_activity_at`、與單元相連的備課對話（`prep_sessions.updated_at`）和初稿檢核（`draft_reviews.created_at`）中最新的一個；`other_units_in_progress` 用同一個時間判斷。五個步驟依資料判斷：`core`（單元想法的「前」版本**按下完成**〔`completed_at`〕，只存草稿不算）、`plan`（有課例、學習單、備課對話或初稿檢核）、`record`（有上課紀錄，`note` 是「N 個標記」）、`reflect`（補寫完成）、`revise`（單元後修訂：單元有完成的修訂就算做完，`at` 是最近一次完成的時間；`hint` 是「教完後 3–7 天」）。`next` 是第一個沒做的步驟。沒有單元時是 `null`。
- `growth`：老師未刪除的單元中最近完成、而且至少改了一格的修訂（什麼都沒改的修訂跳過，退回更早一次），取其中改動最多的一題（`unit_core::revision::growth_for_teacher`）。前端放在「你多想到了這些」卡片；null 時卡片顯示「等待中」。「看其他改動 →」連到 `/units/:id/core?changes=1&from=home`，該頁讀 `GET /api/units/:id/core/changes?from=home` 時伺服器記 `usage_logs` 的 `home_growth_opened { unit_id, version_id }`（只有從首頁進來才記）。
- `other_units_in_progress`：其他「建立後又動過」且修訂尚未完成的單元數（有完成修訂的單元不算）；0 時前端不顯示「查看更多」。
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
- `teachers.display_name`（`TEXT`，可空，`CHECK` 去空白後 1–20 字）與視圖 `research.teacher_usage`（`teacher_id`、`research_id`、`prompt_tokens`、`completion_tokens`、`model_calls`、`active_seconds`）由 migration `0080` 建立；視圖取代舊首頁統計的查詢條件（排除 `pending` 與 `admin_model_test`），不含稱呼。
- 「本週熱門」的一週是依**分享時間**（`shared_at`）算的，卡片上的被借用次數則是累計的全部次數，不只這一週。
- 舊的 `GET /api/home-stats` 仍在，但網頁不再呼叫；`POST /api/home-stats/worksheet-activity`（接受 UTC 時戳 `{ started_at, ended_at }`，每次最多 30 秒，成功回 `204`，只記有互動的前景學習單工作頁，伺服器按教師與台灣日期合併重疊區間）仍由學習單工作頁使用。

首頁右欄（只在研究開關「社群」開啟時）用社群的三個讀取：`GET /api/community/worksheets?sort=remixed&since_days=7&limit=3`（本週熱門；「最新」是 `sort=newest`）、`GET /api/community/mine?shared_only=true&sort=remixed&limit=5` 與 `GET /api/community/mine/summary`（我的分享）。社群關閉時前端完全不呼叫。

# 產生學習單時讀單元想法

產生學習單和單區「重新產生」時，Manna 會讀這份學習單所屬單元的單元想法（CoRe）。

**哪個單元**（依序，取第一個有的）：

1. 學習單連結課例（`lesson_id`）：課例的單元。
2. 從初稿檢核轉成的學習單：那份初稿的「對照單元」。
3. 備課對話做的學習單：建立對話時選的單元（`unit_id`）。從學習單開啟時建立的對話沿用那份學習單的單元。

單元不是這位老師的、已刪除，或都沒有，就不帶任何東西。

**帶什麼**：最新的課前版本裡、有寫內容的回答（「不知道」與空白不算；只有學習重點、沒有任何回答也不帶），每個學習重點一組，各題附題目。每則回答最多 240 字，合計最多 3600 字。前面附一句說明：這是老師的備課筆記，供設計時參考，不要抄進學生看到的內容。每次產生都讀當下的回答。

**帶到哪些步驟**：一般學習單四步（`worksheet_tasks`、`worksheet_warmup`、`worksheet_scaffolds`、`worksheet_exit_ticket`）、Bloom／差異化各層次（`worksheet_bloom_level`、`worksheet_tiered_level`）、照我的學習單做各區（`worksheet_template_section`）。Bloom 層次檢查（評審）、讀範本、逐區修改與對話修改（`worksheet_block_revise`，含社群的改寫）**不**帶。逐步設計第 2–7 步的 AI（`sop_passage_analysis`、`sop_objectives`、`sop_objective_english`、`sop_paragraph_goals`、`sop_paragraph_tasks`、`sop_scaffolds`、`sop_warmup`、`sop_exit_ticket`、`sop_text_english`）目前也**不帶 CoRe**。

**提示詞**：變數 `{{unit_core}}`（`auto`）：版本裡沒有這個佔位時，附在訊息最後「單元想法（CoRe）：…」，主持人改過的提示詞照樣收得到。

**紀錄**：`ai_interactions.input_snapshot` 裡這一段只留字數與雜湊，`worksheet.core_used` 記有沒有帶入；`worksheet_generated`、`worksheet_block_regenerated` 有 `core_used`。研究資料的模型原文（`research_model_payloads`）照既有做法保存實際送出的完整提示詞，**包含這段單元想法的文字**（見「學習單製作歷程（研究儀表板）」）。產生步驟的「Manna 已帶入的資訊」多一項「單元想法：單元名稱（n 則回答）」。

**資料表**：`prep_sessions.unit_id`（migration 0079，可為空）。

# 學習單製作歷程（研究儀表板）

研究前端由原站 `/dashboard` 提供獨立打包入口。下列 API 一律要求主持人角色、12 小時內建立的原站 bearer session，以及獨立的研究唯讀資料庫登入。回應使用 `Cache-Control: no-store`。部署設定見 README 的「研究儀表板」。

| API | 內容 |
|---|---|
| `GET /api/research/session` | 檢查登入與研究資料連線，回傳主持人代號及研究存取到期時間 |
| `GET /api/research/overview` | 教師、學習單、AI 呼叫、採用與入口統計 |
| `GET /api/research/teachers` | 教師研究代號、類別、學習單數量與教學年資（見下） |
| `GET /api/research/teachers/{id}` | 一位老師，欄位同上；不存在 → 404。稽核 `action = 'teacher'`、`scope = {"teacher_id":7}` |
| `GET /api/research/teachers/{id}/worksheets` | 入口、範本、建立日期、版本和模型呼叫等學習單摘要，含已隱藏的學習單 |
| `GET /api/research/teachers/{id}/core-assists` | 按單元列出 CoRe 協助層級和是否繼續 |
| `GET /api/research/teachers/{id}/core-assists/{event_id}` | 一筆 CoRe 協助的留存內容 |
| `GET /api/research/worksheets/{id}` | 一份學習單，欄位同老師的學習單列表，另有 `teacher_id`、`teacher_research_id`；不存在 → 404。稽核 `action = 'worksheet'`、`scope = {"worksheet_id":12}` |
| `GET /api/research/worksheets/{id}/timeline` | 老師操作、要求、AI 呼叫、版本、採用和檢核的時間軸摘要 |
| `GET /api/research/worksheets/{id}/events/{kind}/{event_id}` | 該學習單一筆歷程的完整留存內容 |
| `GET /api/research/worksheets/{id}/export?format=csv\|xlsx\|jsonl` | 匯出一批時間軸摘要（CSV／XLSX）或完整留存內容（JSONL） |
| `GET /api/research/teachers/{id}/core-export?format=csv\|jsonl` | 匯出一位老師單元想法每一格的紀錄（見「Manna 有個問題想問你」與 CoRe 研究紀錄） |
| `GET /api/research/graph?scope=all\|teacher\|worksheet&id=` | 圖譜：全覽、一位老師或一份學習單的脈絡（見下「研究圖譜」） |
| `POST /api/research/graph/exports` | 下載圖譜的 SVG／PNG 前先記一筆 `research_export_logs`（見下「研究圖譜」） |

列表接受 `offset` 及 `limit`，回傳 `{ items, next_offset }`，每頁最多 100 筆。匯出每批最多 500 筆，JSONL 另受 8 MiB 限制，檔案中包含匯出者及時間。回應的 `X-Content-SHA256` 是檔案檢查碼，`X-Next-Offset` 表示下一批。研究查閱和匯出分別寫入稽核表。

**儀表板的操作**：所在位置記在網址（`/dashboard?teacher=7&worksheet=12&view=graph&section=core`，只放編號，不放標題），所以瀏覽器的上一頁回到上一層、重新整理留在原處、網址可以存起來或傳給其他主持人；重新登入後也回到同一個網址。進到一位老師或一份學習單會多一筆瀏覽紀錄，切換清單／圖譜或「學習單／單元 CoRe 協助」只改網址。直接打開網址時，頁首的研究代號和學習單標題由上面兩個單筆 API 讀取；網址看不懂的部分當作總覽。老師清單、老師的學習單和製作歷程一次讀完全部頁面（各最多 3000 筆，超過時說明只列出多少），以便搜尋、排序和分組：老師清單可以用研究代號搜尋，每張卡只寫學習單數和年資，完整的教學經歷（起始學年度、TALIS、VITAE、十年分組）放在老師頁頂端；學習單是可排序的表格（標題、建立時間、版本數、AI 呼叫數；AI 呼叫數連推估一起排），可以搜尋標題，時間只到分；製作歷程頂端是學習單摘要（入口、建立時間、版本、AI 呼叫、歷程筆數與歷時），依台灣時間分日，每一步只寫時間和距上一步多久（一小時以上標成停頓），可以只看某一種紀錄（間隔照篩選後的步驟算）。提示詞、對話訊息、模型回應和完整留存紀錄都有「複製」鈕；瀏覽器不讓網頁寫剪貼簿時改用選取文字複製，都不行才說無法複製。看圖譜時老師清單收起，讓圖譜用滿寬度，可以用「老師清單」再打開。

**研究圖譜（#366，migration `0105`）**：研究儀表板的「圖譜」把老師的作品怎麼連起來畫成點和線。只畫資料庫已經記錄的關係，不做相似度推算。資料來自兩個 view：

- `research.graph_nodes`（`id`、`kind`、`label`、`teacher_id`、`created_at`、`deleted`）：`id` 是「種類:編號」（`teacher:3`、`worksheet:12`、`material:7`、`curriculum:<item_code>`），`teacher_id` 是擁有者（社群資源是分享者），平台教材和課綱條目是 null。`kind`：`teacher`（`label` 是研究代號，只含 `research.teachers` 列出的老師，其他點也只畫這些老師的作品）、`unit`、`lesson`、`own_material`、`platform_material`（有課或學習單用到才畫）、`worksheet`、`activity`（做完的「課堂活動」，`label` 是活動標題）、`curriculum`（有課堂活動的目標引用才畫，一個條目代碼一個點）、`resource`（社群資源）。`deleted`：學習單、單元、課（或它的單元）已刪除，課堂活動所在的對話已刪除，社群資源已收回或被隱藏；教材、課綱條目一律是 false。
- `research.graph_edges`（`source`、`target`、`kind`、`created_at`）：從「引用的一方」指向「被引用的一方」。`own`（老師 → 她的單元、教材、學習單、課堂活動、社群資源；課透過單元算她的，沒有這條線）、`belong`（課 → 單元、學習單 → 課）、`use`（課或學習單 → 教材，來自 `material_links`，直接貼上課文的學習單沒有；學習單 → 搭配的社群資源）、`plan`（課堂活動 → 依據的學習單，#351 之後才有）、`aligns`（課堂活動 → 目標引用的課綱條目）、`remix`（改編的學習單 → 原本的）、`compose`（合成的學習單 → 每一份來源）、`save`、`sticker`（老師 → 收藏或貼了貼紙的學習單或社群資源）。view 裡的線可能指到 `graph_nodes` 沒有的點（例如非老師帳號的學習單），API 只回兩端都有畫的線。

`GET /api/research/graph?scope=all` → `{ nodes, edges }`（欄位同上兩個 view），點依 `id`、線依 `source`、`target`、`kind` 排序。權限、唯讀連線和 `no-store` 跟其他研究 API 相同；每次呼叫寫一筆 `research_access_logs`（`action = 'graph'`、`scope = {"scope":"all"}`，或 `{"scope":"teacher","id":7}`、`{"scope":"worksheet","id":12}`）。範圍（`api/src/research/graph.rs`）：
- `scope=all`：所有點，和兩端都有畫的線。
- `scope=teacher&id=`：這位老師的點（`teacher_id` 是她），一步之內的外部點（別的老師的作品、平台教材、課綱條目），碰到她的點的所有線。
- `scope=worksheet&id=`：這份學習單沿「改編自／合成自」往上、往下各三步的學習單，這些學習單用的教材和社群資源，依它們規劃的課堂活動，誰收藏、誰給這份學習單貼紙。
- 後兩種也畫出每個點的擁有者（老師的點和 `own` 線），看得出借了誰的。

走「逐步設計」的學習單（`worksheets.source_sop_version_id` 有值，migration `0106`）也有 `aligns` 線，連到它那一版課例 SOP 目標（`objectives[].links[].item_code`）引用的課綱條目；這些條目和課堂活動引用的一樣會畫成點，知識庫裡沒有的代碼不畫。

老師或學習單不在圖上（不存在，或不是研究對象）→ 404，不寫存取紀錄。`scope` 是別的值、老師和學習單沒帶 `id`、全覽帶了 `id` → 400。點超過 2,000 個 → 400「圖上的點超過 2,000 個，請先選一位老師或一份學習單再看圖譜。」，不寫存取紀錄。

前端（`web/src/research/GraphView.tsx`、`graphModel.ts`）：全覽、老師、學習單三層的標題旁都有「清單／圖譜」切換（三層共用一個選擇，從圖譜往下一層還是圖譜），圖譜用 SVG 畫、`d3-force` 排版（只在研究儀表板的打包檔裡）。點用顏色和形狀區分種類，跨老師的線（兩端屬於不同老師，`own` 以外）用橘紅色。可以勾選顯示哪幾種點和線、顯示已刪除的、搜尋標題或研究代號、「只看跨老師的關係」（跨老師的線、至少兩位老師用到的平台教材和課綱條目、每位老師和她被畫到的學習單）；滑到或用 Tab 移到一個點，它和相連的點亮起來；點一下（或按 Enter）右邊列出種類、老師、建立日期、數量和關聯，關聯可以點過去；老師的點可以「看這位老師」，學習單的點可以「看脈絡圖」或「看製作歷程」（切回清單）。老師圖譜把她放在中間、借用往來的老師圍成一圈；學習單脈絡由左到右是教材 → 學習單 → 課堂活動，來源在上、被改編的在下，老師排在最下面；這兩層的主角一開始就被選起來，已刪除也畫。「顯示到」時間軸以台灣日期為刻度，只畫到那一天（含）為止建立的點和線。 拖曳、滾輪縮放、「重設視角」；`prefers-reduced-motion` 時拖動點不跑排版動畫。

圖譜有自己的研究圖表外觀，不沿用備課網站的樣式（`dashboard.css` 的 `.graph-view` 定義自己的 `--g-*` 變數）：紙面加細格線的圖版、左上角圖名、右上角「重設視角」、右下角縮放比例、像論文的圖說（點線數、資料截至哪一天、下載）和圖例；標題用襯線字，研究代號、編號、日期和數字用等寬字；點的顏色取色盲友善的 Okabe–Ito 色票，每種點也有自己的形狀。

立體圖：工具列「視圖」可以切換「平面／立體」，選擇記在這個瀏覽器（`localStorage` 的 `manna.research.graphDimension`）。立體圖用 three.js（`web/src/research/Graph3D.tsx`，第一次切到立體才載入，平面頁不多下載）和 d3-force-3d（`graphLayout3d.ts`）：全覽和老師圖把老師排在球面上（老師圖的那位老師在中心），各自的作品聚在老師周圍，課綱條目、平台教材、社群資源這些共用的點被拉向中間，所以跨老師的線會穿過球心；學習單脈絡和平面一樣由左到右、來源在上，同一步的學習單前後排開。每種點有對應的立體形狀，線依種類上色、跨老師為朱紅、有方向的線帶小錐形箭頭，遠處的點、線和標籤隨霧淡出。篩選、搜尋、時間軸、詳情和平面共用；拖曳旋轉、右鍵拖曳平移、滾輪縮放、點一下看詳情（點太小時取 10 px 內最近的點），選取的點會轉到畫面中央；可以「自動旋轉」，鍵盤方向鍵平移、Shift 加方向鍵旋轉、加減號縮放、Esc 取消選取。排版一邊算一邊畫（每格畫面約 14 ms，超過 800 個點改算 200 步），所以大圖也不會卡住頁面；`prefers-reduced-motion` 時只畫排好的結果、不跑鏡頭動畫。立體圖只能下載 PNG（畫面的兩倍大小，含老師標籤），下載紀錄的 `filters` 多一個 `view: "3d"`；瀏覽器不支援 WebGL 時改回平面圖並說明原因。用鍵盤逐一瀏覽各個點仍要用平面圖或清單。

下載圖（#366 第 3 階段）：「下載 SVG」「下載 PNG」把目前畫出的點和線存成圖檔（瀏覽器產生：所有畫出的點都在畫面內、樣式內嵌、白底，不含滑鼠所指或搜尋的標示；PNG 是兩倍大小，一邊最多 8,000 px）。存檔前先 `POST /api/research/graph/exports`，body `{ scope, id?, format: "svg"|"png", sha256, nodes, edges, filters }`（`sha256` 是圖檔的小寫十六進位 SHA-256；`filters` 是 `until`、`cross_only`、`show_deleted`、`hidden_nodes`、`hidden_edges`，最多 4 KB）→ 201 `{ id }`，寫一筆 `research_export_logs`：`subject = 'graph'`、`format`、`row_count` = 點數、`page_offset = 0`、`sha256`、`graph_view = { scope, id?, edges, filters }`（不記學習單或 CoRe 老師）。記不成功就不存檔。格式、雜湊、點數（0–2,000）、線數、範圍不對 → 400；老師或學習單不在圖上 → 404；權限同其他研究 API。

**教學年資（#287，migration `0089`）**：`research.teachers` 從每位老師最新一版偏好多給 `teaching_start_year`、`teaching_break_years`、`experience_years`（目前學年度 − 起始學年度 − 離開年數，第一年任教＝0；8/1 換學年度，查詢當下計算）與三個分組：`exp_talis`（`0-5`／`6+`，OECD TALIS 新手定義）、`exp_vitae`（`0-3`／`4-7`／`8-15`／`16-23`／`24-30`／`31+`，Day et al. VITAE 專業生涯階段）、`exp_10yr`（`0-10`／`11+`）；還沒填起始學年度時都是 null，另有 `experience_legacy` 給舊版 P1 的分級。學習單匯出的 CSV／XLSX 每列最後多這六欄（學習單擁有者的值，依匯出當下計算），JSONL 第一行的 `export.teacher` 是同樣的欄位。

歷程使用研究代號。舊紀錄只有在對應到同一位老師唯一涵蓋該次呼叫的學習單工作時間時才標為「推估」。新捕捉的提示詞留存實際傳送的文字，較舊的紀錄依當時的欄位顯示。備課對話留存文字和工具交換。伺服器刪除相關來源教材時，清除研究用的原始提示詞與對話回應副本。

提示詞裡帶的單元想法（CoRe）文字（產生學習單、初稿檢核、CoRe 協助）是研究資料：留在這份原始副本裡，研究儀表板的事件詳情與 JSONL 匯出看得到。**刪除單元不會清除它**（刪除單元是軟刪除，CoRe 本身也保留）；只有提示詞用到的教材庫教材被刪除時，那一次呼叫的原始提示詞與回應副本才整份清掉。

# 逐步設計（首頁第三張卡片）

首頁多一張卡片「我想逐步設計」：到 `/lessons/:id` 的七步課例工作區（`LessonPage`）一步步設計。它不是備課對話，也不是產生器的工具。選它再送出會開一個對話框：選現有單元（`GET /api/units`）或建立新單元（`POST /api/units`），再給課例名稱，然後 `POST /api/units/:id/lessons`；首頁附上的文章用 `PUT /api/lessons/:id/sop/material` 放進第 1 步（貼上的文字 `{ title, text }`，教材庫的 `{ material_id }`），最後前往 `/lessons/:id`。沒附文章就直接開在第 1 步。

- `POST /api/units/:id/lessons` 可帶 `entry?: "home"`：由首頁卡片開始。其他值一律忽略（記成 `null`），不是錯誤；舊的客戶端不帶也照常。`entry` 為 `"home"` 時課例標為逐步設計（資料表 `lessons.stepwise`，migration 0043）。
- 研究紀錄：每次建立課例都記 `lesson_created`（`lesson_id`、`unit_id`、`entry`、`ui_version`）；`entry` 是 `"home"` 時 `ui_version` 為 `5`（#288 之前是 `4`），否則兩者為 `null`。只記研究用 id，不記名稱。
- `GET /api/stepwise-lessons`：我的作品用。只回登入教師自己（單元屬於他、未刪除）的課例，且是「首頁卡片開始的課例」或「已有存過的 SOP 版本（教材或任一步）的課例」；只有舊教案、沒在工作區開過的課例不列。依 `updated_at`（最近一次 SOP 存檔，沒有則為建立時間）新到舊。每筆 `{ id, title, unit_id, unit_title, updated_at, steps_done, next_step }`：`steps_done` 是七步裡已有內容的步數（0 到 7），`next_step` 是第一個還空著的步驟（1 到 7，對應 `STAGES`），七步都有內容時為 `null`（顯示「已完成」）。「有內容」與工作區進度欄的 `stageSummary` 同一套規則。刪除用單元頁同一支 `DELETE /api/lessons/:id`（見「備課庫：單元與課例改名、刪除（#132）」）。
- 「我的作品」把這些課例和備課對話、獨立學習單混排（依更新時間），標籤「逐步設計」；多一個篩選晶片「逐步設計」。進度只講一次（#344）：卡片的預覽區寫「已填 N／7 步」和「下一步：步驟名稱」（七步都有內容時寫「已完成」「七步都填好了」），標題下面只寫單元名稱；清單檢視沒有預覽區，那一行是「單元名稱 · 第 N 步：步驟名稱」或「已完成」。
- 「草稿」（#344）：`next_step` 不是 `null` 的課例，以及還沒產生內容的獨立學習單（`generated` 為 false），在類型標籤旁多一個「草稿」（虛線外框和字本身，不靠顏色、不加底色），卡片和清單都有；已經產生的學習單（包括「來自初稿檢核」的）沒有。「草稿」是還沒做完的作品，和初稿檢核的「初稿」是兩件事。
- 課例的卡片和清單也有「刪除」（#344），按了打開單元頁的「刪除課例」確認視窗（先讀 `delete-preview`，列出會一起刪除的學習單和上課紀錄），不用其他作品那種原地確認。刪除後那一列和連到它的學習單從清單消失，篩選晶片的數量跟著變，焦點回到清單；取消時焦點回到「刪除」，刪除失敗時原因寫在視窗裡、課例留在清單。單元不會跟著刪除。

---

# 我的範本：刪除範本連同原檔

依據 `docs/BLUEPRINT.md` §13.3（教師的教材只屬於她；刪除就是真的刪除原檔與衍生資料）。以前刪除教師自己的範本（`DELETE /api/worksheet-templates/:id`）只刪範本，為它上傳的學習單（`purpose = worksheet_sample` 的教材，不在「我的教材」裡）留在原處，教師在任何地方都看不到、也刪不掉；只有平台範本會帶走它的平台範例。沒有資料表變動，也沒有刪除資料的 migration。

## 刪除範本時，原檔一起刪除

`DELETE /api/worksheet-templates/:id`（以及管理端的 `DELETE /api/admin/library/templates/:id`）回應照舊 `{ ok: true }`。範本的範例（`source_material`）**同時符合**以下條件時一起真的刪除（`worksheet::template::store::SAMPLE_GOES_SQL`，兩條路徑同一個規則）：

- 是範例（`purpose = worksheet_sample`），不是課文教材；
- 和範本同一區：教師自己的範本 → 她自己的個人範例；平台範本 → 平台範例。教師「另存成我的範本」的版本用的是平台的範例，**刪除她的版本不會動到平台的檔案**；
- 沒有其他範本在用（例如另存的版本、平台範本）。同一份範例有好幾個範本在用時，跟著**最後一個**範本一起刪除。

順序（`routes::templates::remove`，一個交易）：

1. 先鎖住範例與範本（範例先鎖，和刪除範例本身時 `ON DELETE SET NULL` 寫範本的順序相同），鎖住之後才判斷上面的條件；同一時間用這份範例新建的範本（外鍵會鎖範例那一列）要等這次刪除結束。
2. **先刪儲存空間裡的原檔與預覽圖**（`materials::store::remove_files`）。刪不掉（儲存空間沒有設定或暫時無法使用）→ 交易還原，**什麼都不刪**，回原本的 503「原檔沒有刪除成功（儲存空間暫時無法使用），所以這份教材還沒有刪除。請稍後再試一次。」（或「這個環境目前沒有連上檔案儲存空間…」）。
3. 同一個交易內：範例的真的刪除（`materials::store::delete_rows`：教材列與文字、段落、註記、連結；SOP 與 AI 紀錄裡的逐字引文移除；`material_deletions` 一筆；`usage_logs` `material_deleted`），再刪範本與所有版本，`usage_logs` `worksheet_template_deleted` 多一個 `deleted_sample_id`（一起刪除的範例 id，沒有時是 `null`），然後提交。所以範本不會指向一份刪到一半的範例。萬一提交失敗而原檔已經刪掉，資料列都還在，再送一次同樣的刪除就會完成（找不到的原檔不算錯）。

用這個範本做過的學習單照舊保留內容，只是 `template` 變成 null。

`WsTemplateDetail` 多一個欄位，讓確認畫面說得準確：

```ts
interface WsTemplateDetail { /* …既有欄位… */
  deletes_source_material: boolean;   // 刪除這個範本時 source_material 也會一起永久刪除（條件同上）
}
```

## 還有範本在用的範例不能單獨刪除

`DELETE /api/materials/:id`：教師自己的（個人）教材還有範本用它當範例時 → **409**，不刪任何東西，訊息指出是哪個範本：「這份檔案是範本「L2 學習單版型」的原檔，範本還在用它。要刪除的話，請刪除那個範本，原檔會一起刪除。」（好幾個範本時：「這份檔案是 2 個範本（「A」、「B」）的原檔…原檔會跟著最後一個範本一起刪除。」）。以前這樣刪會讓範本失去原檔。平台教材的規則不變（管理員刪除後，用它做的範本繼續可用，`source_material` 變成 null）。

## 沒有範本在用的原檔

這次修正之前刪除的範本留下的範例，以及上傳了卻沒有做成範本的範例（例如讀取失敗後被刪除、上傳後取消），都還在。不自動刪除，列給教師自己決定：

| Method | Path | 回應 |
|---|---|---|
| GET | `/api/materials?purpose=worksheet_sample&orphaned=true` | 和 `GET /api/materials` 相同的 `{ materials, usage, limits, storage, uploads_enabled }`；`materials` 只有**自己的**個人範例中**沒有任何範本在用**的，新到舊。`orphaned=true` 沒有配 `purpose=worksheet_sample` → 400 |

刪除走既有的 `DELETE /api/materials/:id`（真的刪除，同「刪除」一節）；別人的 → 404。

## 前端

- **我的範本的卡片**（`/templates?tab=mine`）：和我的教材一樣，卡片上有「更多動作」（⋯）→「刪除」。只出現在自己的範本；平台範本沒有（平台範本在「教材與範本管理」由 `pi`／`kb_manager` 管理）。按下後開確認視窗（`role="alertdialog"`，標題「永久刪除「…」？」），讀取範本詳細後說明會刪掉什麼，取消時焦點回到 ⋯。
- **確認文字**（卡片與範本頁「刪除這個版型」共用 `templateDeleteConsequences`）：「刪除後無法復原：這個版型的所有版本都會刪除。用它做過的學習單會留著，只是不再連到版型；原本上傳的檔案「…」也會一起永久刪除。」；別的範本還在用時是「原本的檔案「…」還有別的範本在用，所以會留著。」；沒有原檔時只有前兩句。
- **「沒有範本在用的原檔」**：我的範本卡片下方的小區塊，列出上面的清單（標題、檔名與上傳日期、「查看」在側邊檢視器打開原檔或文字、「刪除」用和我的教材相同的確認視窗）。沒有任何一份（或讀不到清單）時整個區塊不出現。後端拒絕（409、503）時，訊息顯示在確認視窗裡。

---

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

- 貼上的教材（`origin = "paste"`）：`PUT /api/materials/:id` `{ title?, text, edit_from? }`（`edit_from`：`home`／`prep_session`／`worksheet`／`library`，只寫進研究紀錄，其他值忽略）。就地修改並重新分段，沒變的段落沿用 `id`。上傳的檔案不能改文字（原本的 400 訊息）：網頁改提供「只選要用的段落」或「換一份教材」／「回上一步」。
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

設計、隱私與研究紀錄見 [COMMUNITY.md](COMMUNITY.md)。全部需要登入。主持人的研究開關 `community_enabled` 預設關閉：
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
| `GET /api/worksheets/{id}/share` | 只有擁有者；別人的、已刪除的或還沒有內容的學習單 404。→ 這份學習單在「我的分享」的那一列（形狀同 `GET /api/community/mine` 的 `items[]`，不含 `match`）。「我的作品」的「分享」用它打開分享視窗 |
| `PUT /api/worksheets/{id}/share` | 只有擁有者（別人 404）。`{shared: true, name: "name"｜"anonymous", allow_remix?: bool}` 分享或改選項（第一次分享 `name` 必填，沒有預設；沒有內容的學習單 409；`allow_remix` 沒給：新分享為 true、改選項時維持原值）。`{shared: false}` 取消分享（立即生效，重複取消無害；貼文、說明、連結、圖片和收藏都留著）。另可帶 `note?`（≤ 2000 字）、`links?: [{url, label?, kind?}]`、`images?: [image_id…]`（沒帶＝不變；非空時需要第二個開關）。→ `{id, post_id, shared, shared_at, name, allow_remix, hidden, note, links, images}`（`id` 是學習單；`post_id` 在還沒有貼文時是 `null`；`hidden`＝主持人已隱藏，仍是 `shared` 但沒有人看得到） |
| ★ `POST /api/worksheets/{id}/share/images` | multipart 欄位 `file`；只有擁有者（別人 404）。替這份學習單的貼文上傳一張**未發佈**的圖（分享請求的 `images` 列了才上牆），還沒有貼文時先建立一筆沒有分享的貼文。→ 201 `image`；這則貼文已有 8 張未發佈的 409；格式不對／太大／壞檔 400 |
| `GET /api/community/worksheets` | 探索：所有分享中、未刪除的學習單（含自己的，`is_mine`）。查詢：`q`（搜尋字，≤ 100 字，規則見 `docs/SEARCH.md`；比對標題 5、素材類型與學生任務 `labels` 3、內容／語言目標 `objectives` 2，不搜學習單內文；`%`、`_` 當一般字元）、`sort` = `relevance`（有 `q` 時的預設，相關程度高到低再依分享時間新到舊）／`newest`（沒有 `q` 時的預設）／`remixed`／`saved`（明確指定的排序優先；`relevance` 沒有搜尋字時等同 `newest`）、`output` = `worksheet`／`comprehension`／`tiered`、`level` = `basic`／`standard`／`advanced`（有這個版本）、`since_days`（1–366，只留最近 N 天內**分享**〔`shared_at`〕的，超出範圍 400）、`limit`（預設 24，最多 60）、`offset`。→ `{items: [Card], total, limit, offset}`。有搜尋字時每張 Card 多 `match: {fields: ("title"\|"labels"\|"objectives")[], snippet: null}`，沒有搜尋字時沒有 `match` |
| `GET /api/community/saves` | 我的收藏，最新收藏在前；同樣的查詢；有搜尋字時先依相關程度（其他 `sort` 值照舊被忽略）。→ 同上（含 `match`），每項多 `saved_at`，另有 `unavailable`（已取消分享或刪除、現在看不到的收藏數） |
| `GET /api/community/mine` | 我的分享：自己有內容的學習單，最近修改在前（`q`、`shared_only=true` 只列分享中且沒被隱藏的、`sort=remixed` 被借用最多的在前〔其次最近修改〕、`limit`、`offset`；`q` 規則與欄位同探索，有搜尋字時先依相關程度）。→ `{items: [{id, title, updated_at, shared, shared_at, name, allow_remix, saves, remixes, stickers, sticker_kinds, output, levels, cover, hidden, note, links, images, match?}], total, limit, offset}`（`sticker_kinds`＝`[{sticker, count}]`，這份學習單收到哪幾種貼紙各幾張，依預設順序、0 張的不列，算法和 `stickers` 相同所以加起來等於它，沒有誰送的；`hidden`＝主持人隱藏了；`note`／`links`／`images` 是自己的貼文內容，第二個開關關閉時為空） |
| `GET /api/community/mine/summary` | 我的分享的合計：`{remixes, stickers}`＝自己分享中的學習單被借用（拿來改）的總次數，與自己目前在牆上（分享中、沒被隱藏、未刪除）的學習單收到的貼紙總數（`stickers_received`）。社群關閉時同其他社群端點（503） |
| `GET /api/community/worksheets/{id}` | 預覽（唯讀）：`?level=` 選版本（預設第一個）。→ 下面的 `Meta` 加 `level`、`sheet`（學生版 `WsSheet`，含它印的圖）與 `note`、`links`、`images`（擁有者的說明、連結、圖片）。不在分享中、已刪除、被主持人隱藏 404。記 `community_view` |
| `GET /api/community/worksheets/{id}/images/{image_id}` | 預覽裡的一張圖（JPEG）；只有分享中、該位置目前的圖 |
| `POST`／`DELETE /api/community/worksheets/{id}/save` | 收藏／取消收藏 → `{id, saved}`。不能收藏自己的（400）；不在分享中 404（取消收藏不受限）；重複無害 |
| `POST /api/community/worksheets/{id}/remix` | 拿來改 → 201 `{worksheet_id}`（副本：內容含參考答案，但區塊的 `teacher_notes` 清空、`message` 為 `null`）。`allow_remix` 為 false 403；自己的 400；不在分享中 404 |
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
- `GET /api/community/worksheets/{id}`（預覽）多 `resources: [{id, title}]`：連到這份學習單、在牆上、名稱模式相同的資源（最多 20，新的在前；第二個開關關著時 `[]`）。
- 研究事件 `community_resource_shared` 多 `link`（`none`／`lesson`／`worksheet`）、`linked_lesson_id`、`linked_worksheet_id`。

| 方法／路徑 | 說明 |
|---|---|
| ★ `GET /api/worksheets/{id}/resources` | 這份學習單上掛的資源（教師端參考），先掛的在前。→ `{items: [{post_id, block_id, resource: ResourceCard}], unavailable}`。`block_id` 是 `null`＝整份。已取消分享或被隱藏、且不是自己的資源不回內容，只計入 `unavailable`；自己的資源任何狀態都回。別人的學習單 404 |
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

`usage_logs` 新事件：`community_share`（多 `post_id`、`note`、`links`、`images`＝上牆的張數）、`community_unshare`（多 `post_id`）、
`community_view`、`community_save`、`community_unsave`（兩者多 `post_id`）、`community_remix`、`community_compose`、`community_sticker_given`、`community_sticker_removed`、
`community_resource_shared`、`community_resource_unshared`、`community_resource_deleted`、`community_resource_view`、
`community_resource_save`、`community_resource_unsave`、`community_post_hidden`、
`community_card_view`、`community_card_settings_changed`、`community_card_report`、`community_card_hidden`、`community_card_report_resolved`
（只記編號、布林值、數量與固定標籤，欄位見 COMMUNITY.md）。


## 通知（Migration `0083_notifications.sql`）

右上角鈴鐺和首頁「最近動態」讀的清單。只能讀自己的。`notifications` 資料表沿用 `0001` 的預留表：
新增 `payload`（JSONB）、`read_at`、`dedupe_key`；移除從沒用過的 `state`、`email_on`（沒有寄信，已讀與否只剩 `read_at`）。
`UNIQUE (teacher_id, dedupe_key)` 讓同一件事只寫一次（鍵為空時不受限）。`kind` 限六種：`borrowed`、`sticker`、`reflection_due`、`core_revision_due`、`cards_launched`、`share_names_changed`。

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
| `core_revision_due` | 讀清單時：單元的課前 CoRe 已完成、這個單元最近一次上課結束 ≥ 3 天（30 天內），且那次之後沒有完成單元後修訂；每個（單元, 那次上課）一則（`core_revision_due:{unit_id}:{run_id}`），同一單元又教了新的一堂時只顯示最新那則；`created_at` 是寫入的時間；`ended_at` 為 RFC 3339。點了開 `/units/{unit_id}/core?revise=1` | `unit_id`、`unit_title`、`run_id`、`ended_at` |

清單、未讀數和標記已讀套用同一組隱藏規則：事情已經做完或東西已經刪掉的通知不列出、不計入未讀、也不會被標記——
已補寫課後（或課、單元已刪）的 `reflection_due`；學習單已刪的 `borrowed`、`sticker`；單元已刪、在 `ended_at` 之後完成了單元後修訂（略過「這次你多想到了什麼？」也算完成），或同一單元已有較新一則的 `core_revision_due`。

程式在 `api/src/notifications.rs`（`notify(tx, teacher_id, kind, payload, dedupe_key)` 在事件自己的交易內寫入）；
前端 `NotificationBell`（上方工具列）、`useNotifications`（鈴鐺和首頁最近動態共用一份資料）、`useActivityItems`（借用與貼紙，最多 2 則）。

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

# 備課庫：單元與課例改名、刪除（#132）

備課庫的單元和課例可以改名、可以刪除；刪除前先說會一起刪掉什麼。教材平台的卡片上，管理知識庫的帳號也可以刪除平台教材與平台範本。沒有資料表變動：`units.deleted_at`、`lessons.deleted_at`、`worksheets.deleted_at` 原本就有，只是以前沒有端點會設定。

## 刪除是軟刪除，研究紀錄保留

依 `0001_init.sql` 的原則（內容版本化、刪除用 `deleted_at`）與研究紀錄 #131：刪除只是把列標上 `deleted_at`，**不刪任何一列**。

- **刪除單元**：一個交易內把單元、它底下還在的課例、以及**連到這些課例的教師自己的學習單**都標上 `deleted_at`。單元的 CoRe（版本、重點、回答與修訂紀錄）、班級取用（`class_units`，`removed_at` 不變）、課例底下的教案版本、SOP 版本、上課紀錄與書籤、AI 互動、教師決定都**原樣保留**；它們只能經由單元或課例讀到，而所有讀取路徑原本就排除已刪除的單元與課例，所以畫面上不會再出現。
- **刪除課例**：同上，只是範圍是這一個課例和連到它的學習單。
- 學習單一起隱藏後，社群分享、我的作品、備課頁都不再列出（同 `DELETE /api/worksheets/:id`）。保留的預覽圖在提交後盡力移除，失敗不影響刪除。
- 教師畫面上無法復原（沒有「還原」端點）。

## 端點（皆需登入；只能刪除、改名自己的，別人的回 404）

| 方法 | 路徑 | 回應 |
|---|---|---|
| GET | `/api/units/:id/delete-preview` | `UnitDeletePreview`：刪除這個單元會一起隱藏什麼，讓確認畫面說清楚 |
| DELETE | `/api/units/:id` | `{ ok: true; lessons_deleted: number; worksheets_deleted: number }`。已刪除或不是自己的 → 404 |
| GET | `/api/lessons/:id/delete-preview` | `LessonDeletePreview` |
| DELETE | `/api/lessons/:id` | `{ ok: true; worksheets_deleted: number }`。已刪除、單元已刪除或不是自己的 → 404 |

```ts
interface UnitDeletePreview {
  lessons: number;      // 還在的課例
  worksheets: number;   // 連到這些課例、教師自己、還在的學習單
  runs: number;         // 這些課例的上課紀錄（刪除後不再顯示）
}
interface LessonDeletePreview { worksheets: number; runs: number; }
```

改名沿用既有的 `PUT /api/units/:id` 與 `PUT /api/lessons/:id`（`{ title }`；空白 → 400）。單元會離開哪些班級，前端用 `Unit.classes` 說明。

## usage_logs 新事件

- `unit_deleted`：`{ unit_id, lesson_ids, worksheet_ids }`
- `lesson_deleted`：`{ lesson_id, unit_id, worksheet_ids }`

## 前端

- **備課庫**（`/units`）：每一列「加到班級」旁有「更多動作」（⋯）→「改名」、「刪除」。
- **單元頁**（`/units/:id`）：單元名稱旁的 ⋯ 可改單元名稱或刪除單元（刪除後回到備課庫並說一次「已刪除單元「…」。」）；每一節課例的列也有 ⋯ →「改名」、「刪除」。
- **我的作品**（`/prep`，#344）：逐步設計課例的卡片和清單有「刪除」，打開同一個「刪除課例」確認視窗；刪除後焦點回到作品清單（見「逐步設計（首頁第三張卡片）」）。
- **改名**開對話框，欄位帶目前的名稱；空白時直接提示「請輸入單元名稱。」／「請輸入課例名稱。」不送出，名稱沒變就直接關閉。
- **刪除**開確認視窗（`role="alertdialog"`，標題「刪除單元「…」？」／「刪除課例「…」？」），先讀 `delete-preview` 再列出「會一起刪除：3 節課例、5 份學習單、單元想法（`core_status` 不是 `none` 時）、2 次上課紀錄」，單元另說「也會從高一 3 班、高一 7 班移除。」，最後「刪除後無法復原。」。讀取完成前刪除按鈕不能按；讀不到時改說一般的說明，仍可刪除。取消時焦點回到 ⋯；刪除後那一列不在了，焦點移到頁面標題（備課庫）或「課例」標題。
- **教材平台**：`manage_knowledge` 帳號（`pi`、`kb_manager`）在「平台教材」（`/reference`）的卡片、「學習單範本」的平台範本卡片上有 ⋯ →「刪除」，確認文字與「教材與範本管理」相同（兩處共用 `PLATFORM_MATERIAL_DELETE_NOTE`／`PLATFORM_TEMPLATE_DELETE_NOTE`），送的是既有的 `DELETE /api/admin/library/:id`／`DELETE /api/admin/library/templates/:id`（真的刪除，規則見「我的範本：刪除範本連同原檔」）。一般老師看不到 ⋯。

## 尚未處理

- 社群分享的學習單由管理員下架：主持人可以隱藏貼文（`PUT /api/admin/community/posts/{post_id}/hidden`），見「社群」。

# 從學習單開啟備課對話

凡是做出學習單的，都能用右邊的對話請 Manna 修改。逐步設計（`/lessons/:id` 的「做學習單」）、初稿檢核「轉入學習單」、自己建立或社群改編的學習單本來沒有備課對話（`worksheets.prep_session_id` 是 `null`）；開啟這些學習單的舊網址時會自動建立對話並轉址。逐步設計的七步驟工作區與初稿檢核頁本身不加對話。

- `POST /api/worksheets/:id/prep-session`（`{}`）：
  - 第一次 → 201 `{ session_id, created: true }`：建立對話（沒有輪次），學習單的 `prep_session_id` 設成它，對話記下 `source_worksheet_id`。對話的標題、教材（學習單的教材庫來源，老師還讀得到時）、班級（還是自己的時）從學習單帶入。
  - 之後 → 200 `{ session_id, created: false }`，同一個對話。同時開兩個分頁也只會有一個（鎖住學習單那一列；`prep_sessions (source_worksheet_id)` 對未刪除的對話有唯一索引）。在對話裡做的學習單回傳那個對話。
  - 別人的學習單、已刪除的學習單 → 404。
- 首次開啟沿用學習單的更新時間，在「我的作品」由同一位置的對話列代表它。對話更新或修改其中的學習單後，排序取兩者較新的時間。
- `PrepSession.source_worksheet`：`{ id, title, version_no, running, entry }`（`entry` 是學習單怎麼來的：`lesson`＝逐步設計、`draft_review`＝初稿檢核、`direct`、`community_remix`、`community_compose`…）；學習單刪掉了是 `null`。`PrepSessionSummary.source_worksheet_id`（對話自己做學習單的是 `null`）。還沒有輪次做出學習單時，旁邊的窗格顯示這份；`chat` 沒有 `worksheet_id` 時改這份（輪次做出別的學習單後改最新的，選單第一項是「原本的學習單」）。卡片的預覽圖在沒有輪次的學習單時也用它。
- 刪除對話照舊連同學習單一起刪除（「我的作品」裡那一列代表兩者）。
- 對話讀到的學習單來源（只有對話為之而開的那份，放在固定前綴的最後，習慣之前；`input_snapshot.prep.worksheet_origin` 記 id 與數量，`prompt.user` 只記字數與雜湊）：
  - 逐步設計：單元與課例名稱。
  - 初稿檢核：那份初稿**最近一次完成**的 SIOP 檢核（轉入的那一版；那一版沒有檢核時用更早、最近一次完成的，並註明），逐項列出部分符合與未見：項目、缺項 `gap`、依據的位置與原文、檢核建議修改或新增的位置（`fix_at`；舊的檢核沒有），以及老師在檢核頁記錄的處理（我會修改／保留原設計與理由／不適用）；符合的只列編號。依據與建議位置的區塊字母換成學習單現在對應的區塊名稱與 `block_id`（轉入時初稿第 k 區就是 `b{k}`；改過字母、關閉或刪掉的照實寫）。所以老師可以問「照 SIOP 1-2 的缺項，建議我改哪一區、怎麼改」。這是對話的 context 而不是工具：內容短、整場對話都一樣（命中提示快取），而且正是這個對話要回答的問題，不必多花一次呼叫去拿。
- `usage_logs` `prep_session_created`（為學習單開的對話）：`session_id`、`worksheet_id`、`source`（`stepwise`、`draft_review`，其他照 `worksheets.entry`）、`source_id`（逐步設計是 `lesson_id`，初稿檢核是 `review_id`）、`lesson_id`／`sop_version_id`（逐步設計）或 `review_id`／`review_version_no`（初稿檢核）、`unit_id`（逐步設計與初稿檢核記來源的單元；其他記這個對話的單元；沒有是 `null`）、`material_id`、`class_id`、`entry: "worksheet"`、`auto: true`、`ui_version: 5`。第一輪的 `prep_turn_created` 記 `first: true`。
- 假模型：`FAKE_CHAT_BLOCKS` 在沒有任何區塊有題目時（轉入的初稿）加在第一區後面。

# 初稿檢核：上傳的初稿怎麼分區塊

以下為**新增**；既有端點只多了一個上傳欄位與兩個回應欄位（上傳的 `draft_note`、初稿的 `notice`）。Migration `0071_draft_review_read_note.sql`。

「我已有初稿，請 Manna 檢核」上傳的 Word 或 PDF 初稿，由 `POST /api/draft-reviews` 的 `source_material_id` 切成區塊（一個大題一塊），檢核時引用「區塊 B 第 3 行」。Word 從檔案本身讀標題、表格與段落。PDF 的文字層常常字都對、順序不對：文字方塊與表格多的學習單，解析器照畫的順序吐字、跨行的字黏在一起，有時整頁只有一行，切出來就只剩「區塊 A」。所以 **PDF 初稿一律先用 OCR 讀版面**，再拿文字層核對字，不另外呼叫語言模型。教材庫的其他上傳照舊：文字層優先，看起來壞掉才辨識（Phase 2.10「什麼時候辨識」）。

## 上傳表單

- 送 `POST /api/materials/upload` 時多帶 `read_layout=true`（Phase 2.10「什麼時候辨識」第 4 點）。OCR 開啟時 PDF 回應 `ocr.status = "queued"`。
- 上傳區寫明「上傳的 PDF 會先用文字辨識服務讀取版面，再由 Manna 分成區塊。」。辨識服務與紀錄規則同 Phase 2.10（不記圖或文字）。
- **辨識中**：「Manna 正在讀初稿的版面（第 n／m 頁）…」與「讀好就可以按「開始檢核」，不用重新上傳。」，每幾秒問一次；按鈕停用（這時伺服器對 `POST /api/draft-reviews` 回 409，同 Phase 2.10）。讀好後就能送出，不必重新上傳。
- **辨識失敗**：原因與「再試一次」，加上「也可以直接送出，Manna 會改用檔案裡的文字分區塊。」；送出就用文字層，和以前一樣。
- **OCR 沒有開啟**（`ocr.status` 仍是 `none`，文字來自檔案）：「這次沒有用文字辨識，會直接用檔案裡的文字分區塊。」，分法和以前一樣。
- **辨識完但沒有讀到字**（`ocr.status = "done"`，文字仍來自檔案）：「文字辨識沒有讀到文字，會直接用檔案裡的文字分區塊。」。
- **伺服器沒有開始辨識**，上傳回應帶 `draft_note: { reason, message }`，表單照 `message` 說（Phase 2.10「什麼時候辨識」第 4 點）：
  - `too_long`：初稿文字已超過 16,000 字（Word 也會說），訊息同送出時的 400「初稿約 n 字，檢核最多 16,000 字。…」，以錯誤顯示、按鈕停用；不會先辨識一輪再被拒。
  - `too_many_pages`：「這份 PDF 有 n 頁，文字辨識最多讀 m 頁，所以這次不用文字辨識讀版面，會直接用檔案裡的文字分區塊。」。
  - `in_use`：「這份檔案已經在你的教材庫裡，而且有課例、學習單或註記用到它。為了不改動它，這次不用文字辨識讀版面，會直接用檔案裡的文字分區塊。」。同一份檔案已有 OCR 文字時直接沿用，沒有東西用到它時照常辨識，都沒有 `draft_note`。

## PDF 怎麼分區塊（`prep::draft_review::blocks`、`prep::draft_review::ocr`）

1. **順序與結構看 OCR**（`blocks::ocr_pieces`）：`text_source = "ocr"` 時從 `materials.ocr_pages` 的版面區塊讀，依頁碼排好；`Page-Header`、`Page-Footer`、`Picture` 等和段落一樣略過，但圖片（`Picture`、`Image`、`Figure`）記在它後面那一段上（第 2 點的圈號用得到）。每一行一段、記頁碼；`Section-Header` 當標題；兩行以上的 `Table`（一列一行）與 `List-Group`（一項一行）整個當一個單位，和 Word 的表格一樣不拆。這些行必須和教材現在的段落一字不差，否則（例如辨識結果之後換過）改用段落，和以前一樣。段落的考卷題組與封面（`materials::exam`）跟著帶過來，所以 OCR 讀的考卷照舊一個題組一塊。
2. **大題標記**（`blocks::marker`，Word 與 PDF 共用）：原有的「一、」「(一)」「第一部分」、羅馬數字、Part／Section／Unit／Lesson、Task／Activity／Step、A. B.（連成一串的選項不算）、常見段名（Warm-up、Vocabulary、Exit ticket、暖身、字彙…）、Word 標題樣式與 `Section-Header`，再加上**圈號數字**：①–㊿、❶–⓴、⓵–⓾、➀–➉、➊–➓、㊀–㊉（⑴、⒈ 這類括號與句點數字不算；同一段裡還有同一種圈號是一行選項，也不算）。圈號常常是大題裡的題號，所以只在下列條件都成立時開新區塊（`blocks::circled_tasks`）：
   - 初稿裡**寫出來的**其他大題標記（「一、」「Part A」「(一)」「Task 1」、段名、A. B. 段）少於兩個；有兩個以上時那些才是大題，圈號是裡面的題號。只有一個（例如標題「Unit 2」、表頭的「Learning objectives」）不算數。Word 標題樣式與 `Section-Header` 不算，因為 OCR 常把一個大題的標題標成 `Section-Header`、下一個標成一般文字。
   - 同一種圈號至少出現兩次，而且一路往上數；又從 ① 數起（① 在 ② 之後）的，是每個大題各自的題號。兩種圈號都符合時，選號碼之間隔著內容（大題的文字、表格、OCR 讀到的圖）的那一種，再不然選先出現的：❶ 大題裡的 ① 題目留在大題裡，開頭一句零散的「① Bring your book.」也決定不了。
   - 相鄰段落連號（「① Who?」「② Where?」一題一段）是題目；除非那一串每一段讀起來都像大題的標題或指示（不是問句、沒有填空底線或括號、不是單一個字）：OCR 略過大題的圖片後，「❶ Look and say.」「❷ Listen and circle.」可能就相鄰了。中間有 OCR 讀到的圖片時本來就不算相鄰。

   至少有兩個大題標記時，其他段落併進上一個大題；沒有時照以前一段一塊。
3. **字看文字層**：伺服器從存檔的 PDF 重新擷取文字層（`materials::extract::pdf_layer`）。文字層可讀（`ready`，而且字元本身沒壞：`materials::ocr::poor_text` 不成立；沒有行結構不算壞，那正是要對照的情況）時：
   - **校正**（`ocr::correct`）：只改 OCR 因**字形相近**而讀錯的字（`ocr::shape`：l、I、1、i、| 一類，O、o、0 一類，rn 與 m、cl 與 d、vv 與 w），而且只改成文字層裡有的寫法；其他字母或數字不同就是另一個字，從不改（「horse」不會變成文字層的「house」，「unit14」不會變成「unit13」）。網址與 e-mail：只差這些形近字。數字：只差 O、o → 0；l、I → 1 或破折號、波浪號。英文單字：至少 5 個字母、只差這些形近字（「0bjective」「earIy」）、只有一個候選，**而且它旁邊的字在文字層裡也緊鄰著它**（前一個或後一個，黏住也算）：OCR 從圖片讀到的字不在文字層裡，不會被「校正」成文字層的另一個字。網址裡的字與數字不另外校正。文字層原本就有的寫法不改，有兩個以上候選的不改，**也從不拿文字層的整段話**（那正是黏住、亂序的部分）。
   - **覆蓋率**（`ocr::coverage`）：文字層的字母與數字有幾成出現在 OCR 讀到的全部文字（含頁首頁尾）裡，取整數百分比。先做 NFKC、轉小寫，在空白、標點、小寫轉大寫、字母與數字交界處切開，短於 2 個字元的不算；中日韓字元一個字一個字算。空白、標點、項目符號、作答底線都不算，所以文字層黏住的「thepets」在 OCR 的「the pets」裡找得到。文字層的字母數字少於 100 時不算覆蓋率。
   - 覆蓋率 **低於 90**：照 OCR 分區塊，檢核頁提醒「Manna 讀這份檔案時可能漏了一些文字，請對照原檔檢查。」（`read_note = "ocr_partial"`）。
   - 覆蓋率 **低於 60**：OCR 讀到的不是這份檔案的內容（某頁失敗、輸出被截斷、整頁被當成圖），改用文字層分區塊，提醒「文字辨識讀到的內容和檔案裡的文字差很多，這次改用檔案裡的文字分區塊，順序可能和原檔不同，請對照原檔檢查。」（`read_note = "text_fallback"`）。**例外**，照 OCR 分區塊、提醒同低於 90（`ocr_partial`）：文字層**沒有行結構**（`materials::ocr::unbroken_text`，改用它就又只剩一個區塊），或文字層**每段字都有兩份**（例如 Canva 的陰影字畫了兩次：文字層的每個字都在 OCR 結果裡找得到，只是次數少一半；判斷方式是每個字只算一次的覆蓋率 `Coverage::distinct` 至少 90）。
   - 門檻的理由：原生數位的頁面轉成圖後，OCR 幾乎逐字讀對，校正後剩下的（讀錯的短字、符號）只差幾個百分點；少了一成以上，表示有文字方塊、段落或整頁沒讀到。正式環境的實際數字看 `draft_review_created` 的 `coverage`。
   - 文字層沒有、或字元本身壞掉（掃描檔、零寬字元）時沒有可對照的：直接用 OCR 的結果，不算覆蓋率。原檔讀不到時也一樣。
   - 每一段只校正一次；覆蓋率一次掃過 OCR 的文字就把文字層所有的字算完（Aho–Corasick），不會隨字數相乘變慢。
4. 之後照原有規則：區塊不超過欄位長度、不跨頁，超過 60 塊時合併相鄰的。考卷（`materials::exam`）的題組照舊一組一塊。

`POST /api/draft-reviews` 先用教材現在的段落檢查長度（超過 16,000 字就 400，不再重讀原檔、不比對），才做第 3 點；改用文字層時再檢查一次。

## 回應、資料與紀錄

- `GET /api/draft-reviews/:id` 多一個選填欄位 `notice: string`（上面兩句提醒之一；沒有時省略），檢核頁顯示在「初稿內容」標題下。只有第 1 版（從檔案切出的那一版）有；教師編輯後的版本是她自己的內容，不再提醒。
- 資料（`0071_draft_review_read_note.sql`）：`draft_reviews.read_note`，`ocr_partial`｜`text_fallback`｜`NULL`。只存代號，句子在程式裡（`prep::draft_review::ocr::notice`）。
- `usage_logs` `draft_review_created` 多 `read_by`（`ocr`｜`text`；貼上的初稿是 `null`）與 `coverage`（0–100；沒有算時是 `null`）。只有數字與代號，**從不記初稿的文字**。

## 測試

`FAKE_OCR_WORKSHEET`（Phase 2.10「測試用假 OCR」）回傳一份有版面標籤的虛構學習單。`api/tests/accounts_home_misc/ocr.rs` 用合成的「整頁一行」文字層測：辨識中 409、讀好後依版面分出的區塊（頁首、大題、表格、清單）與校正過的單字、網址、頁碼，覆蓋率高、低、很低三種情況與提醒（編輯後的版本不再提醒），以及不辨識的三種 `draft_note`（頁數、太長、已被註記用到的同一份檔案；沒人用到的照常辨識）和教材庫裡沒有行結構、頁數超過上限的 PDF 不自動辨識；`api/tests/accounts_home_misc/materials.rs` 測 OCR 關閉時照文字層分區塊、沒有提醒。單元測試在 `prep::draft_review::blocks`（圈號：大題裡的題號、重新數起、零散的一個、相鄰但像大題、中間有圖片；OCR 讀的考卷題組）、`prep::draft_review::ocr`（只改形近字、要鄰字吻合、網址、圖片裡的字不被改、文字層沒有行結構或有兩份時不退回、覆蓋率與 `str::matches` 一致）與 `materials::ocr`（沒有行結構的門檻與頁數）。前端在 `web/src/__tests__/draftReview.test.tsx`。

# 初稿檢核頁：兩欄各自捲動、檢核結果跟著新版本、沒存的修改不會不見

## `GET /api/draft-reviews/:id?version_no=&check_id=` 的變動

- `check.version_no`：這次檢核讀的是第幾版（舊的欄位 `id`、`status`、`error`、`core_used`、`items` 不變）。
- **檢核跟著新版本**：老師修改初稿、儲存新版本後，新的版本還沒有檢核。這時（沒帶 `check_id`、所顯示的版本自己沒有任何檢核）`check` 回**較早版本中最近一次 `done` 的檢核**，連同它的 `decisions`；`check.version_no` 小於 `version_no` 就是這種情形。所顯示的版本有自己的檢核（不論進行中或失敗）就用它，不再帶前一版的；帶了 `check_id` 只找那一版自己的檢核（找不到 404）。`checks`（紀錄清單）仍只有真的跑過的檢核。
- **位置換算**：帶過來的檢核，每筆 `evidence.block`／`evidence.line`／`evidence.page` 和 `fix_at.block` 都換成**所顯示的版本**的位置。回應時才算，資料庫裡存的檢核不改。
  - `save` 在新版本每個區塊記下 `from`（它來自上一版的第幾塊，從 0 起算；新區塊與這次改動前存的版本沒有）。區塊 JSON 因此多一個選填欄位 `from`，不需要 migration；`GET` 的 `blocks` 不回 `from`。前後兩版文字與頁碼都一樣時仍不產生新版本（`from` 不算內容）。
  - 隔了幾版就沿著每一版的 `from` 一步一步追。追不到（區塊被移除，或那一版沒有 `from`）時，在下一版找文字完全相同的區塊；也沒有就算移除：evidence 多 `gone: true`（區塊字母是舊的，不可當連結用），`fix_at` 變 `null`。
  - 每筆 evidence 多 `changed: boolean`：引文不在對應區塊的那一行了（比對的方式跟檢核產生 `quote` 時一樣：去頭尾空白、最多 180 字）。同一個區塊裡這一行只是移到別行時，`line` 改成新行號、`changed` 為 `false`。`gone` 的 evidence 是 `changed: false, gone: true`。自己版本的檢核沒有 `changed`、`gone` 這兩個欄位。
- `POST /api/draft-reviews/:id/checks/:check_id/decisions/:item_id` 不變：只要求是這份初稿的 `done` 檢核，所以帶過來的檢核可以照樣記錄處理方式。

## 頁面（`web/src/pages/DraftReviewPage.tsx`）

- 寬螢幕（兩欄，> 50rem）：「初稿內容」「SIOP 檢核」兩個面板各自有垂直捲軸（`max-height` 用 `--sticky-top`，同 `.help-panel`），標題列在面板內黏在最上面；編輯時「儲存新版本／新增區塊／取消編輯」黏在左面板最下面。點依據、「建議改在區塊 X」或標籤只捲動**目標所在的那個面板**（大致置中），不動正在讀的面板、也不動整頁；`focus()` 用 `preventScroll`。窄螢幕（一欄）照舊捲整頁（`scrollIntoView`）。
- `check.version_no !== version` 時，清單上方有一行「這是第 n 版的檢核結果。初稿已經改到第 m 版，全部改完後可以按「重新檢核」。」（畫面上是舊版時改寫成「這是第 n 版的檢核結果，第 m 版沒有自己的檢核。」）。`changed` 的依據保留連結並加註「這一行已經改過」（不再標出該行）；`gone` 的依據沒有連結，引文旁寫「原本的區塊已經移除」。草稿上的標籤與「建議改在區塊 X」用換算後的位置。「這個版本還沒有檢核結果。」只在沒有自己的、也沒有帶過來的檢核時出現。`canDecide`：帶過來的檢核是最新一次 `done` 的檢核、且畫面上是最新版時才可以記錄處理方式。儲存新版本後，正在處理的項目維持標示並捲到可見。
- **沒存的修改**：編輯器開著時，正在編輯的區塊（只在跟已存版本不同時）存在 `localStorage`，鍵是 `manna.draftReview.edit:{review_id}:{起始版本}`，值 `[{ text, from, page }]`（讀寫都包 try/catch）。同一份初稿同一版再開時，直接開著編輯器放回這些區塊並顯示「已還原上次還沒儲存的修改。」與「捨棄」。儲存新版本、取消編輯、捨棄、以及開啟時起始版本已不是最新版（同一份初稿其他版本的鍵）都會清掉。


# 初稿檢核：留在學習單旁邊、看原檔、還沒處理的項目

## 回應的變動

- `WorksheetState`（`GET /api/worksheets/:id` 等，只有學習單的老師讀得到）多一欄 `draft_review: { review_id, version_no, title } | null`：這份是初稿檢核「轉入學習單」做的，且那份初稿檢核還在、還是這位老師的；否則 `null`。`version_no` 是轉入的那一版：初稿該版的區塊 A、B、… 就是學習單的區塊 `b1`、`b2`、…（轉入時的對應；之後學習單區塊增減，對應以區塊 id 為準，id 不在了就沒有連結）。
- `GET /api/draft-reviews`（`ReviewSummary`）多一欄 `worksheet_id: number | null`：這份初稿最近一次轉入、而且還沒刪除的學習單（任何一版）；沒轉過或學習單已刪是 `null`。
- 其他初稿檢核的回應不變；記錄處理方式仍用 `PUT /api/draft-reviews/:id/checks/:check_id/decisions/:item_id`。

## `GET /api/materials/:id/pages/:page`（看原檔）

- 上傳的 PDF 第 `page` 頁（從 1 起）的圖片：`image/jpeg`，寬 1000 px，由 `pdftoppm`（正式映像已有 poppler-utils）轉出；不論頁面形狀，長邊都不超過 2000 px（比寬度兩倍還長或橫放的頁面，整頁縮到長邊 2000 px；先以 2000×2000 裁切轉一次，碰到邊才整頁重轉，所以 poppler 的記憶體有上限）。讀取權限同原檔（自己的或平台教材，需 `UseMaterials`）；不是 PDF、沒有原檔、超過 `page_count` 或超過 60 頁 → 404；沒有儲存空間或沒裝 `pdftoppm` → 503。
- 標頭同預覽圖：`ETag`（原檔 SHA-256＋頁碼＋寬度，`If-None-Match` → 304）、`Cache-Control: private, max-age=3600`、`Vary: Authorization`，以及 `X-Content-Type-Options: nosniff` 與 `Content-Security-Policy: default-src 'none'; sandbox`。每個檔案的每一頁只轉一次：存在檔案儲存空間 `pages/w1000/<原檔 SHA-256>/p<頁>.jpg`，同一個檔案的教材共用；最後一份持有這個檔案的教材永久刪除時一起刪掉（同預覽圖：刪不掉就不刪教材、回 503）。同時轉檔最多 2 頁，名額與知識庫預覽圖分開；原檔串流寫進暫存檔，不整份讀進記憶體。
- 為什麼不直接 `inline` 送 PDF：瀏覽器內建的 PDF 檢視器不能在這個 sandbox CSP 下執行，放寬它就等於拿掉所有檔案共用的保護；手機的瀏覽器也不會在頁面裡顯示 PDF。所以仍只有圖片離開 API，`/file` 照舊是下載。

## 頁面

- 學習單頁（`/worksheets/:id`）：`draft_review` 不是 `null` 時，教材欄上方有「課文」｜「SIOP 檢核」兩個分頁（預設在檢核）。檢核面板讀 `GET /api/draft-reviews/:review_id`（最新版，可能是帶過來的檢核），列出每一項的評級、缺項、依據原文與「建議改在區塊 X」，也可以記錄我會修改／保留原設計／不適用；上方有「回到初稿檢核」。最新一次檢核還在跑或失敗時，改讀最新一次 `done` 的檢核（`?version_no=&check_id=`，位置是那一版的區塊），上方寫「較新的一次檢核還在進行（／沒有完成），這裡先顯示上一次完成的結果。」與「回到初稿檢核」；這時唯讀（同檢核頁，只有最新一次檢核能記錄處理方式），並輪詢到較新的檢核結束。「建議改在區塊 X」與依據的位置會把對應的學習單區塊（A↔`b1`…）捲到畫面中並標示幾秒；初稿已經改到比轉入的版本新時，只寫出位置、不是連結。學習單的字母照學習單現在印的（學生版、第一個程度，同編輯器）：跟初稿的字母不同時寫成「區塊 C（學習單 D 區）」（沒有字母的區塊寫「學習單「標題」」或「學習單第 n 區」，同備課對話的 `origin.rs`）；那個區塊 id 已不在學習單裡寫「區塊 C（學習單裡已經沒有這一區）」、關掉的寫「（學習單…，已關掉）」，兩者都不是連結。初稿檢核頁本身照舊只寫初稿的字母。窄螢幕（一欄）檢核面板在學習單上方、自己捲動。
- 備課對話頁（`/prep/:id`）：左邊那一欄（學習單）同樣多「學習單」｜「SIOP 檢核」兩個分頁（預設在學習單；右邊是對話，放不下第三欄）。在檢核面板點區塊位置（或「我會修改」）會切回學習單、標示那個區塊，並把焦點移到那個區塊（暫時 `tabindex="-1"`、`focus({ preventScroll: true })`；區塊不在畫面上時移到「學習單」分頁），不會掉到頁面最上層。對話一輪改了學習單（有要標示的區塊）時，如果正在看檢核，也會切回「學習單」分頁讓改動看得到（焦點原本在檢核裡就移到「學習單」分頁）。「SIOP 檢核」分頁在檢核面板第一次打開（掛上）之前不帶 `aria-controls`。
- 初稿檢核列表（`/draft-reviews`）：轉入過學習單的在日期後面寫「已轉入學習單」與「開啟學習單」連結。
- 初稿檢核頁：「查看上傳原檔」在同一個對話框裡顯示 PDF 的每一頁（圖片，唯讀；只取捲到附近的頁，還在等的請求在那一頁又捲遠或對話框關掉時取消）；Word 檔維持文字檢視，並寫一句原本版面無法顯示。對話框在手機上滿版。
- SIOP 檢核清單（檢核頁與學習單旁的面板共用元件）最上面一行「還有 N 項部分符合或未見的項目還沒處理」（部分符合或未見、且這次檢核沒有任何處理記錄的項目數；沒有則「部分符合或未見的項目都處理過了，改完可以按「重新檢核」。」），並有「只看還沒處理的」勾選（只存在畫面上，不記住）。

## 教完後修訂單元想法（CoRe post，issue #259）

- 修訂 = `core_versions.phase = 'post'` 的新版本；教學前（pre）的版本與 `unit_core/mod.rs` 讀的資料不受影響。邏輯在 `api/src/unit_core/revision.rs`，路由在 `routes/core.rs`。
- **逐字比對**：以 Unicode 字元做最長共同子序列（中文不分詞），去掉共同頭尾後兩邊字數相乘超過 400 萬就整段視為換掉；因此不另外引入 diff 套件。
- **改動最多的一題（規則 2）**：每個「學習重點 × 題號」格算「新增字數＋刪除字數」，最大者勝；同分取題號小的，再取學習重點順序在前的；全部為 0 就沒有（首頁不顯示「你多想到了這些」）。
- **勾選課堂書籤（規則 1）**：由老師自己勾「這個想法來自這次上課」，可不勾；首頁卡片的「回到當時課堂」只在有勾時出現。
- 首頁用的函式（`api/src/unit_core/revision.rs`）：`growth_for_teacher(db, teacher_id) -> AppResult<Option<Growth>>`（老師未刪除單元中最近完成的一次修訂；標題空白時退回題目文字；`link` 只在有勾選時有值）與 `revised_units(db, teacher_id) -> HashMap<unit_id, 最近完成時間>`（首頁「修訂單元想法」步驟用它；`revise_status(db, unit_id)` 是單一單元的同一判斷）。`Growth`：`{ unit_id, unit_title, version_id, completed_at, headline, headline_written, question_id, prompt, before, after: Segment[], link: { run_id, event_id, run_date } \| null, other_changes }`（`other_changes` 是其他有改動的格數；「格」是學習重點 × 題號，所以 `core_revision_completed` 的 `changed_questions` 也是格數）。
- 資料表（`0081_core_post_revision.sql`）：`core_versions.headline`（≤ 80 字）、`headline_skipped`（NULL 沒問過、true 略過、false 有寫）；`core_focuses.copied_from_id`；`core_revision_links`（勾選；取消勾選只寫 `removed_at`）；`core_revision_cells`（完成時存各格新增／刪除字數與 `before_text`、`after_text`）；`scaffolds` 的 `SC-CORE-REVISE`。
- 研究視圖 `research.core_revisions`：每個「已完成修訂 × 學習重點 × 題號」一列，含完成時存下的教學前答案與修訂後答案（`pre_answer`／`post_answer`，取自 `core_revision_cells`）、`added_chars`、`removed_chars`、`headline`、`headline_skipped`、`linked_event_ids`（目前勾選）、`link_history`（勾選與取消的時間）、開始與完成時間。研究 API 目前只有逐項端點（`routes/research`），沒有「視圖清單」可加，視圖本身供研究帳號直接讀取。
- `usage_logs` 新事件：`core_revision_started`、`core_revision_completed { unit_id, version_id, headline_written, changed_questions, linked_events }`、`core_revision_link_set`、`core_revision_link_removed`。
- 前端：單元想法頁（`CorePage`）在單元前版本完成後出現「教完了，修訂單元想法」入口（`?revise=1` 修訂、`?changes=1` 看改動；修訂畫面有未存的改動時離開會先問，改過的 AI 範例答案記為 `modified_ai_example`）；`components/core/GrowthSummary.tsx` 是首頁成長卡的內容（只用 `Growth` 型別，不含「進步」、分數、百分比）；淡紫色新增字用 `color-mix` 從既有 `--color-bloom-1` 調出，沒有新增顏色常數。

## 關於我標籤與全站搜尋（Migration `0084_teacher_tags.sql`）

老師首頁改版（#259）左欄的「關於我」與「搜尋 ⌘K」。「關於我」在畫面上改叫「我的關鍵字」（#278：老師填的是短短的關鍵字，例如「高二英文」）；程式與 API 的名稱不變。標籤只有本人看得到，不會出現在社群、通知或別的老師的畫面。

### 關於我標籤

- `GET /api/me/tags` → `{ tags: [{ id, label }] }`（依顯示順序；只含沒移除的）。
- `PUT /api/me/tags { tags: string[] }`：整組取代。每個標籤去掉前後空白，空的與重複的（不分大小寫）丟掉，順序照送來的；每個最多 12 字，整組最多 4 個，超過 → 400（這個專案的驗證錯誤一律 400），訊息為中文（「標籤最多 12 個字。」、「「關於我」最多 4 個標籤，請先移除一個。」）。去重之前送來的超過 32 個也 → 400（「一次最多 32 個標籤。」）；標籤含控制字元或看不見的格式字元（例如零寬字元）→ 400（「標籤不能含控制字元或看不見的字元。」）。回傳新的 `{ tags }`。
- 資料表 `teacher_tags(id, teacher_id, label, position, created_at, removed_at)`：移除是軟移除（`removed_at`），同一個老師同一個標籤只能有一筆沒移除的（partial unique）；「最多 4 個」由 handler 在鎖住該老師的 `teachers` 列後檢查，同時兩個請求不會超過。
- 研究紀錄：`usage_logs` 事件 `teacher_tags_changed` `{ count, added, removed }`，只記數量，**不記標籤文字**；整組沒變就不記。標籤的變動歷程留在 `teacher_tags`（含 `removed_at`）。

### `GET /api/search?q=&limit=`

- 搜老師自己的：單元（`units.title`）、學習單（`worksheets.title`）、備課（`prep_sessions.title`、`topic`）、我的教材（`materials`，`scope = personal`、`purpose = material`；標題、類別、標籤、來源說明、全文，全文命中時附 `snippet`）、我的範本（`worksheet_templates.title`，`scope = personal`）。已刪除的與別人的不會出現；平台教材不在這裡（用教材頁搜）。角色沒有教材權限（`UseMaterials`，教材相關路由都要這個權限）時，教材和範本都不搜。
- `q` 的拆詞與比對、欄位權重同所有搜尋框（`api/src/search.rs`、`docs/SEARCH.md`）；空白的 `q` → `{ items: [] }`。`limit` 預設 12，最多 30。
- 回應 `{ items: [{ kind, id, title, snippet?, url, updated_at }] }`，`kind` ∈ `unit | worksheet | prep_session | material | template`。排序：分數高的先，同分新的先（單元用建立時間，其他用 `updated_at`）。`url` 是前端頁面路徑：`/units/:id`、`/worksheets/:id`、`/prep/:id`、`/templates/:id`；教材是 `/materials?open=:id`（我的教材頁會直接開啟那份教材的檢視，已經在教材頁上也一樣；讀到後只把 `open` 從網址拿掉，重新整理不會再開，同一份也能再從搜尋開一次）。
- 實作在 `api/src/global_search.rs`（路由 `routes/me_tags.rs` 只做 HTTP）；標籤在 `api/src/teacher_tags.rs`。

### 前端

- `web/src/components/shell/SearchPalette.tsx`：左欄的搜尋入口（「搜尋」＋「⌘K」，非 Apple 平台寫「Ctrl K」；`compact` 只顯示圖示）與全域快捷鍵（⌘K／Ctrl+K，在輸入框裡也有效）。開出命令面板對話框：輸入後稍停（250 ms）才送出，結果依 單元／學習單／備課／教材／範本 分組，↑↓ 移動、Enter 開啟、Esc 關閉，另有「輸入關鍵字」、「搜尋中」、「找不到」與錯誤狀態。
- `web/src/components/shell/AboutMe.tsx`：可收合的「關於我」，＋ 在行內新增（Enter 送出、Esc 取消），標籤顯示為「# 標籤」小膠囊，每個有 × 可移除；滿 4 個時 ＋ 停用並寫「最多 4 個，先移除一個再新增。」收合狀態記在這台裝置。
- 樣式 `web/src/components/shell/searchAboutMe.css`，只用語意色票（accent、wash、ink、rule）。

## CoRe 範例庫與單元類型（issue #286，Migration `0094_core_examples.sql`）

「需要協助」第 2 層除了 Manna 的思考面向，還會顯示研究團隊替**別的單元**寫的例子。例子存在後台，由主持人新增、修改或從 CSV 匯入，從不由 AI 產生。

### 單元類型

- `units.unit_type`：`language_form`（語言形式）、`text_literacy`（文本讀寫）、`oral`（口語表達），老師選之前是 `null`。
- `Unit` 多了 `unit_type: UnitType | null`；`PUT /api/units/:id` 可以帶 `unit_type`，不是這三個值 → 400。和原本不同時記 `usage_logs` 事件 `unit_type_changed { unit_id, from, to }`（第一次選時 `from` 是 `null`）。
- 老師在單元想法頁上方選；選了之後，第 2 層會優先找同一類型單元的例子。

### 老師看到的例子

`GET /api/units/:id/core/example?question_id=Q2&focus_id=11` → `{ example: CoreExample | null; unit_type: UnitType | null }`

- 只能看自己的單元（別人的 → 404）；`question_id` 不是 Q1–Q8 → 400。`focus_id` 選填，不屬於這個單元時不記。
- 怎麼挑（`api/src/unit_core/examples.rs` 的 `pick`）：
  1. 排除老師正在寫的單元：老師的單元名稱和例子的出處單元**或教材**比對，去掉標點、不分大小寫後相同，或較短的一方被另一方包含（至少 4 個字；含中文時至少 3 個字；數字不能從中間切開，所以「Lesson 1」不算包含在「Lesson 12」裡）。老師常用課次當單元名稱，所以教材也要比。
  2. 老師選了單元類型、而且有這個類型的例子時，只從這個類型裡挑。
  3. 依（出處單元、教材）分組排序，從「單元 id 除以組數的餘數」那一組開始找這一題的例子，找不到就往下一組。所以同一份 CoRe 的八題會盡量用同一個範例單元。
  4. 同類型都沒有這一題時，改從所有類型裡用同樣的方式找。都沒有 → `example: null`。
- 每次回傳例子都寫一列 `core_example_views`（老師、單元、`core_focus_id`、題號、當時的單元類型 `unit_type`、看到的那一個版本的 `core_example_id`、時間），研究端可以對到老師當時看到的文字，也看得出當時有沒有選單元類型。
- 前端在第 2 層一起抓例子；Manna 關閉、第 1 或第 2 層失敗、或抓例子失敗時，面板有「看其他單元的例子」按鈕。老師改了單元類型（連續改的話等最後一次存好），有例子、正在抓或抓失敗的格子都標成要重抓：開著的那一格馬上重抓，其他格子下次打開時重抓。研究紀錄（`SC-CORE-HELP`）：第 2 層帶出的例子 `show` `Qn-L2-EX`；按鈕 `expand` 和 `show` `Qn-EX`；改單元類型後重抓 `show` `Qn-EX-retype`。

### 後台（主持人）

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/admin/core-examples` | – | `CoreExample[]`：目前使用中的版本，依出處單元、教材、題號排序 |
| POST | `/api/admin/core-examples` | `CoreExampleInput` | 新的 `CoreExample`（第 1 版）；範例編號已經有了 → 409 |
| PUT | `/api/admin/core-examples/:code?version=` | `CoreExampleInput`（`code` 要和網址相同，否則 400） | 內容有變：舊版本標 `retired_at`、新增 `version + 1`；沒變：回原本那一列。找不到（包括已停用）→ 404。帶了 `version`（後台會帶正在改的那一版）而目前已經不是那一版 → 409，不會蓋掉別人剛存的內容 |
| DELETE | `/api/admin/core-examples/:code` | – | `{ ok: true }`：停用（標 `retired_at`），老師不會再看到；舊紀錄保留。之後可以用同一個範例編號再新增或匯入 |
| POST | `/api/admin/core-examples/import?dry_run=` | `Content-Type: text/csv` | `{ dry_run, rows, inserted, updated, unchanged, sha256 }` |

- `CoreExample` = `{ id; code; version; source_unit; textbook; unit_type; big_idea; question_id; question_prompt; body; version_label; revised_on: "YYYY-MM-DD" | null; created_at }`；`CoreExampleInput` 是去掉 `id`、`version`、`created_at` 的同樣欄位。
- 必填：範例編號、出處單元、單元類型、題號、範例文字。範例編號只能用英文字母、數字、`-` 和 `_`（最多 40 字），而且不能是 `import`。範例文字最多 2000 字，其他文字欄位最多 300 字。
- **CSV**（UTF-8，開頭的 BOM 會略過）：欄位依標題名稱找，順序不拘，十個都要有：`範例編號,出處單元,教材,單元類型,可以遷移到新情境的重要概念,題號,題目,範例文字,版本,修改日期`。
  - 單元類型寫中文（語言形式／文本讀寫／口語表達）；修改日期寫 `2026-12-06`、`2026/12/6`（Excel 的格式）或留空；題號不分大小寫（`q1` 當成 `Q1`）。
  - 整列空白（包括只有逗號的列）會略過；錯誤訊息的列號和試算表裡看到的列號一樣（標題是第 1 列；空白列也算；範例文字裡的換行不會讓列號變多）。同一個檔案裡範例編號不能重複。
  - 有錯時整份不寫入，回 400，訊息逐列寫出（標題是第 1 列，最多列 10 個錯）。
  - 和現有版本完全相同的列算「不變」，內容有改的列成為新版本；檔案裡沒有的範例編號不動。
  - `dry_run=true` 只檢查和計數。
- 資料表 `core_examples` 每個版本一列（`UNIQUE (code, version)`，每個範例編號只有一列 `retired_at IS NULL`）。新的一列的版本號是這個範例編號目前最大的版本號加 1（停用的也算），所以停用後再新增會接著編號。
- `usage_logs` 新事件：`core_example_created`、`core_example_updated`、`core_example_retired`、`core_examples_imported { sha256, rows, inserted, updated, unchanged }`。
- 新增、修改、停用和匯入都拿同一把 advisory lock，一次只有一個在寫。
- 前端：後台「CoRe 範例」分頁（`web/src/components/admin/CoreExamplesAdmin.tsx`）可以匯入 CSV（先檢查再匯入）、依範例單元分組瀏覽、行內修改、新增和停用。每個「修改」按鈕的名稱帶範例編號（「修改 A-Q1」）；打開表單時焦點移到範例文字，儲存或取消後回到那個按鈕。

## 「Manna 有個問題想問你」與 CoRe 研究紀錄（issue #286，Migration `0095_core_follow_ups.sql`）

原本「需要協助」的第 3 層（根據老師的內容追問）移出面板：會按「需要協助」的多半是還沒寫的老師，追問卻需要老師已經寫了內容。現在老師寫完一格、離開那一格時，格子下方出現小提示「Manna 有個問題想問你」；點開後 Manna 針對老師剛寫的內容問一個問題，老師可以回答，也可以不理會，不會擋住作答。

### 什麼時候出現

- Manna 開著、這一格狀態是 `filled` 而且有字（「目前沒有想法」或空白都不出現），而且老師這次進到這一格後有改過內容。
- 離開時（textarea `blur`）先存草稿，再請伺服器提供提示；伺服器以這一格最新的一筆修訂（`core_response_revisions`）為準，同一個答案版本只會有一筆提示，重複請求回同一筆。
- 老師又改了這一格，舊的提示就藏起來；離開後依新的答案版本再出一次。已經回答或不用了的提示不再出現。
- 提示失敗不顯示錯誤（只是提示）。點開後 Manna 沒想出問題時，提示留著並顯示原因，可以再按一次。

### API（老師，只能用自己的資料；別人的 → 404）

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| POST | `/api/units/:id/core/follow-ups` | `{ focus_id; question_id }` | `CoreFollowUp`。重要概念不屬於這個單元或已刪除 → 404；題號不對 → 400；這一格不是有字的 `filled` → 409「這一題還沒有內容，寫了之後 Manna 才會問你問題。」。同一個答案版本已經有提示時，回最新那一筆（不論狀態） |
| POST | `/api/core/follow-ups/:id/open` | `{ ai_interaction_id: number \| null }` | `CoreFollowUp`。第一次記 `opened_at`。帶了 `ai_interaction_id` 時，它必須是這位老師 `status = 'shown'` 的 `core_assist` 呼叫，而且有同一格（重要概念、題號）`level = 3` 的 `core_assist_logs`，否則 400「這個問題對不上這一格。」；通過後記下 `ai_interaction_id`，`question` 取該呼叫輸出的文字 |
| PUT | `/api/core/follow-ups/:id` | `{ answer }` | `CoreFollowUp`。去掉前後空白後是空的 → 400；超過 2000 字 → 400；還沒打開 → 409；已經回答過 → 409 |
| POST | `/api/core/follow-ups/:id/dismiss` | – | `CoreFollowUp`。記 `dismissed_at`；已經回答或已經不用了的不變 |

- `CoreFollowUp` = `{ id; unit_id; focus_id; question_id; offered_at; opened_at; question; answer; answered_at; dismissed_at }`（時間是 RFC 3339 字串或 `null`）。
- 前端流程（`web/src/pages/CorePage.tsx`、`web/src/components/core/FollowUpPrompt.tsx`）：點「Manna 有個問題想問你」→ `POST /api/core/assist`（`level: 3`）→ `open`（帶這次呼叫的 `interaction_id`；沒有顯示時帶 `null`，仍記下老師點開了）→ 顯示「Manna 的問題」區塊和「你的回答（可以不回答）」→「送出回答」或「先不用」。提示旁的 ×（「不用了」）和「先不用」都是 `dismiss`。
- 第 3 層的提示詞（`core_assist_l3`）新增一版：說明老師是寫完離開後自己點開的，問題要扣住老師寫過的字句、只問一個、短而容易回答，前後不附建議答案。

### 拿掉「這格內容的來源」

單元想法頁不再顯示「這格內容的來源」選單；老師多半不會去選，自己回想也不準。研究端改從下面的紀錄自動得知每一格看過哪些協助。`content_source` 欄位保留（修訂頁採用或修改 AI 範例時仍會設定）。

### 研究紀錄

- 資料表 `core_follow_ups`：老師、單元、`core_focus_id`、題號、提示當時的答案版本 `core_response_revision_id`、`offered_at`、`opened_at`、`ai_interaction_id`、`question`、`answer`、`answered_at`、`dismissed_at`。
- 研究 view `research.core_cell_events`（授權給 `manna_research`）把一格的紀錄排在一起，每列一個事件：

| `event` | 來源 | `text` |
|---|---|---|
| `answer_saved` | `core_response_revisions` | 那一版答案 |
| `help_layer` | `core_assist_logs`（第 1、2 層，`level`） | 顯示給老師的協助文字 |
| `example_viewed` | `core_example_views`（`example_code`、`example_version`） | 那一版範例文字 |
| `follow_up_offered` | `core_follow_ups.offered_at` | – |
| `follow_up_opened` | `core_follow_ups.opened_at` | Manna 的問題 |
| `follow_up_answered` | `core_follow_ups.answered_at` | 老師的回答 |
| `follow_up_dismissed` | `core_follow_ups.dismissed_at` | – |

  每列另有 `teacher_id, unit_id, unit_title, core_version_id, phase, version_no, core_focus_id, question_id, event_id, at, follow_up_id`，以及 `answer_revision_id`、`answer_version`：事件發生當時（`at` 之前，含同時）這一格最新的答案版本和它是第幾版（依時間排序，從 1 起算），所以每一筆協助、範例和問題都能對到老師當時的答案。
- 匯出 `GET /api/research/teachers/{id}/core-export?format=csv|jsonl&offset=&limit=`（主持人，和學習單匯出相同的權限與分批）：欄位 `teacher_research_id, unit_id, unit_title, core_version_id, phase, version_no, core_focus_id, question_id, event, event_id, at, level, example_code, example_version, follow_up_id, text, answer_revision_id, answer_version, exported_by, exported_at`。CSV 有 BOM、公式字元保護；JSONL 第一行是 `{"export": {…}}`，之後每列一個物件。這一批沒有資料 → 400。回應帶 `x-content-sha256`，還有下一批時帶 `x-next-offset`。
- 每次匯出寫一列 `research_export_logs`：`subject = 'core'`、`subject_teacher_id` 是被匯出的老師、`worksheet_id` 為 `null`（學習單匯出是 `subject = 'worksheet'`）。
- 研究儀表板：老師的「單元 CoRe 協助」分頁上方有「下載 CoRe 紀錄」（CSV／JSONL）。
