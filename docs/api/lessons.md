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

### 教師（Bearer 登入權杖；只能存取自己課例的課堂紀錄，其他人的回 404）

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/runs` | – | `LessonRun[]`（進行中的在前，其餘依開始時間新到舊；最多 100 筆） |
| GET | `/api/lessons/:id/runs` | – | `LessonRun[]`（該課例的所有課堂紀錄，新到舊） |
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

# Phase 1.4：班級與備課庫

以下為**新增或變更**；未提到的端點維持原樣。Migration `0006_classes.sql`。

## 模型

```
教師 ─┬─ 備課庫：單元設計（單元 ＋ 單元前 CoRe ＋ 課例與教案）   一份設計，可給多個班級用
      └─ 班級（高一 3 班、高一 7 班…）
            └─ 取用（class_units）：班級 ↔ 單元，多對多、班級內有順序、可附「這班的備註」
                  └─ 課堂紀錄（lesson_runs.class_id）：同一個課例在 A 班、B 班各有各的紀錄、書籤與補寫
```

- **備課庫**是教師自己已經準備好的範本集合。單元設計只有一份：在 A 班修改教案，B 班看到的是同一份（不做各班分支；各班差異先用「這班的備註」記下）。
- **班級**只有名稱、年級、學校類型、課程名稱、班級特性、學年度與學期。**不存任何學生資料。** 班級只封存、不刪除。
- **取用**：班級從備課庫取用單元。從班級移除單元是軟移除（`class_units.removed_at`），單元設計留在備課庫、在該班上過的紀錄也保留；重新加入會新增一筆取用紀錄。
- **課堂紀錄屬於班級**：`lesson_runs.class_id`。同一個課例、同一個班級同時只能有一節進行中的課；不同班級可以同時進行。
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
interface LessonRun { /* 原欄位… */ class_id: number | null; class_name: string | null; }   // null＝沒有班級的課堂紀錄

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
| POST | `/api/classes/:id/archive` | – | `SchoolClass`。封存：不出現在清單與單元的 `classes`，資料與課堂紀錄都保留；重送不改變第一次的封存時間。**沒有刪除班級的端點** |
| POST | `/api/classes/:id/unarchive` | – | `SchoolClass` |
| PUT | `/api/classes/order` | `{ class_ids: number[] }` | `SchoolClass[]`（未封存）。列出的班級依序排在最前，沒列出的維持原相對順序排在後面 |
| POST | `/api/classes/:id/units` | `{ unit_id: number; note?: string }` | `ClassDetail`。「從備課庫加入單元」：排在班級最後。已取用則不重複新增（有帶 `note` 時更新備註）。班級已封存 → 409 |
| PUT | `/api/classes/:id/units/:unit_id` | `{ note: string }`（500 字內） | `ClassDetail`。這班的備註，例：「這班用基礎版」。未取用 → 404 |
| DELETE | `/api/classes/:id/units/:unit_id` | – | `ClassDetail`。從這個班級移除（軟移除）；單元留在備課庫，這班上過的紀錄保留。未取用時不做事 |
| PUT | `/api/classes/:id/units/order` | `{ unit_ids: number[] }` | `ClassDetail`。同班級排序規則；含未取用的單元 → 404 |
| GET | `/api/units` | – | `Unit[]`（含 `classes`）＝備課庫清單 |
| POST | `/api/units` | 原欄位＋`class_id?: number` | `Unit`。帶 `class_id` 時：單元建在備課庫，同時由該班級取用（一步完成）；班級已封存 → 409。**教師只要有任何班級**，未帶 `class_profile` 時單元的 `class_profile` 就留空（來源 `none`）：班級特性在班級上，不再沿用上一個單元（R3 的沿用只適用於還沒有班級的教師） |
| POST | `/api/lessons/:id/runs` | `{ class_id?: number \| null }`（可不帶請求內容） | `LessonRun`。班級的決定見下方。同一課例在同一班級已有進行中的課 → 409 |
| GET | `/api/runs` | query：`class_id?` | `LessonRun[]`。帶 `class_id` 只回該班級的課堂紀錄 |
| GET | `/api/lessons/:id/runs` | query：`class_id?` | 同上（該課例） |
| GET／PUT | `/api/lessons/:id` | query：`class_id?` | `LessonDetail`。`effective_class_profile` 與 `class_profile_source` 依下方優先順序計算 |
| POST | `/api/core/assist` | 原欄位＋`class_id?: number` | 同原本 |

### 開始本節課時的班級

`POST /api/lessons/:id/runs`：

1. 有帶 `class_id`：必須是自己的班級（否則 404）、未封存、且有取用這個課例的單元（否則 409）。
2. 沒帶（或 null）：看取用這個單元、未封存的班級數——
   - **0 個**：建立沒有班級的課堂紀錄（`class_id = null`）。不阻擋。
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
3. 既有的課堂紀錄（`lesson_runs`）都掛到「我的班級」。

沒有單元的教師不會有預設班級；第一次進工作檯時會被邀請建立第一個班級（可略過，預填偏好 P6）。單元原本的 `class_profile` 原樣保留。

## usage_logs 新事件

`class_created`（`{class_id, class_profile_source}`）、`class_updated`（`{class_id, fields}`）、`class_archived`、`class_unarchived`、`class_unit_assigned`、`class_unit_removed`（`{class_id, unit_id}`）。

## 前端

改版第 1 步（`docs/DESIGN_OVERHAUL.md`）之後的畫面；**API 沒有變動**，只是用法不同：

- **班級（首頁）** `/`：最上面只有一件事，「接下來」那一班的下一節與「開始上課」。沒有課表，所以挑選順序是：有課正在上的班級（`next_action.kind = resume_run`）→ `GET /api/runs` 裡最近上過課、且有下一節可上的班級 → 第一個有下一節的班級 → 第一個有單元待備課的班級。下面是「我的班級」（一班一列）與「上完還沒補寫」（`GET /api/runs` 中已結束、`review_completed_at` 為 null 的課）。沒有班級時邀請建立第一個班級（可略過）。
- **班級頁** `/classes/:id`：這班的下一節與「開始上課」、這班的單元（順序、進度、這班的備註；排序與移出收在「更多」）、課堂紀錄（`GET /api/runs?class_id=`，補寫／回顧）、班級特性、班級資料與封存。
- **備課庫** `/library`（`/plan` 亦同）：單元一列一個（課例數、單元想法寫到哪、哪些班在用）、「新增單元」、「加到班級」。
- **單元頁** `/units/:id`：課例清單（哪些班上過，取自 `GET /api/runs`）與旁欄「單元想法」（CoRe）。`core_status = "none"` 的單元不會呼叫 `GET /api/units/:id/core`（那個端點第一次呼叫會建立空白版本），旁欄只顯示空白題目。
- **班級是情境，不是欄位**：從班級進入單元或課例時，那一班就是這次的班級，只在麵包屑出現一次，頁面上沒有切換班級的欄位；存在瀏覽器的 sessionStorage（`manna.currentClass`）。從備課庫進入時清除；單元只有一個班級取用時自動視為該班。帶 `class_id` 的呼叫（課例、CoRe 協助）都用這個班級。
- **班級只問一次**：從首頁或班級頁按「開始上課」直接帶該班的 `class_id`。只有從備課庫進到課例、而單元有多個班級取用時，按「開始上課」才跳出「這節課在哪一班上？」對話框（預設選這節課正在上的班，其次是還沒上過這一節的班）。單元沒有班級取用時照舊建立沒有班級的課堂紀錄。伺服器不接受「多個班級取用卻不指定班級」（409），所以對話框沒有「不記在任何班級」的選項。
- **課堂紀錄** `/record`：所有課堂紀錄依班級分組（含沒有班級的），只供補寫與回顧；不再從這裡開始上課。上課畫面與課後補寫頁顯示班級。
- 已移除的頁面（`/reflect`、`/share`、`/profile`、`/community`）一律導回首頁；`/worksheets`（清單）轉到 `/prep`「我的備課」。

---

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
  material: SopMaterial | null;      // 有選段落時，text、paragraphs（no 從 1 重編）、word_count 只有選的部分
                                     // selected: number | null、total_paragraphs: number | null（沒有選是 null）
  material_exam: MaterialExam | null; // 教材是平台考卷時（knowledge.md「試卷：大題與相關檔案」）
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
| PUT | `/api/lessons/:id/sop/material` | `{ title?, source_note?, text }` | `SopState`。教材有變才新增教材列，並產生一個指向它的新 SOP 版本（內容不變）；完全相同時不產生版本。`text` 空白＝移除教材（SOP 內容保留）。**Phase 2.2 起教材改存在教材庫、就地修改，並可用 `material_id` 從教材庫選，見「Phase 2.2」**。用 `material_id` 時可選自己的或平台的教材，並可帶 `paragraph_ids`（例如考卷的一個大題，見 `knowledge.md`「試卷：大題與相關檔案」）：沒有、`null` 或 `[]`＝整份；有不屬於這份教材的 id → 400「選的段落不在這份教材裡。請重新選一次。」。之後每一步與做出的學習單只讀選的段落；同一份教材換一組段落是新版本，儲存 SOP 內容保留選擇。平台教材不會被修改，貼上文字蓋過它（或蓋過只用一部分的教材）是建立一份新的個人教材 |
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
  generation: string[] | null; levels: ("basic"|"standard"|"advanced")[] | null;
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

# 逐步設計（首頁第三張卡片）

首頁多一張卡片「我想逐步設計」：到 `/lessons/:id` 的七步課例工作區（`LessonPage`）一步步設計。它不是備課對話，也不是產生器的工具。選它再送出會開一個對話框：選現有單元（`GET /api/units`）或建立新單元（`POST /api/units`），再給課例名稱，然後 `POST /api/units/:id/lessons`；首頁附上的文章用 `PUT /api/lessons/:id/sop/material` 放進第 1 步（貼上的文字 `{ title, text }`，教材庫的 `{ material_id }`），最後前往 `/lessons/:id`。沒附文章就直接開在第 1 步。

- `POST /api/units/:id/lessons` 可帶 `entry?: "home"`：由首頁卡片開始。其他值一律忽略（記成 `null`），不是錯誤；舊的客戶端不帶也照常。`entry` 為 `"home"` 時課例標為逐步設計（資料表 `lessons.stepwise`，migration 0043）。
- 研究紀錄：每次建立課例都記 `lesson_created`（`lesson_id`、`unit_id`、`entry`、`ui_version`）；`entry` 是 `"home"` 時 `ui_version` 為 `5`（#288 之前是 `4`），否則兩者為 `null`。只記研究用 id，不記名稱。
- `GET /api/stepwise-lessons`：我的備課用。只回登入教師自己（單元屬於他、未刪除）的課例，且是「首頁卡片開始的課例」或「已有存過的 SOP 版本（教材或任一步）的課例」；只有舊教案、沒在工作區開過的課例不列。依 `updated_at`（最近一次 SOP 存檔，沒有則為建立時間）新到舊。每筆 `{ id, title, unit_id, unit_title, updated_at, steps_done, next_step }`：`steps_done` 是七步裡已有內容的步數（0 到 7），`next_step` 是第一個還空著的步驟（1 到 7，對應 `STAGES`），七步都有內容時為 `null`（顯示「已完成」）。「有內容」與工作區進度欄的 `stageSummary` 同一套規則。刪除用單元頁同一支 `DELETE /api/lessons/:id`（見「備課庫：單元與課例改名、刪除（#132）」）。
- 「我的備課」把這些課例和備課對話、獨立學習單混排（依更新時間），標籤「逐步設計」；多一個篩選晶片「逐步設計」。進度只講一次（#344）：卡片的預覽區寫「已填 N／7 步」和「下一步：步驟名稱」（七步都有內容時寫「已完成」「七步都填好了」），標題下面只寫單元名稱；清單檢視沒有預覽區，那一行是「單元名稱 · 第 N 步：步驟名稱」或「已完成」。
- 「草稿」（#344）：`next_step` 不是 `null` 的課例，以及還沒產生內容的獨立學習單（`generated` 為 false），在類型標籤旁多一個「草稿」（虛線外框和字本身，不靠顏色、不加底色），卡片和清單都有；已經產生的學習單（包括「來自初稿檢核」的）沒有。「草稿」是還沒做完的作品，和初稿檢核的「初稿」是兩件事。
- 課例的卡片和清單也有「刪除」（#344），按了打開單元頁的「刪除課例」確認視窗（先讀 `delete-preview`，列出會一起刪除的學習單和課堂紀錄），不用其他作品那種原地確認。刪除後那一列和連到它的學習單從清單消失，篩選晶片的數量跟著變，焦點回到清單；取消時焦點回到「刪除」，刪除失敗時原因寫在視窗裡、課例留在清單。單元不會跟著刪除。

---

# 備課庫：單元與課例改名、刪除（#132）

備課庫的單元和課例可以改名、可以刪除；刪除前先說會一起刪掉什麼。教材平台的卡片上，管理知識庫的帳號也可以刪除平台教材與平台範本。沒有資料表變動：`units.deleted_at`、`lessons.deleted_at`、`worksheets.deleted_at` 原本就有，只是以前沒有端點會設定。

## 刪除是軟刪除，研究紀錄保留

依 `0001_init.sql` 的原則（內容版本化、刪除用 `deleted_at`）與研究紀錄 #131：刪除只是把列標上 `deleted_at`，**不刪任何一列**。

- **刪除單元**：一個交易內把單元、它底下還在的課例、以及**連到這些課例的教師自己的學習單**都標上 `deleted_at`。單元的 CoRe（版本、重點、回答與修訂紀錄）、班級取用（`class_units`，`removed_at` 不變）、課例底下的教案版本、SOP 版本、課堂紀錄與書籤、AI 互動、教師決定都**原樣保留**；它們只能經由單元或課例讀到，而所有讀取路徑原本就排除已刪除的單元與課例，所以畫面上不會再出現。
- **刪除課例**：同上，只是範圍是這一個課例和連到它的學習單。
- 學習單一起隱藏後，社群分享、我的備課、備課頁都不再列出（同 `DELETE /api/worksheets/:id`）。保留的預覽圖在提交後盡力移除，失敗不影響刪除。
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
  runs: number;         // 這些課例的課堂紀錄（刪除後不再顯示）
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
- **我的備課**（`/prep`，#344）：逐步設計課例的卡片和清單有「刪除」，打開同一個「刪除課例」確認視窗；刪除後焦點回到作品清單（見「逐步設計（首頁第三張卡片）」）。
- **改名**開對話框，欄位帶目前的名稱；空白時直接提示「請輸入單元名稱。」／「請輸入課例名稱。」不送出，名稱沒變就直接關閉。
- **刪除**開確認視窗（`role="alertdialog"`，標題「刪除單元「…」？」／「刪除課例「…」？」），先讀 `delete-preview` 再列出「會一起刪除：3 節課例、5 份學習單、單元想法（`core_status` 不是 `none` 時）、2 次課堂紀錄」，單元另說「也會從高一 3 班、高一 7 班移除。」，最後「刪除後無法復原。」。讀取完成前刪除按鈕不能按；讀不到時改說一般的說明，仍可刪除。取消時焦點回到 ⋯；刪除後那一列不在了，焦點移到頁面標題（備課庫）或「課例」標題。
- **教材平台**：`manage_knowledge` 帳號（`pi`、`kb_manager`）在「平台教材」（`/reference`）的卡片、「學習單範本」的平台範本卡片上有 ⋯ →「刪除」，確認文字與「教材與範本管理」相同（兩處共用 `PLATFORM_MATERIAL_DELETE_NOTE`／`PLATFORM_TEMPLATE_DELETE_NOTE`），送的是既有的 `DELETE /api/admin/library/:id`／`DELETE /api/admin/library/templates/:id`（真的刪除，規則見「我的範本：刪除範本連同原檔」）。一般老師看不到 ⋯。

## 尚未處理

- 社群分享的學習單由管理員下架：主持人可以隱藏貼文（`PUT /api/admin/community/posts/{post_id}/hidden`），見「社群」。

