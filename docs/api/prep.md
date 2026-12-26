# Phase 2.6：備課對話

以下為**新增**；既有端點只多了一個回應欄位（`WorksheetSummary.prep_session_id`）。Migration `0013_prep_sessions.sql`。

老師帶著這一課的課文（上傳、從教材庫選或貼上；沒有課文時也可以只寫主題），按一個動作（做學習單／規劃教學活動／設計評量／找教學資源），或直接問 AI。每一個請求是對話裡的一**輪**（turn），結果依序顯示；之後可以接著做下一步，或在底部輸入框用一句話修改剛做好的學習單。互動方式參考築學網。做出來的學習單就是一般的學習單：編輯器、檢查、匯出、版型、班級／單元／SOP 全部照舊。

**Phase 2.7 的擴充**（Migration `0015_prep_bloom.sql`，以下各節已併入）：新的輪次 `comprehension`（閱讀理解題）、`tiered`（差異化學習單；#632 起不再建立）、`kit`（教學套件＝課堂活動＋差異化學習單）；對話的**出題選項** `options`（帶進對話做的每一份學習單）；活動規劃的每一步標上 Bloom 層次（`prep_activity` 第 2 版）；教學套件下載成一份 DOCX；`next` 原為下一步的建議，#632 起一律是 `[]`。

**課堂活動的學習目標分成內容目標與語言目標、中英文並陳**（Migration `0019_prep_activity_goals.sql`，以下各節已併入）：`prep_activity` 第 3 版依 SIOP 分成內容目標（`content`）與語言目標（`language`），各 1–3 個，每個目標有中文（`zh`，給教師）與英文（`en`，給學生）；`ActivityPlan.goals` 每一項多了 `kind`、`zh`、`en`，取代 `text`。已存的舊規劃不改寫：它們的目標仍是 `{ text, curriculum_codes }`，照舊顯示成一張清單。

**課堂活動依 SIOP 設計規則**（Migration `0023_prep_activity_siop.sql`，以下各節已併入；規則見 `docs/SIOP_DESIGN_RULES.md` 第一、六節）：`prep_activity` 第 4 版。目標各 1–2 個（R1），先寫內容目標、再由它推出語言目標；語言目標以學習策略優先（R2），每個都寫出它支持哪個內容目標與「學生要用［語言目標］，才能［內容目標］」的關係，說不出關係或用 learn／know／understand 這類動詞的目標不採用；教師給的內容目標、語言目標一字不改。`ActivityPlan` 多了關鍵字彙、教材與教具、高層次問題、背景連結（A1）、複習、評量，每一步多了分組與分工（A2）、語言技能（A3）、教師巡視與鷹架（A6）。舊規劃（第 1–3 版）沒有這些欄位，照舊顯示。

**SIOP 自我檢核**（Migration `0024_siop_selfcheck.sql`，見下面「SIOP 自我檢核」一節）：`/create` 的產出做好後自動檢核，`PrepTurn` 多了 `siop_check`，新增 `GET`／`POST /api/prep-sessions/:id/turns/:turn_id/siop-check`。

## 資料

- `prep_sessions`：`id`、`teacher_id`（只有擁有者能存取，其他人的 id 回 404）、`title`（≤200；預設為教材標題，沒有教材時為主題，再沒有就是第一個請求的前 40 字）、`material_id`（教材庫教材；教材刪除時變成 null）、`topic`（≤200，沒有教材時用）、`class_id`、`template_id`（刪除時都變成 null）、`options`（JSONB，出題選項，預設 `{}`）、`created_at`、`updated_at`。
- `prep_turns`：`id`、`session_id`（刪除對話時一起刪除）、`seq`（對話內從 1 起編號）、`kind`、`request`（≤2000：老師打的字，或按鈕的名稱）、`status`（`running`｜`done`｜`failed`）、`error`（失敗原因，中文）、`worksheet_id`（這一輪做出的學習單）、`result`（JSONB）、`interaction_id`（產生結果的 `ai_interactions`）、`created_at`、`finished_at`（佇列開啟時，學習單一產生完就記下，不必等老師打開對話，#638）。同一個對話同時只會有一輪在跑（部分唯一索引）。
- **刪除備課＝整份隱藏**（migration 0033）：對話和在對話裡做的每一份學習單在同一個交易裡標成已刪除（`prep_sessions.deleted_at`、`worksheets.deleted_at`），教師從此看不到（都回 404、不在任何清單裡），資料連同所有輪次保留給研究紀錄。教師附上的圖片（`prep_images`）仍真的刪掉：先刪儲存空間裡的檔案（失敗就整個不刪並告訴教師），再刪它們的列。學習單保存的預覽圖也刪掉。記 `prep_session_deleted`。0033 以前刪掉的對話是真的刪除，它們的學習單留在 /worksheets（`prep_session_id` 為 null）。
- `worksheets` 新增 `prep_session_id`（做出這份學習單的對話）。`worksheet_versions.cause` 新增 `revise`。
- `prompt_versions` 新增 `prep_activity`（第 1、2、3、4 版）、`prep_ask`、`prep_revise`、`siop_selfcheck`。`scaffolds` 新增 `SC-PREP-ACTIVITY`（第 4 版的 prompt 起用 scaffold 第 2 版）、`SC-PREP-ASK`、`SC-PREP-REVISE`、`SC-SIOP-SELFCHECK`。
- `siop_checks`：每一輪的 SIOP 自我檢核，每檢核一次一列（見「SIOP 自我檢核」）；刪除對話時一起刪除。
- `prep_turns.kind` 多了 `comprehension`、`tiered`、`kit`（`0015_prep_bloom.sql`）。
- `prep_turns.kind` 多了 `vocabulary`（`0123_vocabulary_sheet.sql`）。
- `prep_turns.kind` 多了 `pattern`（`0124_pattern_sheet.sql`）。
- 每次模型呼叫一列 `ai_interactions`（`module` = prompt key）；輸入快照裡的教材（以及由教材衍生的學習單內容、先前的對話摘要）只記字數與雜湊。檢索記在 `retrieval_logs`（查詢文字含教材時同樣只記字數與雜湊）。

## 型別

```ts
type PrepKind = "worksheet" | "assessment" | "activity" | "resources" | "ask" | "revise"
              | "comprehension" | "tiered" | "kit" | "vocabulary" | "pattern";
interface PrepSessionOptions {     // 出題選項；沒有設定的鍵不會出現（都沒設定時是 {}）
  bloom?: Bloom[];                 // 依 Bloom 順序、去重；沒有＝六個層次
  question_count?: number;         // 3–30；沒有＝該產出的預設（閱讀理解題 8、差異化學習單 6）。完整學習單：逐段任務的核心題正好這麼多（#288），沒有＝依時間或段落
  bloom_counts?: Partial<Record<Bloom, number>>;   // 各 0–12、合計 3–30；有值時取代 bloom 與 question_count
  answer_formats?: string[];       // 固定標籤（作答方式），依標籤順序；沒有＝每個層次適合的
  content_objective?: string;      // 內容目標（≤300，一行一項）；舊資料的 objective 讀成這一欄（見「SIOP 目標」）
  language_objective?: string;     // 語言目標（≤300，一行一項）
  paragraph_ids?: string[];        // 只選要用的段落（教材庫那份的段落 id）；沒有＝全部（見「長教材」）
  pictures?: WsPictureAsk[];       // 「需要配圖」：帶進對話做的每一份學習單的 settings.pictures（規則與 400 見 worksheets.md）
  words?: string[];                // 單字學習單要教的字（1–12；規則見 worksheets.md「單字學習單」）
  word_extras?: ("synonyms" | "sorting" | "mind_map" | "relation_map")[];   // 單字學習單的加選活動（舊的 "concept_map" 讀成 "mind_map"）
  pattern?: WsPatternAsk;          // 句型學習單的句型與規則（見 worksheets.md「句型學習單」）
  real_examples?: RealExample[];   // 勾選的例句（送 source、material_id 或 key、text、word、note；見 worksheets.md「例句」）
}
interface PrepSessionSummary {
  id: number; title: string;
  material: { id: number; title: string } | null; topic: string | null;
  class: { id: number; name: string } | null;
  template: { id: number; title: string } | null;
  turn_count: number; last_kind: PrepKind | null; updated_at: string; created_at: string;
  kinds: PrepKind[];                                              // 這段備課有過的每一種步驟（各一次）：我的備課把它歸到每一個對應的篩選
  preview_worksheet: { id: number; version_no: number } | null;   // 卡片預覽：見「我的備課：卡片預覽」
  sheets: { id: number; seq: number; kind: PrepKind }[];          // 這段對話做過、還在的學習單，依輪次順序（seq）；分享選單用它挑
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
  compared: boolean;               // 模型盲測 (#615)：這一輪用了比較中的模型（docs/api/worksheets.md「模型盲測」）
  rateable: boolean;               // 滿意度調查 (#616)：可以評分（用了比較中的模型、done、是做出結果的種類）
  rating?: Rating;                 // 滿意度調查 (#616)：有評分紀錄（出現過、評過或略過）才有這一欄
}
interface PrepSession extends PrepSessionSummary {
  turns: PrepTurn[];               // 依 seq
  running: boolean;
  next: PrepKind[];                // #632 起一律是 []
  options: PrepSessionOptions;     // 只在 PrepSession（列表的 PrepSessionSummary 沒有）
  material_paragraphs: number | null;  // 教材有幾段（沒有教材是 null）
  material_selected: number | null;    // 選的段落還在教材裡的有幾段；全部都用是 null
  material_exam: MaterialExam | null;  // 教材是平台考卷時：選的大題與相關檔案（knowledge.md「試卷：大題與相關檔案」）
  comparing: boolean;              // 模型盲測 (#615)：新的輪次會用比較中的模型（頁面顯示一行說明；不含模型名稱）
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
| POST | `/api/prep-sessions/:id/turns/:turn_id/rating/shown` | `{}` | 200 `Rating`：評分第一次出現時記一筆（見「滿意度調查」） |
| PUT | `/api/prep-sessions/:id/turns/:turn_id/rating` | `{score, reasons?, comment?}` | 200 `Rating`：存分數、原因與留言 |
| POST | `/api/prep-sessions/:id/turns/:turn_id/rating/skip` | `{}` | 200 `Rating`：這次不評 |

**建立對話**

- `kind` 不可以是 `ask` 或 `revise`（400「…請用 kind = chat」）。`request` 選填（≤2000）；沒有時記成按鈕名稱（做學習單、設計評量、規劃教學活動、找教學資源）。
- 教材：`material_id` 必須是自己教材庫裡、已擷取到文字的教材（不是自己的 → 400「找不到這份教材。」；讀不到文字 → 400「這份檔案讀不到文字（可能是掃描檔）…」）。`material`（貼上的文字）先存進教材庫（和建立學習單時一樣），再當作 `material_id`；兩者都給時以 `material_id` 為準。
- `class_id` 不是自己的 → 404；`template_id` 必須是自己的、`ready` 的版型 → 否則 400。
- `unit_id`（「這是哪個單元的？」，選填）：自己的單元，否則 404「找不到這個單元。」。對話裡做的學習單會讀這個單元的單元想法（見「產生學習單時讀單元想法」）。
- **需要什麼（400，訊息為中文）**：`worksheet`、`assessment`、`comprehension`、`vocabulary`、`pattern`、`kit`、`activity` 需要教材；`pattern` 另需要 `options.pattern`（400「請先填這次要教的句型。」「請先確認句型的形式、意思和用法。」）；`vocabulary` 另需要 `options.words`（400「請先填這次要教的字。」）；`resources` 需要教材或 `topic`；`chat` 需要 `request`、不需要教材（首頁只打字、沒有選工具也沒有附文章時就是 `chat`）。
- **出題選項 `options`**：用學習單設定的同一套規則檢查（400，訊息同「Phase 2.7」的驗證：「題數需為 3 到 30 題；也可以不填。」「每個 Bloom 層次的題數需為 0 到 12 題，合計 3 到 30 題。」「學習目標最多 300 字。」、作答方式不是固定標籤、Bloom id 不在表內），任何一個不合格就整個請求 400，什麼都不建立。各鍵可以省略或送 `null`（＝沒有設定）；`objective` 空字串＝沒有。存起來的是整理過的值（層次依 Bloom 順序、作答方式依標籤順序），`PrepSession.options` 原樣回傳。
- PATCH 的 `options` **整份取代**（`null` 或 `{}` 清空）；沒給 `options` 就不變。之後的輪次才會用到。

**新增一輪**

- 沒有 `kind`（底部輸入框）→ `chat`（有學習單時改最新的一份，否則只回答；舊回答下的追問晶片也送 `chat`）。`chat` 需要 `request`；其他 kind 沒有 `request` 時記成按鈕名稱。需要什麼的規則同上，用的是對話目前的教材、主題、班級與版型。
- 409：另一輪還在跑（「Manna 還在處理上一個請求…」）。`ask`、`revise` 一律 400。

**背景與輪詢**：每一輪都在背景執行，前端在有輪次 `running` 時每 2 秒 `GET /api/prep-sessions/:id`。伺服器重啟會中斷工作：`running` 超過 `8 × AI_TIMEOUT_SECS + 60` 秒的輪次，下次讀取時改成 `failed`（「這次處理中斷了…請按「再試一次」」）。失敗的輪次可以用同樣的 `kind` 與 `request` 再送一次。

## 各種輪次

### `worksheet`（做學習單）

用建立學習單的同一段程式（`material_id` = 對話的教材，`class_id`、`template_id` = 對話的設定）建立學習單，再開始產生（等同 `POST /api/worksheets/:id/generate`）。`worksheet_id` 立刻有值；學習單產生中這一輪是 `running`，工作結束就是 `done`（即使某個區塊失敗：區塊的 `message` 會說明），只有建立或開始失敗時是 `failed`（例如這份教材沒有文字）。對話裡已有 `done` 的 `activity`、而且沒有用版型時，那份規劃的引起動機想法（`標題：想法`，有選項時是每個選項）放進學習單的 `brief.warmup`。

**對話做的每一份學習單**（`worksheet`、`assessment`、`comprehension`、`kit`）都帶入：

- 出題選項：`settings` 的 `bloom`、`question_count`、`bloom_counts`、`answer_formats`、`objective`（等同 `POST /api/worksheets { settings }` 的部分設定；沒有設定的鍵維持預設）。`assessment` 的作答方式固定，不套用 `answer_formats`。
- 「教師的要求」`request`：這一輪老師打的字；這一輪只是按鈕（`request` 是按鈕名稱）時，用對話**第一輪**的 `request`。按鈕或工具的名稱（做學習單、設計評量、規劃教學活動、找教學資源、直接問 AI、修改學習單、閱讀理解題、差異化學習單（與舊名分層練習）、課堂活動、教學套件、學習單、完整學習單）不算要求，學習單的 `request` 是 `""`。

### `comprehension`（閱讀理解題）

和 `worksheet` 一樣（學習單立刻建立、產生中 `running`、結束 `done`），但學習單的 `settings.output` 是 `comprehension`，依 Bloom 層次產生（見 [worksheets.md](worksheets.md)「Phase 2.7」）；**不用對話的版型**（版型只做完整學習單），也沒有暖身。標題是學習單預設的標題。

### `vocabulary`（單字學習單）

和 `worksheet` 一樣（學習單立刻建立、產生中 `running`、結束 `done`），但 `settings.output` 是 `vocabulary`，帶入 `options.words` 與 `options.word_extras`，不用版型、沒有暖身（見 [worksheets.md](worksheets.md)「單字學習單」）。`words` 只帶給這種輪次，同一個對話做閱讀學習單時不受影響。可以評分，也有 SIOP 自我檢核。

### `pattern`（句型學習單）

和 `worksheet` 一樣（學習單立刻建立、產生中 `running`、結束 `done`），但 `settings.output` 是 `pattern`，帶入 `options.pattern`，不用版型、沒有暖身（見 [worksheets.md](worksheets.md)「句型學習單」）。`pattern` 只帶給這種輪次。可以評分，也有 SIOP 自我檢核。

### `tiered`（不再建立）

差異化學習單改在做好的學習單上做（`POST /api/worksheets/:id/differentiate`，見 [worksheets.md](worksheets.md)）。建立對話或輪次時給 `kind: "tiered"` → 400「差異化學習單改成在做好的學習單上按「差異化學習單」：先做一份一般版。」改版前的 `tiered` 輪次照舊打開與顯示。

### `assessment`（設計評量）

和 `worksheet` 一樣，但：標題「評量：<教材標題>」，不用版型，`settings` 固定為 `student_tasks` = 理解內容、字彙練習、文法／句型練習，`answer_formats` = 選擇題、是非題、填空題、配對題、簡答題，`generation` = 顯示學習目標（沒有暖身），`levels` = 一般版。

### `activity`（規劃教學活動）

一次呼叫（`prep_activity` 第 4 版，`max_tokens` 8000）。輸入：加了段落標記（見下面的「建議腳本」，全部段落，不設上限；有「只選要用的段落」時只有選的）的教材、班級特性、以教材做混合檢索得到的前 8 個課綱條目（和 SOP 學習目標相同的檢索）、教師的目標與教師的要求（規則同上面的學習單，變數 `{{teacher_request}}`）。沒有時都是「（沒有）」。

**班級特性**（#635，Migration `0119_class_traits.sql` 加一版 `prep_activity`）：班級特性照 worksheets.md「班級特性」的寫法送進 prompt；規則改成「特性是學生的起點」，最後的步驟要讓學生口頭分享。輸出多 `design_reason`（≤80，一句，寫給老師），存在 `result.design_reason`：班級特性空白時一律清掉（不出現在 JSON）；有特性而模型沒寫、最後兩個步驟的 `skills` 都沒有「說」、或步驟寫了「不要求公開發表」「無聲」等拿掉口說的安排時重試一次（規劃本身仍可用）。卡片、DOCX（含教學套件）與「複製全部」印「設計理由：…」；逐部分修改保留它。

**依學習單規劃**（#351，`prep_activity` 第 7 版，Migration `0100_activity_from_worksheet.sql`）：`POST /api/prep-sessions/:id/turns { kind: "activity", request, worksheet_id }`。`worksheet_id` 必須是這個老師在這個對話裡、沒有刪除的學習單（對話做的，或對話是為它開的），否則 404；那份學習單正在產生時 409（「Manna 正在產生這份學習單，好了之後再做課堂活動。」）。有 `worksheet_id` 時對話不需要有教材：規劃用那份學習單的教材；對話的選項沒有教師目標時，改用學習單設定裡的內容目標與語言目標。模型另外讀到 `{{worksheet_outline}}`（提示詞沒有這個變數時附在訊息最後，標題「這節課要搭配的學習單」）：學習單標題、學習目標，以及每一區印出的字母、種類、標題、作答指示、題目（不含答案）、鷹架、有句型框架的題號與 Key Vocabulary（`prep::activity_outline`）。紀錄裡這段只留長度與雜湊，`input_snapshot.prep.worksheet_id` 記下是哪一份。第 7 版要求教學流程用字母把學習單每一區排進步驟、學習目標與關鍵字彙跟學習單一致、「教材與教具」寫這份學習單而不是另外描述一份。學習單在這一輪執行前被刪除 → `failed`（「要搭配的學習單已經刪除了。」）。

**建議腳本**（#702，Migration `0137_script_lines.sql` 加一版 `prep_activity`；規劃和「問 Manna」都適用）：
- 教材的段落標記改用 `Material::marked_for_class`：學生數得到的段落寫 `[第 n 段]`，數不到的（考卷、只用教材的一部分、前面有標題或圖說；和句型學習單印「Paragraph n」同一個判斷 `Material::countable_no`）寫 `[段落]`。腳本因此不會叫學生找「paragraph 41」，改說學習單的哪一區或那一段的內容。
- `{{worksheet_outline}}` 的每一區多寫學習單上印的名稱（`【A 區，學習單上印 Part A】`）；句型學習單的規則區附上印出的規則和對錯例句，腳本問句型時照它問。
- Manna 寫的腳本由程式改兩種錯（`prep::plan::script`）：兩個以上的編號用複數（`Paragraph 1 and 2` → `Paragraphs 1 and 2`），`Open your worksheet to Part A` → `Look at Part A on your worksheet`。老師自己寫的、「問 Manna」時沒有改到的行不動；以前做好的課堂活動照舊。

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

一次做兩件事：**課堂活動**（和 `activity` 相同的呼叫，結果在 `result`）與**差異化學習單**（`settings.output = "tiered"` 的學習單，在 `worksheet`：先出一般版，再做基礎版與進階版）。學習單在請求當下建立並開始產生（`worksheet_id` 立刻有值），活動規劃同時在背景進行。

- 兩者都結束前這一輪是 `running`。活動規劃一做好，`result` 就有值（輪詢時可以先顯示）；`error` 只在這一輪結束後才出現。
- 兩者都成功 → `done`。任何一個失敗 → `failed`，成功的那一部分保留可見（`result` 或 `worksheet`）。`error`：「教學套件的課堂活動沒有完成：…」「教學套件的差異化學習單沒有完成：…」，兩個都失敗時「教學套件沒有完成。課堂活動：…差異化學習單：…」。差異化學習單失敗是指：建立或開始失敗（例如這份教材沒有文字），或產生結束時一題都沒有。
- 下一步建議裡 `kit` 做完不代表 `activity` 做完（反之亦然）。

**下載**：`GET /api/prep-sessions/:id/turns/:turn_id/kit?format=docx`（`format` 省略也是 DOCX；其他值 → 400「format 需為 docx。」）。一份 DOCX，每部分從新的一頁開始：

1. **教學流程**：規劃的標題、學習目標（分成「內容目標」「語言目標」兩組，各自編號；每個目標是中文一行、附課綱代碼，英文斜體在下一行；語言目標前面標類別「〔學習策略〕」，下一行是「支持內容目標 1：學生要用……，才能……」；教師給的目標標「（教師提供）」；舊規劃照舊是一張中文清單）、關鍵字彙、教材與教具、高層次問題、背景連結、每一步（階段｜標題（分鐘）、`分組：小組｜語言技能：說、讀`、`Bloom：理解、應用`、教學思路、分工、教師巡視、鷹架、引起動機的選項、課堂用語、卡住了怎麼辦）、複習與評量、對應的課綱條目。舊規劃沒有的部分不印。
2. **學生版（A 版）**、**學生版（B 版）**、**學生版（C 版）**（學習單的每個版本；學生頁面不印程度名稱，見「差異化學習單」）：和 `GET /api/worksheets/:id/export?audience=student` 印的一樣（各版本自己的支持，沒有 Bloom 標記）。
3. **教師版**：差異化學習單是每個版本一份教師版（「教師版（基礎版＝A 版）」…），附各版本的題目、答案（改版前的學習單另有評分說明）、依據、Bloom 標記與分層說明；改版前的分層練習照舊：所有版本的題目各一次、依序編號，附答案、依據與 Bloom 標記（〔Bloom：分析 Analyze〕）與區塊的 Bloom 摘要，另印版本與層次的對應（「基礎版：記憶＋理解＋應用（附提示）；…」）。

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
  undo_blocked?: boolean;          // 之後又改過、不能整輪復原時為 true
  tool_calls: number;
}
```
- 進度：`PrepTurn.progress` 每次工具呼叫一步（「讀 C 區」「修改 C 區」「重畫 C 區的圖」…）。
- `POST /api/prep-sessions/:id/turns/:turn_id/undo`：整輪復原，寫成一個新版本（`cause = "undo"`），回傳更新後的 `PrepTurn`。404 別人的對話；409（`{ error: { message } }`）沒有可復原的修改、或被改的區塊之後又改過。圖不復原。
- 模型：OpenAI 與國網中心（`openai_compatible`）都可以。國網中心走 chat completions：工具階段不帶 `response_format`，模型不再呼叫工具後再送一次沒有工具、帶嚴格 `response_format` 的呼叫要回答（它寫的文字已經是那組 JSON 時就省掉）。示範用的 Anthropic 仍不支援，chat 輪次 `failed`，「這個功能需要 OpenAI 或國網中心的模型。請 PI 在後台切換文字模型。」。
- 紀錄：`ai_interactions`（`module = prep_chat`，每次模型呼叫一列；`input_snapshot.request.api` 是 `"responses"`（OpenAI，另記實際送出的 `reasoning_effort`）或 `"chat_completions"`（國網中心，記 `{api, thinking, max_tokens, sent_max_tokens, tools_sent, tool_choice, parallel_tool_calls, answer_format}`）；`usage.cached_tokens`、`usage.reasoning_tokens`）；`usage_logs`：`prep_chat_tool`、`prep_chat_turn`（另有 `claimed_without_change`）、`prep_chat_undo`。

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

## 滿意度調查（#616，Migration `0115_prep_turn_ratings.sql`）

模型盲測（#615）進行時，用比較中的模型做出來的結果後面多一列「這次的結果你滿意嗎？」1–5 分（`web/src/components/prep/RatingBar.tsx`）。程式在 `api/src/prep/rating.rs`。

- **哪些輪次**：`rateable` = 這一輪用了比較中的模型（`blind_model_id` 不是 null）、`done`、是 `worksheet`／`assessment`／`comprehension`／`vocabulary`／`pattern`／`tiered`／`activity`／`kit`。對話、找資源、不列入比較（`blind_excluded`）的輪次不問。
- **`Rating`**：`{ score: number | null, reasons: string[], comment: string | null, skipped: boolean, worksheet_version_no: number | null }`。`skipped` = 略過而且沒有分數。不含模型名稱或編號。
- **原因代碼**（依這個順序存、去重）：`difficulty`（太難或太簡單）、`wrong_content`（內容有錯）、`off_text`（和課文無關）、`not_as_asked`（沒照我的要求）、`format`（格式不好）、`too_slow`（等太久）。
- `POST …/rating/shown`：沒有紀錄時新增一筆（`shown_at`，算回答率用），有了就不動。
- `PUT …/rating`：存分數、原因、留言（去掉頭尾空白，空的存 null，最多 500 字）與學習單當時最新的版本號 `worksheet_version_no`（看老師是改過才評，還是一做好就評；課堂活動是 null）。第一次存的時間是 `rated_at`；之前略過的會清掉略過。400：分數不是 1–5（「分數要是 1 到 5。」）、不認得的原因（「不認得的原因：…」）、留言超過 500 字（「留言最多 500 字。」）、多出的欄位。
- `POST …/rating/skip`：記下略過（已經有分數的保留分數）。頁面收成一行「已略過評分。」，按「我要評分」可以再評。
- 三個端點：對話或輪次不是這位老師的 → 404；這一輪不能評分 → 409「這個結果不需要評分。」。
- `usage_logs`：每次 PUT 與 skip 記 `prep_turn_rated` `{ session_id, turn_id, score, reasons, commented, skipped }`（不記留言內容、不記模型）。
- 頁面：按一個分數就存（連同目前的原因與留言）；原因按一下就存；留言按「儲存留言」存。存失敗時選的都留著，顯示「沒有存到，請再按一次。」。五個分數是一組 `radiogroup`，左右方向鍵在分數之間移動。

## SIOP 自我檢核

規則見 `docs/SIOP_DESIGN_RULES.md` 第八節。`/create` 的產出做好後，Manna 依 SIOP 觀察量表檢核**產出上看得到的項目**，每項「符合／部分符合／未見」加一句理由，**不產生總分**；結果是給教師參考的建議。

**哪些產出**：`worksheet`（完整學習單、照我的學習單做）、`comprehension`、`vocabulary`、`pattern`、`tiered`、`activity`、`kit` 的輪次。輪次變成 `done` 的同一個交易裡開一筆檢核（`running`），在背景跑；所以 `PrepTurn` 一變成 `done` 就帶著 `siop_check`。`failed` 的輪次不檢核。教學套件是一筆檢核，看活動規劃加分層學習單。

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

# 從學習單開啟備課對話

凡是做出學習單的，都能用右邊的對話請 Manna 修改。逐步設計（`/lessons/:id` 的「做學習單」）、初稿檢核「轉入學習單」、自己建立或社群改編的學習單本來沒有備課對話（`worksheets.prep_session_id` 是 `null`）；開啟這些學習單的舊網址時會自動建立對話並轉址。逐步設計的七步驟工作區與初稿檢核頁本身不加對話。

- `POST /api/worksheets/:id/prep-session`（`{}`）：
  - 第一次 → 201 `{ session_id, created: true }`：建立對話（沒有輪次），學習單的 `prep_session_id` 設成它，對話記下 `source_worksheet_id`。對話的標題、教材（學習單的教材庫來源，老師還讀得到時）、班級（還是自己的時）從學習單帶入。
  - 之後 → 200 `{ session_id, created: false }`，同一個對話。同時開兩個分頁也只會有一個（鎖住學習單那一列；`prep_sessions (source_worksheet_id)` 對未刪除的對話有唯一索引）。在對話裡做的學習單回傳那個對話。
  - 別人的學習單、已刪除的學習單 → 404。
- 首次開啟沿用學習單的更新時間，在「我的備課」由同一位置的對話列代表它。對話更新或修改其中的學習單後，排序取兩者較新的時間。
- `PrepSession.source_worksheet`：`{ id, title, version_no, running, entry }`（`entry` 是學習單怎麼來的：`lesson`＝逐步設計、`draft_review`＝初稿檢核、`direct`、`community_remix`、`community_compose`…）；學習單刪掉了是 `null`。`PrepSessionSummary.source_worksheet_id`（對話自己做學習單的是 `null`）。還沒有輪次做出學習單時，旁邊的窗格顯示這份；`chat` 沒有 `worksheet_id` 時改這份（輪次做出別的學習單後改最新的，選單第一項是「原本的學習單」）。卡片的預覽圖在沒有輪次的學習單時也用它。
- 刪除對話照舊連同學習單一起刪除（「我的備課」裡那一列代表兩者）。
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

- 初稿檢核的詳情（`GET /api/draft-reviews/:id`）多一欄 `material_exam: MaterialExam | null`：課文來自平台考卷時（`knowledge.md`「試卷：大題與相關檔案」）。
- `WorksheetState`（`GET /api/worksheets/:id` 等，只有學習單的老師讀得到）多一欄 `draft_review: { review_id, version_no, title } | null`：這份是初稿檢核「轉入學習單」做的，且那份初稿檢核還在、還是這位老師的；否則 `null`。`version_no` 是轉入的那一版：初稿該版的區塊 A、B、… 就是學習單的區塊 `b1`、`b2`、…（轉入時的對應；之後學習單區塊增減，對應以區塊 id 為準，id 不在了就沒有連結）。
- 轉入時讀出題目（`worksheet::from_text`，不呼叫模型），讓轉出的學習單可以做「差異化學習單」。初稿第 k 區轉成區塊 `b{k}`；一區裡有好幾個部分（貼上的文字只在空行分區）時再切開，第一塊保留 `b{k}`，後面是 `b{k}-2`、`b{k}-3`…。題目的 id 是 `b2-q1`、`b2-2-q1`…，`origin: "teacher"`、`levels` 同內容的 `levels`，沒有參考答案和 Bloom 層次。原則是保守：不清楚是不是題目的字都留在作答指示，老師寫的字不會少（只拿掉題號、選項字母和空的作答線，學習單會自己印）。
  - **切部分**：第一行之後用文字或編號開大題的行（「第二部分」、`Part B`、`Task 2`、`Warm-up`…，同分區塊的規則；Step／Stage／Round／Station 是步驟，不算）開新的部分，只有標題的部分併到下一部分。題號從 1 重新數起也開新部分，前一行若不是選項、題號行、作答線或問句，就當它的標題。切了會超過 60 區、或整區讀不出題目時不切、也不取題目。
  - **步驟**：題號行都以動詞開頭、至少一個是操作動詞（Read、Underline、Circle、Share…、讀、圈…；Find、Choose 不算），又沒有問號、空格或選項時是步驟，留在作答指示。
  - **題號**：行首的 `1.` `1．` `1、` `1)` `(1)` `（1）` `Q1.` `Q1:`（全形數字也算），前面可以有考卷的作答空格（`(   ) 1.`、`____ 1.`）；同一區裡同一種寫法、每次加一，第一個號碼不限。`3.5 million`、年份不是題號。圈號（①❶⑴…）要至少兩個連號。第一題前面的字是作答指示；題目後面不是新題、也不是選項的行接在那一題後面（用空格接，Word 檔不分行）。
  - **作答方式**：`(A)` `（A）` `A.` `A)` 或小寫 `(a)` `a.` `a)` 從 A（a）起照順序、至少兩個（一行一個、一行多個、接在題目同一行都算；沒有字母的行，若下一個字母還在後面或它以小寫開頭，接在前一個選項）→ 選擇題，選項不含字母；作答指示或題目明寫 `True or False`、`T/F`、`T or F`、是非題 → 是非題（選項 `True`／`False`）；句子裡有空格（`___`、`＿＿`）→ 填空題（只有底線的行、問號後的底線是作答空間，拿掉、不算）；其他是簡答題。
  - **沒有題號的區**：標題行之後的字在 300 字以內、沒有表格，而且有問號、句中空格，或以明確的寫作／口說動詞開頭（Write、Explain…、請寫、請說明…）時，整段是一題。標題後超過 3 行（作答線不算），或有兩行以說話者開頭（`A:`、`Tom:`、「甲：」）的對話不算；`Read the story.` 也不是。
  - **不切的區**：只有標題、學習目標、字彙表、閱讀短文；題號行本身是表格列，或第一題之後還有表格列（接成一行會混在一起）。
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
- 首頁用的函式（`api/src/unit_core/revision.rs`）：`growth_for_teacher(db, teacher_id) -> AppResult<Option<Growth>>`（老師未刪除單元中最近完成的一次修訂；標題空白時退回題目文字；`link` 只在有勾選時有值）與 `revised_units(db, teacher_id) -> HashMap<unit_id, 最近完成時間>`（首頁「修訂單元想法」步驟用它）。`Growth`：`{ unit_id, unit_title, version_id, completed_at, headline, headline_written, question_id, prompt, before, after: Segment[], link: { run_id, event_id, run_date } \| null, other_changes }`（`other_changes` 是其他有改動的格數；「格」是學習重點 × 題號，所以 `core_revision_completed` 的 `changed_questions` 也是格數）。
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
- 回應 `{ items: [{ kind, id, title, snippet?, worksheet?, url, updated_at }] }`，`kind` ∈ `unit | worksheet | prep_session | material | template`。排序：分數高的先，同分新的先（單元用建立時間，其他用 `updated_at`）。`url` 是前端頁面路徑：`/units/:id`、`/worksheets/:id`、`/prep/:id`、`/templates/:id`；教材是 `/materials?open=:id`（我的教材頁會直接開啟那份教材的檢視，已經在教材頁上也一樣；讀到後只把 `open` 從網址拿掉，重新整理不會再開，同一份也能再從搜尋開一次）。
- 學習單的結果多一個 `worksheet`（issue #546，同名的學習單才分得出來）：`{ output, version_no, prep? }`。`output` 是 `worksheet | comprehension | tiered | vocabulary | pattern`（`settings.output`，沒有時是 `worksheet`）；`version_no` 是最新的版本號（還沒有版本時 `null`）；`prep` 是它所屬、沒刪除的備課對話 `{ session_id, title, seq }`：由對話的某一則產生時 `seq` 是那一則的編號（第 N 則），是在對話裡打開的學習單（`prep_sessions.source_worksheet_id`）時 `seq` 是 `null`；都不是就沒有 `prep`。其他種類的結果沒有 `worksheet`。
- 實作在 `api/src/global_search.rs`（路由 `routes/me_tags.rs` 只做 HTTP）；標籤在 `api/src/teacher_tags.rs`。

### 前端

- `web/src/components/shell/SearchPalette.tsx`：左欄的搜尋入口（「搜尋」＋「⌘K」，非 Apple 平台寫「Ctrl K」；`compact` 只顯示圖示）與全域快捷鍵（⌘K／Ctrl+K，在輸入框裡也有效）。開出命令面板對話框：輸入後稍停（250 ms）才送出，結果依 單元／學習單／備課／教材／範本 分組（學習單的標題下多一行，例如「差異化學習單・第 3 版・備課「…」第 4 則」，`searchSubtitle`），↑↓ 移動、Enter 開啟、Esc 關閉，另有「輸入關鍵字」、「搜尋中」、「找不到」與錯誤狀態。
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
