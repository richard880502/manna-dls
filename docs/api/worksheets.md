# Phase 2.3：學習單產生器

以下為**新增**；既有端點不變。Migration `0010_worksheets.sql`（`0009` 保留給教材庫分支）。依據：《學習單產生器：教師選項與 SOP 整合規格》§4.1、§4.2、§4.6、§5–§9.5、§9.7，`docs/LLM_VALIDATION.md` §5–§10（步驟 (c)(d)(e)(f)，(g) 改由程式組裝），`docs/DESIGN_OVERHAUL.md` 第 3 步。工程說明與規格 §12 第 2–6 項的回覆在 `docs/ENGINEERING_REPLY_WORKSHEET.md`。

不在這一版：外部資源搜尋（§4.3）、教材註記與教材庫（另一分支，見「教材接縫」）、AI 資深教師（§4.5）、歷屆考題分析（沒有資料）。§9.6 只做決定性的詞彙級別檢查。

## 固定標籤（規格 §5，逐字；伺服器只接受這些值）

| 區塊 | `WorksheetSettings` 欄位 | 可用的值 |
|---|---|---|
| 學生任務 | `student_tasks` | 語言與內容學習：理解內容、字彙練習、文法／句型練習｜思考與資訊處理：比較／分類、推論／預測、評估／提出理由、蒐集資料、整理／分析資料｜互動與合作：討論／分享、小組共同完成｜表達與成果：寫作、製作成果、成果發表｜反思與評量：學習反思、自我評量、同儕互評 |
| 作答方式 | `answer_formats` | 填空題、選擇題、是非題、配對題、簡答題、表格整理、圖像組織、段落寫作 |
| 產生設定 | `generation` | 加入暖身活動、顯示學習目標、提供引導問題、顯示作答示例、提供字詞表、提供句型框架 |
| 產生設定 →「產生基礎版／一般版／進階版」 | `levels` | `basic`（基礎版）、`standard`（一般版）、`advanced`（進階版） |

- 三個區塊都是複選、都可以是空陣列；沒有任何必選規則。五個小標只用來排版，不是欄位。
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
  student_tasks: string[]; answer_formats: string[]; generation: string[];
  levels: WsLevel[]; minutes: number | null;
  pictures?: WsPictureAsk[];   // 「需要配圖」（#655）；沒有指定時 JSON 裡沒有這個欄位（由 Manna 決定）。PUT { settings: { pictures: [] } } 清掉
}
type WsPicturePlace = "warmup" | "tasks" | "exit_ticket";
interface WsPictureAsk { place: WsPicturePlace; what: string }
// place：tasks＝任務區塊（完整學習單的閱讀任務、閱讀理解題的題目），整份只要一張，放在最適合的那一區。
// what：≤120 字（空白先合併），""＝由 Manna 決定畫什麼。每個位置最多一筆，依 warmup、tasks、exit_ticket 的順序存。
// 400：同一個位置兩次「同一個位置只能指定一張圖。」、超過字數「要畫什麼最多 120 字。」、寫了網址「要畫什麼不能有網址。」
// 換教材時 suggested 重算，pictures 保留。分享出去的學習單被「拿來改」或「挑大題合成」時不帶走（settings 與 content.chosen 都拿掉）。

// 教材接縫：產生器只認這個形狀。目前的來源是「貼上的文字」與「課例 SOP 的教材」。
interface WorksheetMaterial {
  title: string;
  paragraphs: Array<{ id: string; text: string }>;       // id 例如 "p3"；由程式分段
  source: { kind: "pasted" | "lesson_sop"; lesson_id: number | null; material_version_no: number | null; note: string;
            material_id: number | null;    // 教材庫（Phase 2.2）裡的那一份
            section?: string };            // 選的段落是考卷的大題時，例如「閱讀測驗（第 35–46 題）」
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

**句型框架不是題目**（完整學習單的主要任務與 Exit ticket）：語言鷹架（句型框架，SIOP Q2／T4）印在區塊的「Sentence frames」方框裡（`scaffolds` 的 `句型框架`），不編題號。模型把句型框架本身寫成一題時（題目有空格、用學生的口吻 I／my／we、沒有問號、沒有一句以指示或疑問詞開頭，而且不是逐字取自教材的克漏字；`frames::sentence_frame_only`）→ `items_wellformed` 不通過，修正呼叫會寫明要換成一題針對課文內容的題目、只在框架前面加「Complete the statement:」之類的開頭不算題目、不要用 Hi! 之類的招呼語開頭（照抄學習目標的框架另見「學習目標不是題目」）；修正後仍是句型框架 → 組成區塊時（`assemble::lift_frames`）框架移到這一區的 `句型框架` 鷹架（印的版本＝那一題印的版本），前一題是簡答題或段落寫作時這一題拿掉（那是前一題的框架），否則這一題改成「Use the sentence frame above to write your answer.」（簡答題，印作答線），所以 Exit ticket 的題數與目標檢核不變；後面的題號連續。教師自己寫的題目不動。`0031_sentence_frames_apart.sql` 的提示詞新版本（Exit ticket、主要任務、逐區修改、備課對話的修改）寫明句型框架不能單獨當一題、題目不用招呼語開頭；兩種修改沒有放鷹架的欄位，句型框架接在它要幫助的那一題最後。

**招呼語開頭的分享句型、句型框架裡的步驟、是非題**（`0036_template_supports.sql`，所有產生學習單的路徑）：
- 題目是以 Hi!、Hello! 等招呼語開頭、有空格、不是逐字取自教材的句型（口頭分享用的句型框架；`frames::greeting_frame`），或把這樣的句型包在題目裡（「Write a short analysis paragraph using the frame: Hi! …」「Complete the analysis paragraph: Hi! …」）→ 一樣是 `items_wellformed` 不通過；修正後仍是 → 完整學習單照上面的方式移到 Sentence frames 方框（不含外面那層題目）；照版型產生的區塊見「提示框」。
- 鷹架步驟的「句型框架」裡寫了作答步驟（沒有空格、以祈使動詞開頭的句子，例如「Identify the common idea in the first sentence.」）→ `supports_wellformed` 不通過（`worksheet_scaffolds` 第 2 版要求步驟寫在程序鷹架）；修正後仍是 → 步驟移到這一區的分步指示（程序鷹架的 `steps`），句型框架只留有空格的句子；「Use this frame:」這類只是指向框架的開頭拿掉。
- **是非題要是可以依課文判斷對錯的直述句**（「The second sentence of Paragraph 1 is the topic sentence.」）。題目是問句，或問學生的看法（「Do you think this sentence serves as a topic sentence?」「In your opinion …」）→ `items_wellformed` 不通過（主要任務、Exit ticket、閱讀理解題、照版型產生與兩種修改的檢查都有；提示詞新版本寫明規則）；修正後仍是 → 「Do you think X?」「Do you agree that X?」「Is it true that X?」改成判斷「X.」（仍是是非題、答案不變），其他改成簡答題，題目後加「Answer Yes or No, and give one reason from the text.」，選項拿掉，答案 True／False 改成 Yes.／No.。

**逐題句型框架與提示**（`0050_per_question_frames.sql`）：句型框架不再集中成區塊最上面的一個方框，而是放在它要幫助的那一題下面。`WsItem` 多一個選填的 `frame: string`（一小段學生可以照著說或寫的話：招呼、帶理由的回答、結尾，空格用 `___`；沒有時是空字串或沒有這個鍵，舊學習單照舊載入）。`worksheet_scaffolds` 的輸出每個 target 多 `item_frames: [{ item_no, frame_en }]` 與 `item_hints: [{ item_no, hint_en }]`（`item_no` 是題目在區塊裡的題號）；`checks::evaluate_scaffolds` 檢查（`supports_wellformed`）：框架要有 `___`、只用英文、不可含參考答案，每題一個，題號不存在的拿掉；提示放進那一題的 `hint`（印在基礎版，標「Hint:」，不編號），所以不再有一排獨立的「引導問題」方框。`assemble::attach_scaffolds` 把它們放到題目上，並且在區塊已有逐題框架（提示）時不再放模型多寫的集中的句型框架（引導問題）鷹架；教師只勾其他鷹架種類時不放逐題框架與提示。印出的 `SheetItem` 多選填的 `frame`（基礎版與一般版；只有進階版時進階版也印），預覽、複製、DOCX、PDF 都印在題目下面（「Sentence frame: …」）。教師可以在編輯畫面逐題修改或「刪除」。逐區修改的題目多 `frame`（空字串＝不動，`(none)`＝拿掉，其他＝新的句型框架，同樣的檢查）。課例 SOP 第 5 步、Exit ticket 與照版型產生的區塊不使用逐題框架。另：有程序鷹架的區塊，作答指示（`instructions_en`）改成這一區課文的簡短介紹，不重複步驟（提示詞規則）。暖身也一樣（`0053_block_intros.sql`，`worksheet_warmup`、`sop_warmup` 與逐區修改的提示詞規則）：暖身的作答指示是活動介紹，以「In this activity, you will …」開頭，作答步驟只印在程序鷹架。同一個 migration 也要求課文區塊的指示只寫介紹、不寫做法（The class will…）；`SheetBlock.steps_lead`（`assemble::STEPS_LEAD`，「Follow the steps below.」）印在每一區編號步驟的上面，預覽、複製、DOCX、PDF 都一樣，指示結尾自己寫了這句的會拿掉以免重複。

**每一題都有句型框架**（`0088_frames_every_question.sql`，issue #272）：每一題都要上台分享，所以任何題型都可以有句型框架（以前只有簡答題與段落寫作），產生、逐區修改和備課對話的 `edit_scaffolds` 都一樣；編輯畫面每一題底下都有句型框架欄，灰字範例前面加「例：」。`worksheet_scaffolds` 第 5 版與 `worksheet_block_revise` 第 11 版的規則：
- 句型框架是學生拿著就能唸的一小段話：開頭＋這一題的作答句型＋結尾；開頭和結尾每一題換一種上台真的會說的自然說法（不要每題都是 Hello／Thank you）。
- 提示只放線索（去哪裡找、注意什麼），不寫句型。
- 「改這一區」：學習單產生時教師沒有要句型框架、這一區也沒有，教師這次也沒有要求時，AI 加的句型框架不採用（`MergeCtx.frames_ok`）。

`checks::evaluate_scaffolds` 跟著檢查，以下情況都要求修復（`supports_wellformed`）：
- 提示裡有 `___` 空格、「Use the frame」這類指向句型的話，或「Start with: The writer …」這種句首（`item_hint`，備課對話也用同一個檢查）：句首算句型框架。產生鷹架時，教師要每題句型框架、而那一題沒有框架，就把句首移到那一題的句型框架（`frames::starter_frame`：去掉開頭的說明，`…` 換成 `___`，補上句號；這樣移過去的不要求修復，記在修正說明）；其他情況這個提示照舊拿掉。
- 教師勾了句型框架或沒有勾任何鷹架種類（`ScaffoldsCtx.frames_required`）時，有題目沒有句型框架：程式不替它補。
- 三個以上的句型框架裡，超過一半用同一句開頭或結尾（`frames::repeated_frame_end`，有空格的句子不算開頭結尾）：框架照樣保留。

修復後仍有問題就照樣顯示，和其他檢查一樣。已經產生的學習單不會改變。

**五個分享句型輪流、看法題正反兩種、相鄰區步驟不重複、開放題附課文依據**（`0109_share_frames_and_steps.sql`，issues #543、#544，主持人的決定；取代上面「開頭和結尾每一題換一種」那一條）：
- 一份學習單不重複同一個分享句型：每個句型有開頭、答案、理由或課文證據、感謝四個部分，五個句型依序輪流，感謝語各不相同——`Hello, everyone. My answer is ___ because ___. Thank you.`／`I'd like to share my answer. I think ___. The story says ___. Thanks for listening.`／`My idea is ___. One reason is ___. Thank you for listening.`／`I chose ___. In the text, ___, so ___. That's all. Thank you.`／`Let me tell you what I found. ___, because ___. Thanks, everyone.`（`frames::SHARE_FRAMES`）。中間的答案和理由可以貼著題目改寫，開頭和感謝一字不改。
- 產生整份學習單時，鷹架步驟的提示詞最後列出每一題該用第幾個句型（`share_frame_plan`，暖身不算）；存檔前程式再核對一次（`frames::rotate_share_frames`，在 `save_generated`，三種產生路徑都經過）：題目依序（暖身與停用的區塊不算）輪到第 k 個句型，開頭或感謝不符、或沒有空格的框架換成那個句型原句；沒有框架的題目維持沒有。只在剛產生的學習單上做，不動教師改過的內容；重新產生一區、改這一區不經過它（口頭分享的題目例外，見下一段）。
- 問看法、立場或選擇的題目，句型同時給正反兩種（`I think … because … / I don't think … because …`）；逐層次與差異化學習單的提示、句首與句型框架也一樣。
- 同一個分步指示不出現在相鄰兩區：存檔前把和前一個（啟用的）區塊相同的步驟拿掉（`assemble::drop_repeated_steps`，比對時忽略大小寫、引號與標點）；一區的步驟全部和前一區相同時整組保留。
- 開放題（看法、推論、評論、比較）只要課文中有支持答案的句子，也附上最關鍵的一句（逐字，`evidence`），教師版印在題目下方；逐層次產生的分析、評鑑、創造層次也一樣（可有可無，不是逐字就拿掉）。
- 用量紀錄 `worksheet_generated` 多記 `frames_replaced`、`steps_dropped`。

**口頭分享的句型**（`worksheet::sharing`，issue #687；沒有改提示詞）：題目要學生說給別人聽時（「Tell your partner …」「Read … to the class」「Share … in groups」；`sharing::share_task`），句型是一段完整的對話，一個部分一行：

```
Hi, ______. I'd like to share two words with you.
My first word is ______. It means ______. I chose it because ______. My sentence is ______.
My second word is ______. It means ______. I chose it because ______. My sentence is ______.
Thank you for listening.
Now it's your turn. What are your two words?
Partner: Thank you for sharing. My first word is ______.
```

- 招呼、感謝、邀請對方、對方的回應都由程式寫，各有 7、8、9、11 句，依題目在學習單裡的順序輪流（`sharing::manners(k)`），用完一輪才會重複。一般版和五個分享句型同在一份學習單時，感謝語用那五個沒有的（`sharing::manners_beside_share_frames`）。單字與句型學習單的 `share` 用第 0 句，其他題目從第 1 句開始。
- 換行存在 `frame`（一般版）與 `share`（基礎版、進階版）的字串裡，編輯器、預覽、PDF、DOCX 都照樣換行。以前存的一行句型照舊印成一行。
- 完整學習單、逐層次產生與照版型產生：存檔前（`frames::rotate_share_frames`）和重新產生一區後（`frames::frame_shared_again`），口頭分享的題目換成這種句型，中間那句用模型寫的。教師要句型框架、而模型沒寫時（例如 Exit ticket），程式補一個；照版型產生的學習單不補。Exit ticket 的題目有句型時一律用這種。其他題目的句型照舊，不加邀請。「改這一區」不經過它。
- 題目說了要分享幾個（a、one–five、1–5，後面接 word、phrase、sentence、idea、reason、example、fact、detail、answer、thing）時，模型寫的中間句數量不合，就換成程式寫的、數量正確的句型，不再呼叫模型。「in two sentences」「use two words」「two or three ideas」不算。
- 老師改了題目或句型，兩邊數量不同時，編輯器在句型下面寫「題目要分享 3 個，句型只有 2 個，請檢查。」，不擋存檔、列印和匯出。規則在 `sharing::share_counts` 與 `web/src/lib/worksheet/sharing.ts`，兩邊用同一份測試資料（`worksheet_rules.json` 的 `share_counts`）。以前存的單字學習單，題目要兩個字、句型只有一個，打開也會看到這行。

**分步指示只做題目問的事、每一步只用題目裡有的細節**（`0111_steps_match_questions.sql`，issue #584）：
- 分步指示或單題提示要學生比較（`whereas`、`compare`、`contrast`、`unlike`、`on the other hand`、`differ`／`differences`、`similarity`），但那區的題目沒有一題問比較（不是比較資訊區塊，題幹與參考答案也沒有在比）→ 這一步被拿掉，並請模型一次（修復呼叫）只改寫這一步。要學生互相對答案（`compare your answers with a partner`）不算比較。閱讀理解題與差異化學習單的每個層次都跑（判斷換掉某層次的題目後再跑一次），完整學習單的程序鷹架也跑；單元 SOP 不受影響。
- 分步指示的內容詞（停用詞、通用字與 `underline`、`paragraph`、`partner` 這類操作字不算）沒有一個出現在該區題目、答案、課文依據或提示（暖身看題目與關鍵詞）裡 → 退回一次。修復後還在的寫進鷹架的 `review`；存檔時（見下）拿掉它之後還剩兩步以上就直接拿掉，不印給學生（#597），剩不到兩步才留著請教師確認。限制：只要有一個相同的詞就算通過，所以點出主題、又帶一個無關細節的步驟（`Find the names of the birds in the garden.`）會過關。
- `Scaffold.review?: string[]`：Manna 寫的分步指示裡，用到這一區題目沒有的細節的那幾步。編輯器在每一步下面顯示「請老師確認：這一步用到的細節，這一區的題目裡沒有。」；不印出、不匯出。教師改過這一步，提示消失，存檔時伺服器也移除對應的項目（只保留還在步驟裡的項目）。
- 產生後存檔時（`assemble::settle_review`，在 `save_generated`）：一組步驟拿掉被標記的幾步後還剩兩步以上，就拿掉它們、清空 `review`（#597）；其餘（剩不到兩步）每個有被標記步驟的（啟用）區塊在 `content.notices` 加一行「「{區塊標題}」的步驟用到這一區題目裡沒有的細節，請確認：「{第一個被標記的步驟}」等 N 步。」（超過一步才有「等 N 步」）；用量紀錄 `worksheet_generated` 多記 `steps_flagged`（留給教師確認的步數）。
- 勾了某種作答方式，但產生的學習單（啟用的區塊）沒有一題是這種作答方式（`assemble::note_missing_formats`，#597）：`content.notices` 加一行「勾了「圖像組織」，這次的學習單沒有這種題型。可以在對話請 Manna 加一題，或自己把一題改成這種作答方式。」；用量紀錄多記 `missing_formats`（幾種）。
- 提示詞（`0111_steps_match_questions.sql`）：`worksheet_bloom_level`、`worksheet_scaffolds` 與 `worksheet_block_revise` 都多一段，說明分步指示與提示只做題目問的事、只用題目裡有的細節。

```ts
interface WsScaffold {
  id: string; type: WsScaffoldType;
  kind: string;                  // 規格 §3 的例子名稱，例如 句型框架、字詞表、圖像組織、清楚的分步指示及完成順序
  content: string; steps: string[];   // 程序鷹架用 steps，其餘用 content
  levels: WsLevel[];             // 這個鷹架出現在哪些版本
  auto: boolean;                 // 系統自動加入的程序鷹架
  origin: WsOrigin;
  heading?: string;              // 印在它上面的標題（≤80）；沒有時印種類的英文標題（Sentence frames、Hints…）。照版型產生的區塊印原學習單的標題（Directions、Sentence Frame for Sharing…）；有標題的程序鷹架印成一個方框（一行一步），不併進區塊的編號步驟
  review?: string[];             // 這一步用到這一區題目裡沒有的細節：編輯器在該步下面顯示「請老師確認：這一步用到的細節，這一區的題目裡沒有。」，不印出、不匯出；教師改過這一步，存檔時伺服器移除對應的項目（只保留還在步驟裡的）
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
  auto: Array<"student_tasks" | "answer_formats" | "generation" | "levels" | "minutes">;  // 哪些是系統決定的
  item_budget: number;           // 主要任務的核心題數目標
  reasons: string[];
}
interface WorksheetContent {
  objectives: WsObjective[]; show_objectives: boolean;
  blocks: WsBlock[];             // 順序＝印出的順序；可拖曳調整
  levels: WsLevel[];             // 版本分頁（只有選了的）
  chosen: WsChosen | null;       // 還沒產生過是 null
  notices: string[];             // 產生時要讓教師知道的事（例如某段沒有對應任務）
  vocabulary_language?: "en" | "zh" | "both";   // Key Vocabulary 印哪一種字義（見「Key Vocabulary」）
  vocabulary_language_by_level?: Partial<Record<WsLevel, "en" | "zh" | "both">>;   // 各版自己的選擇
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
  material_exam: MaterialExam | null;  // 教材是平台考卷時（knowledge.md「試卷：大題與相關檔案」）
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
| GET | `/api/worksheets` | `?lesson_id=` | `WorksheetSummary[]`，新到舊。`shared`：在社群分享中（主持人隱藏的也是 true），「我的備課」顯示「已分享」 |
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
| POST | `/api/worksheets/:id/vocabulary-meanings` | `{ "tables"?: bool, "banks"?: bool }` | `WorksheetState` 加上 `notice`（要告訴老師的話，沒有時 `null`）與 `filled`（這次從模型得到字義的字數）：補上 Key Vocabulary 缺的資料（見「Key Vocabulary」一節）。`tables`：字詞表裡沒有中文字義的字（老師把字義切到中文或中英雙語時）；`banks`：字詞表鷹架缺詞性或字義的字（先用詞彙表的詞性，其餘一次模型呼叫）。**沒有缺的就不呼叫模型、不寫新版本**；有缺的最多一次呼叫（`worksheet_vocab_gloss`，記在 `ai_interactions`），寫成新版本（`cause = "edit"`，`source.action = "fill_vocabulary_meanings"`）。AI 關閉、呼叫失敗或只寫出一部分時不報錯：沒有中文字義的字印英文字義、沒有詞性的字只印字，`notice` 用白話說明。學習單正在產生 → 409 |
| GET | `/api/worksheets/:id/sheet` | `?level=&audience=&base=` | `WsSheet`。`base`＝疊加式教師版的底稿版本（只限教師版，見「投影」） |
| GET | `/api/worksheets/:id/versions` | – | `Array<{ version_no, cause, source, created_at, snapshot: { id, name } \| null, empty }>`，新到舊（`snapshot`＝老師給這一版取的名字，見「有名字的版本」；`empty`＝這一版沒有任何區塊，例如在備課對話建立、Manna 還沒寫的第一版只有學習目標，不能還原。這種建立時沒有區塊的版本編號是 **0**（#572），所以 Manna 寫好的第一份內容是第 1 版；之前建立的學習單不重新編號，仍是第 1 版空、第 2 版有內容。建立時就有內容的（社群分享的複製）照舊從 1 開始）；`cause` = `created`／`edit`／`generate`／`regenerate`／`undo`／`revise`（備課對話的修改與逐區修改的「採用」）／`vocabulary`（詞彙級別檢查的「套用」） |
| POST | `/api/worksheets/:id/snapshots` | `{ name?: string; base_version_no: number }` | `{ id, version_no, name, created_at }`：把**最新一版**取個名字（為這一版命名；版本本身不變、不寫新版本）。`name` 前後空白會去掉，沒給或空白就用預設「版本 11/25 17:30」（台北時間）；超過 60 字 → 400。409（中文原因）：`base_version_no` 不是最新（之後有新版本，網頁先存好編輯再送）、這一版已經有名字、學習單正在產生、備課對話正在修改這份學習單。別人的學習單 → 404。記 `worksheet_snapshot_saved` |
| PATCH | `/api/worksheets/:id/snapshots/:snapshot_id` | `{ name: string }` | 改名，回 `{ id, version_no, name, created_at }`。空白或超過 60 字 → 400；別人的學習單／沒有這個快照 → 404。記 `worksheet_snapshot_renamed` |
| DELETE | `/api/worksheets/:id/snapshots/:snapshot_id` | – | `{ ok: true }`：只拿掉名稱，**版本不刪**（版本只新增）。別人的學習單／沒有這個快照 → 404。記 `worksheet_snapshot_removed` |
| GET | `/api/worksheets/:id/versions/:version_no/sheet?level&audience` | – | `Sheet`：那一版的學習單，形狀與 `GET /api/worksheets/:id/sheet` 相同；圖片是那一版當時用的圖（`worksheet_versions.pictures`；更早、沒有記錄的版本用現在的圖）。別人的學習單或沒有這一版 → 404；`level` 不在那一版裡 → 400 |
| POST | `/api/worksheets/:id/versions/:version_no/restore` | `{ base_version_no }`（畫面上看到的最新版本） | `{ version_no, from_version_no, worksheet: WorksheetState }`：把整份學習單換成那一版的內容，**寫成新的一版**（`cause = "restore"`，舊版本都還在）。409（中文原因）：還原的就是最新版、那一版沒有任何區塊（`empty`）、內容與現在相同、`base_version_no` 不是最新（之後有新版本）、學習單正在產生、備課對話正在修改這份學習單。別人的學習單／沒有這一版 → 404 |
| GET | `/api/worksheets/:id/sop-sync` | – | `SopSyncPreview`（沒有連結課例 → 409） |
| POST | `/api/worksheets/:id/sop-sync` | `{ confirm: true, keys: string[], sop_version_no, worksheet_version_no?, worksheet_updated_at?, lesson_id? }` | `{ sop_version_no, applied }`。沒有 `confirm: true` → 400；課例／學習單版本或連結與預覽不符 → 409 |
| PUT | `/api/worksheets/:id/link` | `{ lesson_id: number \| null }` | `WorksheetState`：連結既有課例或取消連結（不改課例內容） |
| POST | `/api/worksheets/:id/save-as-lesson` | `{ unit_id, title }` | `WorksheetState`：在這個單元建立新課例，把教材、目標與任務寫成它的第一版 SOP，並連結 |
| POST | `/api/units/:id/worksheets` | `{ worksheet_id }` | `201 UnitLesson`：從單元頁把做好的學習單放進單元，成為一節新課例並連結，不寫 SOP（見 foundation.md） |
| POST | `/api/worksheets/:id/checks/vocabulary` | `{ level, target_level? }` | `WsVocabCheck`。詞彙表未匯入 → 409 |
| GET | `/api/worksheets/:id/checks` | – | `WsVocabCheck[]`：每個版本最近一次的結果 |
| POST | `/api/worksheets/:id/checks/:check_id/suggest` | `{ action, words }` | `WsVocabSuggestions`（見「詞彙級別檢查：處理超出級別的字」） |
| POST | `/api/worksheets/:id/checks/:check_id/apply` | `WsVocabApplyRequest` | `WsVocabApplied` |
| GET | `/api/worksheets/:id/export` | `?format=docx\|pdf&level=&audience=&base=` | 檔案本體（`Content-Disposition: attachment`）。`level` 不在這份學習單的版本裡 → 400；`base` 給了疊加式教師版（只限教師版、要是另一個版本，否則 400）；`with_text=true`（「列印時附上課文」，issue #544，預設不附，因為課文可能有著作權）在檔案最後另起一頁印出教材標題與各段（編號 [1]、[2]…） |
| GET | `/api/worksheets/:id/export-options` | — | `{activity: boolean}`，同一備課對話是否有已產出的課堂活動或舊教學套件的教學流程 |
| GET | `/api/worksheets/:id/export-bundle` | `?level=&parts=student-docx,teacher-pdf,activity` | 按所選項目下載。可選 `student-docx`、`student-pdf`、`teacher-docx`、`teacher-pdf`、`activity`（Word）。選多項回一個 ZIP；沒有可匯出的活動卻選了它 → 409；`with_text=true` 同上，套用到每一份學習單檔案 |
| GET | `/api/worksheets/:id/thumbnail` | – | 學生版第 1 頁的預覽圖（JPEG，寬 480 px），給「我的備課」的卡片。見「我的備課：卡片預覽」 |

## 兩個入口

- **從課例**（`POST /api/worksheets { lesson_id }`）：伺服器讀最新的 SOP 版本，把教材（`source.kind = "lesson_sop"`，是當時的快照）、目標（`content.objectives`）、任務／暖身／Exit ticket（`brief`）帶進來，並依課例內容給 `suggested`：SOP 任務的資訊處理功能依規格 §8 對應到學生任務（發現→理解內容、整理→整理／分析資料、分析→推論／預測、比較→比較／分類、創造→寫作）；有暖身→「加入暖身活動」；有目標→「顯示學習目標」；任務裡寫了語言鷹架→「提供句型框架」「提供引導問題」。全部只是建議：`settings` 以它起始，教師可以全部取消。課例不需要先完成任何一步。
- **沒給標題的貼上教材**（`materials::store::title_from_text`）：用第一個非空白行，先拿掉註腳記號（黏在小寫字尾的 1–3 位數字，例如 theory1、上標數字、[3]）。80 字以內整行當標題；更長時用第一句（80 字以內）；再長才在 60 字內的字界截斷加「…」。以前一律截在 60 字，註腳數字也留著（issue #289）。
- **直接使用**：貼上教材即可。`suggested` 給常用的起始值。學習單預設獨立（`lesson = null`），不會建立課例；之後可用 `link` 或 `save-as-lesson`。
- **三個區塊完全不選也能產生**：每個空的區塊由系統決定（學生任務與作答方式由模型依教材設計後回報；產生設定預設「加入暖身活動、顯示學習目標、提供字詞表、提供句型框架」；版本一律是一般版）。實際用的設定寫在 `content.chosen`，`chosen.auto` 列出哪些是系統決定的。

## 產生流程

`POST …/generate` 建立一輪（`run_no`）四個工作，依序執行，每個工作是**一次模型步驟**（最多兩次呼叫：第一次＋一次修復）：

| 步驟 | prompt key | 模組 `ai_interactions.module` | 鷹架 | `max_tokens` | 內容 |
|---|---|---|---|---|---|
| `tasks` | `worksheet_tasks` | `worksheet_tasks` | `SC-WS-TASKS` | 1500 + 600 × 段數（3000–6000） | 逐段（或合併段落）的活動區塊：資訊處理功能、學生任務、題目、作答方式、參考答案、逐字依據；每題標 `core`／`support`／`challenge` |
| `warmup` | `worksheet_warmup` | `worksheet_warmup` | `SC-WS-WARMUP` | 2000 | 喚醒背景知識 1–2 個活動＋關鍵字彙（只能從程式算出的候選字挑；級別由 `vocabulary_items` 帶入） |
| `scaffolds` | `worksheet_scaffolds` | `worksheet_scaffolds` | `SC-WS-SCAFFOLDS` | 800 + 350 × 區塊數（2000–5000） | 每個區塊的語言鷹架、教學鷹架，以及**自動加入**的程序鷹架 |
| `exit_ticket` | `worksheet_exit_ticket` | `worksheet_exit_ticket` | `SC-WS-EXIT` | 1200 | 2–4 題：形成性評量＋學生反思或蒐集問題 |

最後一步的工作會維持 `running`（`phase`「正在把結果組合成學習單」）直到新版本存好，所以輪詢看到 `running = false` 時，`GET /api/worksheets/:id` 一定已是新內容。這一步被略過時也一樣（`skip_exit_ticket`：`outcome = "skipped"`，一樣等到存好才結束；進度不列「寫 Exit ticket」）。之後由**程式組裝**（不呼叫模型）：暖身固定在最前、活動區塊依段落順序、Exit ticket 在最後；題號、版本差異、學生版／教師版都由程式決定，存成一個新的學習單版本（`cause = "generate"`）。

- 暖身的題目要連到這篇文章（#574，`checks::warmup` 的 `background_on_topic`）：題目裡有內容的英文字（去掉停用字與 think、partner、title、situation 這類什麼文章都會用的字）一個都不在文章或標題裡（同字，或前 4 個字母以上相同，例如 garden／gardening）時，這一題記為不合格，模型照常修一次；程式無法確定題目離題，所以不拿掉題目。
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

### 班級特性（#635）

- **寫給模型的班級特性**（`class_start::for_prompt`）：每個「寫」學習單或課堂活動的呼叫（四步產生、Bloom／差異化層次、照版型、改這一區、用對話修改、課堂活動與「問 Manna」）的 `{{class_profile}}` 是老師寫的特性加上一段原則：特性是學生的起點，可以調整步驟、分組和語言支持，不可降低目標、思考或拿掉聽說讀寫，最後要開口分享，附三個例子。空白時是「（尚未填寫）」加「不要自行猜測」。課例 SOP 寫任務與鷹架的呼叫也一樣；建議學習目標的呼叫（目標草擬、課例 SOP 的目標）用較短的一段（`for_goals`：不因班級特性降低目標、減少思考或避開聽說讀寫）。判斷與檢核的呼叫不加；「Manna 已帶入的資訊」仍只列老師的原文。
- **這個班的安排**（`worksheet_class_design`，鷹架 `SC-WS-CLASS`，Migration `0119_class_traits.sql`）：整份產生（四步、層次、照版型）而班級特性不是空白時，第一個工作開始時先呼叫一次（不另開工作、進度沒有新步驟，`max_tokens` 800），輸入班級特性、學習目標、學習單種類，輸出 `{ steps_zh ≤160, grouping_zh ≤120, share_zh ≤120, reason_zh ≤80 }`。檢查：四欄都是中文、`reason_zh` 只有一句、沒有「不要求發表」「無聲」「只用手勢」等拿掉口說的寫法、`share_zh` 有口頭分享；不合格修一次，仍不合格就整份不用，照常產生。前三欄接在這一輪之後每次呼叫的班級特性後面（「這次的安排：…」）。
- 存在 `content.class_design`（沒有時不出現在 JSON）。重新產生單一區塊沿用存下的安排；社群改編與合併不帶走。
- 教師版投影多 `design_reason`，預覽、DOCX、PDF 與編輯器教師版印「設計理由：…」；學生版沒有這個鍵。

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
  not_applied?: string[];  // 會改寫到例句原文、所以沒改的句子和原因；沒有時省略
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
- **列印時附上課文**（issue #544）：匯出視窗的勾選「列印時附上課文」，預設不勾（課文可能有著作權，只在需要時附上），每次打開視窗都重設。勾了就送 `with_text=true`：檔案最後另起一頁，印教材標題（沒有標題時印 `Reading`）與各段（`[1] …`、`[2] …`，空段略過；`assemble::attach_text` → `Sheet.end_text`）。

**編輯器的提示文字**（issue #543）：題目、選項、提示、區塊標題與指示、圖表各欄位空著時的提示文字改用中文說明要寫什麼（例如「給學生的英文題目」「選項 A（英文）」），內容本身仍是英文。學生版畫面（`.ws.is-student`）與列印時不顯示提示文字（`::placeholder` 透明）。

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

- `/prep`「我的備課」：一份清單，依 `updated_at` 新到舊，含每一次備課對話（連到 `/prep/:id`）和不屬於任何備課對話的獨立學習單（`prep_session_id` 為空，連到 `/worksheets/:id`，可刪除）；屬於備課對話的學習單不另列。社群打開時，有內容的學習單另有「分享」（備課對話的 `sheets` 有兩張以上時先開選單挑一份；按鈕寫「分享」／「已分享：第 2 則・差異化學習單」／「已分享 2 份」，見 docs/COMMUNITY.md「分享什麼」）。上方篩選晶片「全部／學習單／課堂活動／問 Manna」（單選，記在 `?type=worksheet|activity|ask`；學習單包含 kind 為 worksheet、comprehension、tiered、kit、assessment、revise 的備課對話與獨立學習單；問 Manna 包含最後一輪是 chat 或舊的 ask 的備課對話）。`/worksheets`（清單）轉到 `/prep`；已沒有「直接做一份」的表單，新的學習單一律從首頁的備課開始（`POST /api/worksheets` 仍供課例頁「產生學習單」使用）。`/worksheets/:id`：還沒產生過→設定頁（教材在左、三個區塊在右）；產生過→結果頁（版本分頁、學生版／教師參考版、區塊工具）。`/worksheets/:id/check`：詞彙級別檢查。課例頁的「產生學習單」會建立並開啟一份連結這個課例的學習單。
- 教材欄是一個可替換的插槽（`materialPane`）：這一版放唯讀的教材檢視；教材庫分支的 `MaterialViewer`（含註記）之後接在同一個位置。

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

- `POST`：`material_id` 必須是自己教材庫裡、已擷取到文字（`text_status = ready`）的教材。不是自己的或不存在 → 「找不到這份教材。」；圖片、影音、還沒貼上內文的網址 → 「這份教材沒有文字可以讀…」；掃描檔或讀不出文字 → 「這份檔案讀不到文字（可能是掃描檔）…」；文字超過 30000 字 → 400（不像是一份學習單）。`title` 選填（≤200）；沒給時是教材標題＋「版型」。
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

**設定**：有版型時，`settings`（以及 `suggested`）以版型預填：`student_tasks` 與 `answer_formats` 是各區塊的聯集；`generation` 是版型的 `generation_options`；`shows_objectives` 為 true 時加「顯示學習目標」，false 時拿掉。版本與時間沿用原本的建議。教師之後仍可修改。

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
| `FAKE_WS_STEPS_OFF_TOPIC` | 完整學習單的程序鷹架：每次呼叫暖身只有兩步，第二步是「Find the names of the birds.」→ 拿掉會剩不到兩步，所以留著、寫進 `review`，`notices` 有一行 |

## usage_logs 新事件

`worksheet_template_created`、`worksheet_template_extracted`（`status`、`sections`）、`worksheet_template_saved`、`worksheet_template_retried`、`worksheet_template_deleted`。`worksheet_generated` 有版型時多了 `template_id`、`template_version_no`、`failed_blocks`。

## 試用真模型

prompt key：`worksheet_template_outline`、`worksheet_template_details`、`worksheet_template_section`（可在管理頁改版本）。程式進入點：`worksheet::template::extract::extract`（兩次呼叫，回傳 `WsTemplate`）與 `worksheet::ai::start_generation`（有 `template_id` 的學習單會走 `worksheet::ai::template`）。

---

# Phase 2.7：Bloom 認知層次與閱讀理解題／分層練習

以下為**新增**；既有端點只多了選填欄位與回應欄位，舊的學習單照常讀寫。Migration `0014_bloom.sql`。

學習單產生器多了兩種產出：**閱讀理解題**（`comprehension`）與**差異化學習單**（`tiered`）。兩者都依 Bloom 認知層次出題：每個層次一次模型呼叫，再由另一次呼叫獨立判斷每一題的層次。原本的完整學習單（`worksheet`）流程不變，只是 `tasks` 步驟的每一題也標上 Bloom 層次。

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
type WsOutput = "worksheet" | "comprehension" | "tiered" | "vocabulary" | "pattern";   // 後兩者見「單字學習單」「句型學習單」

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
- `output` 不是三個值之一 →「「x」不是「要做什麼」的選項（worksheet、comprehension、tiered、vocabulary、pattern）。」
- **版型只用在完整學習單**：建立或儲存後，學習單有版型而 `output ≠ "worksheet"` →「版型只適用於完整學習單。」。要把有版型的學習單改成閱讀理解題，同一個請求送 `template_id: null`。

## 教師的要求與學習目標

> 學習目標已拆成 `content_objective`（內容目標）與 `language_objective`（語言目標），並成為學習單的 `content.objectives`；變數與帶入方式見「SIOP 目標」。下面是拆開以前的說明，`objective` 現在讀成 `content_objective`。

`request`（存在 `worksheets.request`）與 `settings.objective` 會送進這份學習單**每一次**模型呼叫：

- 新的 prompt（`worksheet_bloom_level`）有自己的變數 `{{teacher_request}}`、`{{teacher_objective}}`（沒有時是「（沒有）」）。
- 既有的 prompt（`worksheet_tasks`、`worksheet_warmup`、`worksheet_scaffolds`、`worksheet_exit_ticket`、`worksheet_template_section`）不必改：它們接在教材註記（`teacher_notes_for_ai`）同一段後面，各自一行「學習目標（教師寫的）：…」「教師的要求：…」。
- 兩者都列在工作的 `context`（「Manna 已帶入的資訊」），只顯示前 80 字。
- 要求裡有首頁寫的「英語程度 CEFR A1～C2」（#631，`cefr::stated_level`；只提到某個等級不算）時，出題、修改、做課堂活動與檢核的 prompt 在要求後面多接一段這個程度怎麼寫的說明（`cefr::for_prompt`）；存下的 `request`、`context` 列出的內容與學習目標草擬不變。
- 例外：判斷層次的 `worksheet_bloom_check` 不帶這兩者，讓判斷不受教師期待影響。

## 產生：閱讀理解題（`output = "comprehension"`）

`POST …/generate` 建立一輪兩個工作：`bloom`（所有層次的出題呼叫）與 `bloom_check`（判斷、重出與第二次判斷）。後者維持 `running` 直到新版本存好（`phase`「正在把結果組合成學習單」）。

**題數分配**（`worksheet::bloom::plan`）

- `bloom_counts` 有值：照它（值大於 0 的層次）。
- 否則：層次＝`bloom`（空的＝六個），總題數＝`question_count`（沒有時 8）。每個層次至少 1 題，其餘從低的層次開始依序輪流加（記憶、理解、應用、分析、評鑑、創造、再回到記憶…）。8 題六個層次＝2、2、1、1、1、1；12 題＝各 2。題數比層次少時總數照舊（#288：老師填幾題就出幾題）：從最淺到最深平均挑那麼多個層次，各 1 題（3 題＝記憶、分析、創造；4 題＝記憶、應用、分析、創造；5 題＝記憶、理解、分析、評鑑、創造），`reasons` 寫「題數：共 N 題，比層次少，所以從淺到深挑 N 個層次，各 1 題。」

**作答方式**：每個層次可用的作答方式＝該層次適合的作答方式 ∩ 教師勾的 `answer_formats`；交集是空的就用教師勾的；教師沒勾就用該層次適合的全部。

**每個層次一次呼叫**（`worksheet_bloom_level`，鷹架 `SC-WS-BLOOM`），依 Bloom 順序一個接一個（同時跑時，「理解」會重問「記憶」剛出過的題目），`WsJob.phase` 例如「正在出『分析』層次的題目」。`max_tokens` = 400 + 300 × 題數（1500–6000）。

- 輸入：用途（閱讀理解題）、層次的定義、英文題幹、可用的作答方式、題數、學校類型、班級特性、學習目標、教師的要求、加了段落代號（`[P1]`…）的教材、較低層次已經出好的題目（不要重複），以及教師註記（有勾「提供給 AI」時）。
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
- **產生設定**：閱讀理解題沒有暖身、Word bank（字詞表鷹架）和句型框架，設定頁也不顯示「產生設定」；學習單的 `settings.generation` 裡若有「加入暖身活動」「提供字詞表」「提供句型框架」（建立學習單時的預設，或先前選完整學習單時勾的），產生時不理會，`content.chosen.settings.generation` 也不列（`Output::unused_generation`），只留「顯示學習目標」等有作用的。學習單的 `settings` 原樣保留，改回完整學習單時照舊。設定頁選「閱讀理解題」時說明這一點，需要 Word bank 請改做完整學習單。

## 產生：`output = "tiered"`

見下一個大節「差異化學習單」：先照閱讀理解題出題（一般版），同一次再做基礎版與進階版。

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
| `FAKE_STEPS_COMPARE` | 逐層次的第 1 次呼叫（不是判斷後的重出）多一步「Join the two ideas with whereas.」，但那區沒有比較題 → 這一步被拿掉，修復呼叫只改寫這一步 |
| `FAKE_STEPS_OFF_TASK` | 每個層次的呼叫都只有兩步，第二步是「Find the names of the birds.」→ 拿掉會剩不到兩步，所以留著、寫進 `review`，存檔後 `notices` 有一行 |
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

prompt key：`worksheet_bloom_level`、`worksheet_bloom_check`、`worksheet_tasks`（第 2 版）。程式進入點：`worksheet::ai::start_generation`（`settings.output` 是 `comprehension`／`tiered` 時走 `worksheet::ai::levels`；`tiered` 之後接 `worksheet::ai::differentiate`）；題數分配、版本對應、不符的定義與 JSON schema 在 `worksheet::bloom`，檢查在 `worksheet::checks::evaluate_bloom_level`／`evaluate_bloom_check`。

## 備課對話（`0015_prep_bloom.sql`）

備課對話用上面的引擎做學習單，細節併入「Phase 2.6：備課對話」：

- 新的輪次 `comprehension`（`settings.output = "comprehension"` 的學習單，不用對話的版型）與 `kit`（教學套件：活動規劃＋差異化學習單，兩者都結束才不是 `running`；任何一個失敗是 `failed`，成功的部分保留）。
- 對話的出題選項 `options: { bloom?, question_count?, bloom_counts?, answer_formats?, objective? }`（建立與 PATCH 都可以給，用本節的驗證規則），和對話的「教師的要求」一起帶進對話做的每一份學習單（`settings` 的同名欄位與 `request`）；`objective` 也送進活動規劃。
- `prep_activity` 第 2 版：每一步多了 `bloom`（≤3，enum，依 Bloom 順序），prompt 多了 `{{teacher_objective}}`、`{{teacher_request}}`。
- 「接下來可以」沒有建議（`next = []`）：差異化學習單改在做好的學習單上做；舊的 `tiered` 輪次照舊打開。
- 教學套件下載：`GET /api/prep-sessions/:id/turns/:turn_id/kit?format=docx`，一份 DOCX：教學流程、每個版本的學生版、教師版（答案與 Bloom 標記）。
- 對話（`chat`）適用最新一份任何種類的學習單；改過的題目保留原本的版本（改版前的分層練習不會變成三個版本都有）。
- 資料：`prep_sessions.options`（JSONB，預設 `{}`）；`prep_turns.kind` 多三個值；`prompt_versions` 新增 `prep_activity` 第 2 版（第 1 版保留）。

---

# 差異化學習單

依 `docs/SIOP_DESIGN_RULES.md` 第三節。老師做好的學習單就是**一般版**，內容不動；「差異化學習單」這個動作只做**基礎版**與**進階版**，題數、順序、作答方式都相同（選擇題仍是選擇題）。Migration `0120_differentiate.sql`。

新的產生一律只做一般版：`settings.levels` 仍收得下，但不再決定任何事（班級特性提到程度落差也不再多做基礎版）。已經有多個版本的學習單照舊，重新產生其中一區沿用 `content.levels`。

## `POST /api/worksheets/:id/differentiate`

沒有 body，202 回 `WorksheetState`。

| 情況 | 回應 |
|---|---|
| 不是自己的學習單 | 404 |
| 有工作正在跑，或還沒產生過 | 409（沒產生過：「先把一般版做好，再做差異化學習單。」） |
| 一般版沒有任何題目 | 409「這份學習單還沒有題目。請先在任一區塊按「加一題」寫好題目，再做差異化學習單。」 |
| 沒有教材 | 400（和產生相同的訊息） |

- 工作步驟與進度的 key 是 `differentiate`，標籤「寫基礎版和進階版」，分批時有「第幾批／共幾批」。
- 完成後存成新版本（`source.cause = "differentiate"`，版本紀錄顯示「差異化學習單」），舊版本都在；送一則「學習單做好了」通知，記 `worksheet_differentiated`。不做圖片、不改 `settings`。可以再按一次重做。
- 模型呼叫全部失敗：工作是 `error`，不存版本。一部分失敗或檢查沒過：照樣存，沒做好的部分退回（題目與選項用一般版的、分享用通用句型），`content.notices` 各寫一行（例如「第 3 題的基礎版用字沒有做好，先照一般版。」）。

整份學習單沒有任何題目時（這個改版前由初稿檢核轉入的，題目都在作答指示裡），做兩版前先從老師寫的區塊讀出題目，讀法和轉入時一樣（見 docs/api/prep.md「初稿檢核：留在學習單旁邊」）；讀出的題目存進新版本，一般版之後照題目排印。有任何一題的學習單不會動。

## 三版差在哪裡

| | 基礎版 | 一般版（老師的版本） | 進階版 |
|---|---|---|---|
| 題目用字 | 短句、常用字，難字附中文 | 照原本的 | 較學術的用字 |
| 怎麼開始 | 2–3 個引導小問題 | 沒有提示時建議一個（只在編輯器） | 不提供 |
| 怎麼分享 | 簡單句型 | 沒有句型時建議一個（只在編輯器） | 較複雜的句型 |

三版問同一件事，不降低思考層次；開始與分享不透露答案；AI 不加克漏字與字庫（原有的填空題保留）。分享句型的招呼、感謝和邀請由程式加上，三版都有，輪完一輪才會重複（`sharing::share_frame`）；要說給別人聽的題目分行印，並有對方的回應（見「口頭分享的句型」）。語言目標指定的字詞（引號裡的字，或 because、so、as a result 等連接詞）列在基礎版與進階版的字詞表。兩版的區塊步驟只寫操作（讀題、作答、和誰分享）。

**要學生自己造句的題目**（#689）：單字學習單的 `write`、句型學習單的 `use`，或題目自己要學生造句（`differentiate::asks_own_sentence`：「Write your own sentence with …」「"waste": write a sentence about …」「Use the whole phrase "pay for" to write a sentence.」；「Answer in complete sentences.」不算）。三版的分享句型（一般版是建議）中間由程式寫，不用模型寫的，所以不會出現目標單字或寫好的句子：

| 版本 | 中間的句子 |
|---|---|
| 基礎版 | My sentence is \_\_\_. I wrote it because \_\_\_. |
| 一般版（建議） | My sentence is \_\_\_, and I wrote it because \_\_\_. |
| 進階版 | My sentence is \_\_\_. I wrote about this because \_\_\_, and it shows that \_\_\_. |

基礎版的幫助放在「怎麼開始」：模型寫 2–3 個幫學生想內容的問題，沒過檢查就用固定的兩個（Who is in your sentence?／Where are you, and what happens?），不另外提醒老師。

**基礎版的中文註解**（#689）：不論模型怎麼寫，都存成半形括號、前後各一個空格，例如「The badges (徽章) are …」（標點前不空格）；題目、選項、引導問題都一樣。單字學習單的註解全部拿掉（會說出單字的意思）；句型學習單緊接在句型固定字後面的註解也拿掉（會說明句型）。進階版沒有中文註解。

一般版的建議在編輯器裡逐題「加入」「不用」，或在版本分頁下方「全部加入」「全部不用」：只改一次內容、存成一版。匯出一般版時還有建議沒加入，匯出視窗會提醒（不擋匯出）。已經存好的差異化學習單不會重寫。

## 資料

```ts
interface WorksheetContent { /* … */ differentiated_from?: number }   // 做兩版時一般版的版本號
interface WsItem {
  /* …既有欄位… */
  suggested_start?: string;   // 一般版沒有提示時的建議；只在編輯器，不印
  suggested_share?: string;   // 一般版沒有句型時的建議；只在編輯器，不印
  tiers: WsItemTier[];        // 差異化後：基礎版與進階版各一份
}
interface WsItemTier {
  level: WsLevel;
  prompt?: string;            // 這個版本的題目；沒有就用題目本身的
  options?: string[];         // 只有選擇題：數量、順序相同
  start?: string[];           // 怎麼開始（基礎版）
  share?: string;             // 怎麼分享
  answer: string;             // 只在教師版
  /* 改版前的三版學習單另有 support_kind、model_sentence、support、word_bank、scoring */
}
interface WsSheetItem { /* … */ start?: string[]; share?: string }
```

投影（預覽、DOCX、PDF）每一版每一題：

1. 有這一版的 tier：題目與選項用 tier 的（沒有就用題目本身的；選項開頭存了自己位置的代號時不重複印），印 tier 的開始與分享；舊的支持照舊印。
2. 沒有 tier 而 `differentiated_from` 有值（例如之後才加的題目）：每一版都印題目自己的提示與句型。
3. 其他：照原本的規則。

標籤是「Start: 」（各行用一個空格接起來）與「Share: 」；一般版仍是「Hint: 」「Sentence frame: 」。題目下方依序是選項、Start、舊的支持、Share、作答空間。老師可以修改三版的每個部分。對話修改換掉題幹的題目不再有 `tiers`。

改版前的三版學習單再按一次：舊的一般版 tier 保留，基礎版與進階版換新的。

## 模型呼叫（`worksheet_differentiate`）

- 只送一般版：教材、學習目標、班級特性、教師的要求、這幾題的區塊（標題、作答指示、步驟）與題目（含一般版的提示與句型）。每次最多 5 題、盡量整區一起，依序呼叫；一區的題目分在好幾次時，每次都寫明這一區共幾題，步驟只由第一次成功的呼叫寫（之後的 schema 沒有 `steps`）；`max_tokens` = 600 + 700 × 題數（1500–6000）。鷹架 `SC-WS-DIFFERENTIATE`。
- 檢查（`worksheet::checks::evaluate_differentiate`）：每一題都有兩版；改寫保留人名、數字與空格、是英文（老師用中文寫的題目與選項要照樣是中文，翻譯題才不會寫出答案）；選項數相同；選項開頭抄來的代號（「(A)」）先拿掉再比對；引導問題 2–3 個、不含空格、不寫答案位置與答案；分享句型有空格，不含單字題引號裡的字，也不寫出大部分的答案；句型學習單 `practice`、`use` 有參考答案的題目，兩版的改寫不可以比一般版更接近答案（見「句型學習單」）；步驟寫的題數要等於這一區的題數（「all three prompts」）。沒過修復一次，仍不過的部分各自退回（題數不對的步驟只拿掉數字，例如「all the prompts」）。提示詞第 2 版：Migration `0131_differentiate_rules.sql`。
- `output = "tiered"`（教學套件的學習單）：`bloom`、`bloom_check` 之後接 `differentiate`，同一次做完；一般版先存一版，兩版另存一版，通知只送一次。

## 學生版只印 A／B／C（T0、T9）

```ts
interface WsSheet { /* …既有欄位… */
  version_code: string | null;   // 這個版本的中性代號 "A"／"B"／"C"（依學習單版本的順序）；只有一個版本時 null
  tiering_note?: string;          // 只有差異化學習單的教師版：分層說明
  design_reason?: string;         // 只有教師版：依班級特性安排的理由（#635）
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
- 編輯器與備課對話的預覽：學生版標示「Version A」，預覽的名稱是「A 版 學生版」；教師版照舊用程度名稱。版本分頁寫程度與代號（「基礎版（A）」，#538），**依代號排列**（A、B、C；#572），所以分頁的字母和紙本一樣依序，程度的順序則隨 `student_order`（例如「基礎版（A）／進階版（B）／一般版（C）」）。只有一個版本的學習單沒有分頁，畫面也不稱它「一般版」：Bloom 統計寫「Bloom 層次：共 13 題」、我的備課寫「已產生」、字詞檢核不顯示版本選單。

## 閱讀理解題的分步作答指示（R5）

- `worksheet_bloom_level` **第 2 版**（第 1 版保留）：不再寫一句 `instructions`，改寫 `steps`（2–5 個，依學生實際操作的順序，每個步驟一個陣列元素）與選填的 `example`（用不在學習單上的問題示範或部分完成的範例）；提示不可指出答案位置。
- 輸出 schema：`{ items: [正好 n 題] {…同第 1 版…}, steps: [2–5 × ≤150], example ≤300 }`。
- 區塊：作答指示由程式寫這個層次固定的一句介紹（`Bloom::intro`，例如理解層次「In this part, you will think about what the text means.」；照 0053 的介紹寫法，不寫做法、不指出段落），所以每一區都有作答指示（#533；在這之前產生的區塊作答指示是空的，照舊顯示）；步驟是程序鷹架（和完整學習單同樣印成「Step 1: …」）；範例是「作答示例」鷹架（學習單的所有版本）。步驟少於 2 個 → 修復一次，之後仍不夠時由程式寫步驟。寫出答案的步驟或範例拿掉。
- 讀到第 1 版的輸出（只有 `instructions`）時照舊：那一句放在 `instructions`，步驟由程式寫。

## 舊資料

- 改版前存的分層練習與三版差異化學習單照舊顯示、編輯與匯出（`support_kind`、`word_bank`、`scoring` 的支持）；教師版的分層說明也照舊印「只差在支持的多寡」，不印新的說明。
- 改版前存的閱讀理解題：區塊照舊印一句 `instructions`。

## 測試用假模型

`worksheet_differentiate`：兩版的題目是原題加一句開頭（人名、數字、空格不變），選項同樣加一個字；兩個引導問題、各版一段分享中段、一般版的建議、每區三個步驟。`FAKE_DIFF_BAD`：每一次呼叫第一題的基礎版題目是中文、只有一個選項與一個引導問題、分享沒有空格；進階版選項帶著代號，每區第一個步驟寫「all 99 questions」。`FAKE_BLOCK`：不回任何題目。

---

# 單字學習單

老師指定這次要教的字，Manna 做一份步驟固定、**只教這些字**的學習單（#642）。`output = "vocabulary"`，Migration `0123_vocabulary_sheet.sql`、`0132_exam_word_questions.sql`（#687）。版型不適用。

## 型別

```ts
interface WorksheetSettings {
  /* …既有欄位… */
  words?: string[];                 // 1–60 個英文單字或片語；沒有時 JSON 裡沒有這個欄位
  word_extras?: WordExtra[];        // 加選活動，依固定順序、去重；沒有時沒有這個欄位
}
type WordExtra = "synonyms" | "sorting" | "mind_map" | "relation_map" | "literal";   // 同反義、分類、心智圖、概念圖、本義和比喻義
type WordStep = "rate" | "guess" | "family" | "chunks" | "synonyms" | "sorting"
              | "mind_map" | "relation_map" | "literal" | "exams" | "write" | "share" | "rate_again";
interface WsBlock { /* …既有欄位… */ word_step?: WordStep; }   // 只有單字學習單的區塊有
interface WsJob { step: /* …既有… */ | "words"; }
```

- `words`：每個最多 40 個字元、4 個詞，只能是英文字母與空格、連字號、撇號（彎引號改直引號）；前後空白去掉、連續空白併成一個、不分大小寫去重（留第一次的寫法）。超過 60 個 →「一份最多 60 個字：每個字都要由 AI 寫題目，再多會做不完。請分成兩份。」（#687 起不再限制 12 個；網頁在超過 12 個字時提醒「學習單會比較長，也可以分成兩份。」，不擋）；不合格 →「「x」不是英文單字或片語。」。
- 沒有 `words` 就產生或重新產生 → 400「請先填這次要教的字。」。
- **`concept_map` 是心智圖的舊代號**（#687 以前叫「概念圖」）：`word_extras` 與 `word_step` 的 `concept_map` 照樣收，讀成 `mind_map`，下次存檔寫成 `mind_map`；資料庫裡的舊資料不改寫。舊學習單上那一區的標題（「Make a Concept Map」）不動，重新產生那一區時才改成「Make a Mind Map」。新的概念圖代號是 `relation_map`。

## 步驟

全部是 `kind = "activity"` 的區塊，標題「Part A · …」。學生版全是英文。

| `word_step` | 內容 |
|---|---|
| `rate` | 自評表：列是這些字，三個空欄 |
| `guess` | 每個字一題（#687）：引用一句話，問「Which word helps you guess what … means here?」，3 選 1 的選項都是那一句裡的字，其中一個是線索，再自己寫意思。答案是線索字；每個線索為什麼有用寫在這一區的 `teacher_notes`（一個字一行，上限 20000 字）。程式決定選項順序，同一份學習單固定。沒有合格的線索字就改成開放題「What does … mean here? Which words helped you?」。以前做好的（選意思）照舊印，重新產生這一區才會換；區塊的 `vocabulary` 是這次的字（`vocabulary_at_end = true`，字詞表印在最後，只印英文解釋） |
| `family` | 詞族框與字形題；只有詞典確認有詞族的字，都沒有就沒有這一區 |
| `chunks` | 先讀片語，每個片語有一句例句，再把要教的字配到片語的空格裡（見下面「片語」）。每個字都沒有片語就沒有這一區 |
| `synonyms`／`sorting`／`mind_map`／`relation_map`／`literal` | 老師加選的活動（見下面「加選活動」） |
| `exams` | 老師勾選、沒有當成例句的真實例句（見「例句：歷屆試題、日常短句、文章、文學」）；沒有就沒有這一區 |
| `write` | 每個字一題造句（示範句只在教師版） |
| `share` | 選兩個字和同學口頭分享（沒有書寫行；分享句型一個字一行，只教一個字時是一個） |
| `rate_again` | 再自評一次，加一題「最想再練哪個字」 |

自評表、字詞表、造句題和 `settings.words` 一定是同一份清單：某個字或某次呼叫沒有做好，只是那個字在有問題的活動裡缺席，`content.notices` 說缺什麼。課文沒有的字，或課文那一句沒有線索可以猜意思時，由 Manna 寫例句（印「（AI 編寫）」），並告訴老師；老師勾選的真實例句不會被換掉。學習目標由程式寫一條。不寫暖身、Exit ticket，不呼叫評審，不配圖。

## 產生

工作步驟 `words`（進度「準備每個字的練習」，有加選活動時再加 `word_extras`「加上你選的活動」）。`vocab_sheet_words`：每 4 個字一次呼叫、同時最多 3 個；勾選需要模型的活動時，合併為一次 `vocab_sheet_extras` 呼叫；`vocab_sheet_phrase_check`：片語有 3 個以上時一次。檢查在 `worksheet::checks::vocab_sheet`，組裝在 `worksheet::assemble::vocab_sheet`。

### 加選活動（#687，Migration `0133_extra_activities.sql`）

| 代號 | 名稱 | 印在學習單上 |
|---|---|---|
| `synonyms` | 同反義 | 老師確認後，分別用相似字和相反字的字框作答 |
| `sorting` | 分類 | 把字分到意思清楚的類別 |
| `mind_map` | 心智圖 | 「Make a Mind Map」：主題在中間，整理同一個主題的字（圖像組織 `mind_map`） |
| `relation_map` | 概念圖 | 「Make a Concept Map」：3–6 條關係，每條是「字 ─連接詞▶ 字或簡短的想法」（圖像組織 `concept_map`）。學生版給左邊的字和一框連接詞，自己選連接詞、填右邊；接著把圖念成完整的句子（不用寫），學生版的示範句和這次的字無關，教師版的答案是第一條關係的句子 |
| `literal` | 本義和比喻義 | 「Literal and Metaphorical Meanings」：每字一題，先讀 A、B 兩句並各判斷是本義或比喻義，再寫出兩者有什麼相通的地方。教師版列出答案及相通點。 |

**本義和比喻義**由 `worksheet::examples::literal` 查表，不呼叫模型。每個單字依老師輸入的順序核對 [Open English WordNet 的義項配對表](../../research/literal/README.md)。先用「找例句」語料庫中已核對語意的原句並附出處。某個義項沒有適合的原句、原句被隱藏或已移除時，那一句才改用事先由 AI 編寫並校對的備用句，印「（AI 編寫）」。沒有核對過常用比喻義的字會略過，`content.notices` 列出略過的字。全部略過就不做這一區。單獨加入時若沒有可用的字，原版本保留，進度會說明原因。

其餘活動合併成一次呼叫（`vocab_sheet_extras`）。檢查在 `worksheet::checks::vocab_extras`，組裝在 `worksheet::assemble::vocab_extras`：

- **分類**：每個字一類、一句理由，真的說得通時再加另一個可以放的類別。Things、Other、Words、詞性（Nouns、Actions）這種說不出內容的類別名稱，或一半以上的字都有兩類可放 → 再問一次；還是這樣就照用，類別名稱的部分用 `content.notices` 請老師自己改。有字可以放兩類時，學習單多一題「Write one reason for each group.」，教師版列出「Also accepted: …」和理由。
- **概念圖**：左邊或右邊要有一個要教的字，一個框裡最多一個；連接詞 1–3 個字、不含要教的字；整句 12 個字以內；同樣兩個字只留一條。不合的關係拿掉，剩不到 3 條才再問一次。
- **共同主題**：勾了心智圖或概念圖時，模型先回答這些字有沒有共同主題（`shares_topic`、`topic`）。沒有就不做這兩張圖，`content.notices` 寫「這些字沒有共同的主題，這次沒有做心智圖。」（概念圖同）；這不算失敗。
- 某個活動沒做好：`content.notices` 寫「…沒有產生成功，可以在「加選活動」再加一次。」。

介面：「可以開始了」和設定頁直接列出五個活動（都可以不選），每個一句說明。同時勾分類和心智圖時提醒「這兩個活動內容相近，可以只選一個。」；材料是整個詞彙題或字彙題大題時，在兩張圖下面提醒字之間可能沒有共同主題。兩個提醒都不擋。

#### 同反義字的教師確認（#687，Migration `0136_synonym_review.sql`）

選擇「同反義」後，Manna 依教材中單字的用法建議相似字和相反字，每類至多兩個。建立、加選或重新產生都先在編輯器顯示候選清單，學生版和教師版都不印。舊版已經產生的題目保留原樣。

- 待確認區塊為 `word_step = "synonyms"`、`enabled = false`，`items` 和 `scaffolds` 為空。`synonym_review` 每個字一筆，包含 `word`、`meaning_zh`、`context`、`level`、`similar` 和 `opposite`。兩組候選字各含 `word`、`meaning_zh`、`level` 和 `verified`。
- `level` 取自 Manna 的大考中心字表。優先顯示不高於目標字級數的常用字，未收錄的字排在最後並以 `null` 表示級數。
- `verified` 由程式核對 [Open English WordNet](https://en-word.net/) 中兩字的關係。字典查得到的關係可能屬於其他詞義，中文解釋和課文用法仍由老師核對。查不到的 AI 建議也可由老師採用。資料來源為 Princeton WordNet 和 Open English Wordnet 團隊，依 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) 授權。
- 老師可為每個字各勾選或自填一個相似字和一個相反字，未選就不出題。選「加入勾選的字」後清除 `synonym_review` 並啟用區塊，透過既有學習單編輯儲存。兩類字分框、分表，答案只印在教師版。選「略過同反義」會移除這個待確認區塊。

#### `POST /api/worksheets/:id/word-extras`

做好的單字學習單再加活動（結果頁的「加選活動」→「加入」）。

```ts
{ extras: WordExtra[] }   // 要加的；已經在學習單上的略過
```

回 202 與學習單狀態（同重新產生單一區塊，之後輪詢）。

- 只做這幾個活動（用這份學習單產生時的字。只加本義和比喻義時不呼叫模型，版本來源的 `interaction_id` 為 `null`），工作步驟是 `words`，`block_id` 是 `add:sorting,relation_map` 這樣的記號。
- 做好後放到固定順序的位置：緊接在它前面最近的一個步驟後面；老師自己加的區塊不動。所有「Part A · …」的字母重排，其他內容都不改。存成**一個**新版本（`source.cause = "add_activities"`，版本紀錄顯示「加入活動」），可以用版本紀錄還原。活動加進 `settings.word_extras` 與 `content.chosen.settings.word_extras`，之後整份重新產生時也有。用量紀錄 `worksheet_activities_added`。
- 新區塊每次有自己的 id，刪掉後再加的不接舊的那一區的紀錄。差異化學習單：新的一區三版都有、題目相同。
- 一個都沒做成：學習單不變，進度的步驟是 `failed`，寫出原因。
- 400：「只有單字學習單可以加選活動。」「請先勾選要加的活動。」「你選的活動已經在學習單上了。」（關掉的區塊也算在學習單上。）409：「學習單正在產生，等它做完再加活動。」

**重新產生單一區塊**：`rate`、`share`、`rate_again`、`literal` 由程式重建（不呼叫模型，版本原因是 `edit`，`action = "rebuild_word_step"`）；其他區塊重跑對應的呼叫。用的字是這份學習單產生時的字（`content.chosen.settings.words`），所以各區的字一直一致；設定裡後來改的字，要重新產生整份才會用到。已經做成差異化學習單的，新的一區三版都有、題目相同。

**差異化學習單**：`rate`、`share`、`rate_again`、`literal` 和 `chunks` 的配對題三版相同；其他題目照常做三版，基礎版加的中文註解會拿掉。

### 片語（#687，Migration `0134_word_phrases.sql`）

Part D「Words That Go Together」。檢查在 `worksheet::checks::phrases`，組裝在 `worksheet::assemble::vocab_phrases`。

**片語從哪裡來**

- **先找教材**：詞彙題先把正解填回題幹。`vocab_sheet_words` 逐字抄出教材裡連續 2–6 個字（`collocation`），再寫成可以重複使用的形式（`collocation_form`），例如「devoted himself to」寫成「devote oneself to」。程式核對：形式裡的每個字都是抄來的字的變化，順序一樣，可以少、不能多；只有 `oneself`、`one's`、`someone`、`something` 可以代替原文的字。形式不合格就用抄來的原文。
- **教材沒有，找語料**：從「找例句」的句子（`worksheet::examples`，不含已隱藏的）數含有這個字、連續 2–4 個字的說法，至少要在三篇不同的文本出現，再依次數和搭配的字常不常見排序，取第一個，例句也取自語料。不呼叫模型。
- 還是沒有：這個字不放進這一區，`content.notices` 告訴老師可以自己補。不請 AI 編。

**印在學習單上**

- 片語清單是這一區的鷹架，標題「Phrases」，一行一個：「片語 — 例句」。語料的例句後面一定印出處（不看「加入來源註記」），`teacher_notes` 寫哪些字的片語不是出自教材，並列出出處。一框最多 3000 字，再多就接一框「More phrases」。
- 清單後面是配對題：一組 3–8 個空格，字多就分成幾組，選項是這一組要教的字。解答寫字不寫代號（「1 → devote, 2 → waste」）。
- 一格只能有一個答案。`vocab_sheet_phrase_check`（鷹架 `SC-VOCAB-PHRASES`，全部的組一次呼叫）列出每一格還能填哪些字，程式再查語料裡有沒有那樣的說法。還能填別的字的片語只留在清單，`content.notices` 說是哪些字。
- 一組剩不到 3 個就不出那一組。都沒有配對題，或檢查沒有成功時，只印清單，學生做的是「Read each phrase aloud with your partner.」。

**之後的修改**

- 老師直接改清單的文字（一行一個，可以加、可以刪），配對題的空格、選項、解答也都可以改。清單和配對題各自獨立，改了一邊，另一邊不會跟著改；出處是例句後面的文字，也不會自己消失。
- 和 Manna 對話、逐區修改時，不能改寫有出處的例句（見「例句」的「印在學習單上」）。
- 以前做好的「Use the whole phrase … to write a sentence.」照舊，重新產生這一區才會換。

### 教材是考卷時（#687）

`worksheet::exam_items` 從教材段落找出詞彙題：題幹剛好一個空格（`__` 以上），後面是 (A) 起連續的 3–5 個短選項（1–4 個英文字）。選項可以接在題幹後面、在下一段，或分成好幾段；題號和「( C )」不算題幹。兩個空格的題目、題組的選項、選項庫、閱讀題都不是。

- `exam_word_answers`（鷹架 `SC-EXAM-ANSWERS`，每次最多 20 題）請 AI 選出正解，程式只收題目裡有的選項。請求裡沒有老師或班級的資料，所以挑字時答過的題目，產生學習單時會用到閘道的快取。
- 教材改成這樣讀：答出來的題目變成填好正解的完整題幹；沒答出來的題目和所有選項都不讀。存起來的教材不變。
- 挑字和產生學習單都用這個讀法。單字的例句是整題題幹（兩句也一起）；有空格或選項的句子不當例句。
- 有一批沒有答出來（逾時、AI 沒開）只少了那幾題，其他照做；`message` 或 `content.notices` 說少了幾題。例句取自詞彙題時，`content.notices` 提醒老師答案由 AI 判斷。

## `POST /api/word-suggestions`

「請 Manna 從文章挑」。另有 `count?: number`（要挑幾個字，1–30，沒給是 8；超出 → 400「要挑的字數要在 1 到 30 之間。」）。其他請求欄位與錯誤同 `POST /api/objective-drafts` 的 `material_id`／`material`／`paragraph_ids`／`class_id`／`request`（沒有教材 → 400「挑單字需要教材：請上傳檔案、從教材庫選，或貼上課文。」）。

```ts
{
  status: "shown" | "error" | "timeout" | "disabled" | "blocked";
  message: string | null;
  words: { word: string; level: number | null; pos: string; sentence: string; reason_zh: string }[];
}
```

候選字由程式依大考中心字表從課文找第 3 級以上的字（沒有字表時取較長的字；最多 30 個，或 `count` 的三倍），模型從中剛好挑 `count` 個（prompt `word_suggestions`）。候選不比 `count` 多：全部列出、不呼叫模型，`reason_zh` 是 `""`；比 `count` 少時 `message` 是「適合的字只找到 6 個，比你要的 10 個少。」。教材有詞彙題時，正解（單字、第 3 級以上）排在最前面，而且一定會挑進來（老師寫了自己的要求時由模型決定）；正解夠 `count` 個就只從正解挑；`message` 另外說「詞彙題的正解由 AI 判斷，請看過句子再勾選。」。`reason_zh` 最多 30 個全形字（英文不算），太長就請模型重寫，還是太長就停在標點，不切斷句子；`POST /api/pattern-suggestions` 的理由也一樣。一個都沒有：`words = []`，`message`「這篇文章找不到適合教的字，請自己填。」。用量紀錄 `words_suggested`，不含課文文字。

## 詞族資料

詞族只採詞典確認的字：**MorphyNet**（英語衍生詞資料），授權 **CC BY-SA 3.0**；隨程式附的檔案 `api/data/word_families.txt.gz` 依同一授權。有匯入大考中心字表時，只留字表裡的字。

單字學習單 Part C（#687）每個字各用一個可修改、刪除與復原的鷹架。拆字依據 [Wiktionary 離線資料](../../research/word-parts/README.md)（CC BY-SA 4.0），收錄可核對的拉丁字根。沒有可靠拆法時只列詞族與詞性。預覽與 PDF 以粗框標出字根。舊的純文字鷹架仍依原文顯示。

---

# 句型學習單

老師指定一個英文句型並確認它的規則，Manna 做一份步驟固定、只教這個句型的學習單（#642）。`output = "pattern"`，Migration `0124_pattern_sheet.sql`；規則寫成句子、錯句（#690）是 `0129_pattern_rule_sentences.sql`。版型不適用。

## 型別

```ts
interface WorksheetSettings {
  /* …既有欄位… */
  pattern?: WsPatternAsk;           // 沒有時 JSON 裡沒有這個欄位
}
interface WsPatternAsk {
  pattern: string;                  // ≤ 120 字元
  examples: string[];               // 課本例句，0–8 句，每句 ≤ 200
  form: string;                     // 形式、意思、用法：英文，各 ≤ 200
  meaning: string;
  function: string;
  approach: "discover" | "rule_first";   // 自己找規則（預設）／先看規則再練習
}
type WsPatternStep = "read" | "look" | "find" | "rule" | "check" | "practice" | "use" | "share";
interface WsBlock { /* …既有欄位… */ pattern_step?: WsPatternStep; }   // 只有句型學習單的區塊有
interface WsSheet { /* …既有欄位… */ last_page?: WsSheetBlock; }        // 自己找規則的規則頁
interface WsJob { step: /* …既有… */ | "pattern"; }
```

儲存時只整理空白、丟掉空的例句、檢查長度和句數（400「句型最多 120 個字元。」「課本例句最多 8 句。」「每一句課本例句最多 200 個字元。」「每一欄最多 200 個字元。」），欄位可以是空的。產生或重新產生時才要求：沒有含英文字母的句型 → 400「請先填這次要教的句型。」；規則三欄有空的 → 400「請先確認句型的形式、意思和用法。」。

## 步驟

全部是 `kind = "activity"` 的區塊。學生版全是英文，只有 Manna 寫的例句後面有「（AI 編寫）」，差異化後的基礎版難字附中文。

| `pattern_step` | 內容 |
|---|---|
| `read` | 讀課文裡用到句型的句子，每句一題「在說什麼」；沒有找到時改用課本例句或 Manna 寫的，並在 `content.notices` 告訴老師。指示語依句數用單數或複數。「(Paragraph n)」只在學生自己數得到時印（`Material::countable_no`）：用的是整份教材、不是考卷，而且從第一段到那一段都是正文（8 個字以上、有句尾標點），前面沒有標題、圖說或題目；`paragraph_ids` 不受影響 |
| `look` | 編號例句 4–6 句（課本、課文、Manna 寫的，依此順序，出處由程式判定；課文的句子只收 Manna 指出、而且真的在課文裡、有固定字的，因為只有固定字不代表用了這個句型），最後一句是錯句「✘ Not correct: …（AI 編寫）」（只有自己找規則），指示語是「Sentences 1–5 are correct. The last one is not. What is missing?」 |
| `find` | 3–4 個引導問題（有錯句時，一題問最後一句少了什麼），再用表格自己寫 Form／Meaning／When we use it（只有自己找規則） |
| `check` | 2–3 題理解檢查 |
| `practice` | 有引導的練習（選擇、完成句子、改寫） |
| `use` | 一題和課文有關、一題和自己有關 |
| `share` | 選一句自己寫的句子和同學口頭分享（句型：句子、意思、為什麼寫） |
| `rule` | 老師確認的規則。自己找規則：標題「The Rule」、沒有字母，印在最後一頁，規則下面是「Correct and Not Correct」：✔ 原本的例句、✘ 錯句、Why；先看規則再練習：`read` 之後，附例句。「When we use it」一定印成句子：`function` 是片語時由程式補成「We use this pattern to …」或「We use this pattern when …」，`form`、`meaning` 照老師寫的印 |

自己找規則的順序是 `read`、`look`、`find`、`check`、`practice`、`use`、`share`、`rule`；先看規則再練習是 `read`、`rule`、`check`、`practice`、`use`、`share`。學習目標由程式寫一條（`I can use "<pattern>" to …`，接 `function` 裡「We use this pattern to」後面的字；接不上時寫 `in my own sentences`）。不寫暖身、Exit ticket、字詞表，不配圖，不呼叫評審。標題 `<教材標題>: Sentence Pattern`，檔名 `<教材標題> 句型學習單`，都不含句型。

## 自己找規則

以產生時的 `content.chosen.settings.pattern.approach` 為準，之後改設定不影響。

- 規則區塊不在 `sheet.blocks` 裡，放在 `sheet.last_page`；預覽、DOCX、PDF 把它印在所有內容（含字詞表、「列印時附上課文」的課文）之後、換頁。老師在編輯器裡移動它不影響。
- 學生版不印學習目標；教師版一定印。
- 最後一頁之前，學生看到的文字不可以出現句型、形式、句型的文法名稱或 `S + V` 這類代號（例句除外）。產生、單區重新產生、差異化、和 Manna 對話改學習單、逐區修改都用同一個檢查（`worksheet::checks::pattern_leak`）。Manna 要做的改動會說出來時不套用：「這樣改會先告訴學生句型，和「自己找規則」的做法衝突。可以改在「The Rule」那一頁寫。」。老師自己打的字不擋。

## 產生

工作步驟 `pattern`（進度「準備句型的例句和練習」），一次呼叫 `pattern_sheet`（沒通過檢查時修正一次）。檢查在 `worksheet::checks::pattern_sheet`，組裝在 `worksheet::assemble::pattern_sheet`。

**錯句**：把學習單上的一句例句拿掉句型的關鍵部分，其他字不動。程式自己找出它來自哪一句（`checks::pattern_sheet::made_from`）：不計大小寫和標點，錯句的字要按順序全部在那一句裡，少 1 到 5 個字，句型有固定字時至少少一個固定字，固定字有兩個以上時至少留下一個（全部拿掉常會變成正確的句子）；說明 `contrast_point` 最多 25 個字。修正一次後仍不符合，這份學習單就沒有錯句，`content.notices` 告訴老師。`content.chosen.pattern_memo` 記 `contrast`、`contrast_point` 和來源例句 `contrast_from`（#690 以前的學習單沒有這個欄位：那時的對照句可能是正確的句子，所以照舊印「Different: …」，不標 ✘；重做 `look` 才會有新的錯句）。

呼叫失敗時仍做出學習單（課本的句子，句型有兩個以上固定字時加上課文裡有這些字的句子，固定的引導問題、規則、分享），`content.notices` 說缺什麼；缺的區塊可以按「重新產生」。

**重新產生單一區塊**：`read`、`rule`、`share` 由程式重建（版本原因 `edit`，`action = "rebuild_pattern_step"`），其他重跑一次呼叫、只取那一區；沒有可用的內容就保留原本的。用的是 `content.chosen.settings.pattern`。`look` 重做後錯句換了，規則頁的例句、錯句和說明跟著換（老師改過的不動；原本沒有的會補上）。

**差異化學習單**（#689）：

- `practice`、`use` 的題目送給模型改寫。基礎版保留中文註解。改寫不可以比一般版的題目更接近參考答案。有下面任一種情況就請模型修正一次，仍不符合就用一般版的題目，`content.notices` 告訴老師：
  - 用了一般版的題目沒有、答案要用的句型固定字（`checks::pattern_words::fixed_words`）。to、that、so 這類常用字，要前面或後面的字也和答案一樣才算。
  - 和答案連續相同的字，比一般版的題目多 3 個以上。
- `read`、`find`、`check` 的題目三版用字相同、不送給模型（真實的例句不能改寫）。「怎麼開始」「怎麼分享」由程式依步驟和題目寫（`differentiate::fixed_help`）：基礎版有兩個引導問題和分享句型，進階版有分享句型，一般版是建議。老師改成選擇題或是非題的題目，分享句型是「I chose \_\_\_. My reason is \_\_\_.」。這些句子不說出句型、規則或答案。
- `read`、`look`、`find`、`check` 沒有步驟時，兩版各加三個固定的操作步驟；老師自己寫了步驟，三版都印老師的。
- `rule` 不是題目，什麼都不加。`share` 也不加：它唯一的題目就是和同學分享，三版已經有同一個句型（見「口頭分享的句型」）。
- 老師挑的考題（在 `practice`）照原文印、不送給模型，「怎麼開始」「怎麼分享」也由程式寫（`differentiate::fixed_help`）。

## `POST /api/pattern-suggestions`

「請 Manna 從文章挑」。請求欄位同 `POST /api/word-suggestions`（沒有教材 → 400「挑句型需要教材：請上傳檔案、從教材庫選，或貼上課文。」）。

```ts
{
  status: "shown" | "error" | "timeout" | "disabled" | "blocked";
  message: string | null;
  patterns: { pattern: string; sentences: string[]; reason_zh: string }[];   // 2–3 個
}
```

`sentences` 一定逐字出自課文：找不到的句子、沒有句子的句型都拿掉。一個都沒有時 `message`「這篇文章找不到適合教的句型，請自己填。」。prompt `pattern_suggestions`，用量紀錄 `patterns_suggested`，不含課文文字。

## `POST /api/pattern-rule`

請求：`material_id`／`material`／`paragraph_ids`／`class_id`、`pattern`、`examples`（課本例句）。

```ts
{
  status: "shown" | "error" | "timeout" | "disabled" | "blocked";
  message: string | null;
  form: string; meaning: string; function: string;   // 完整的英文句子，各 ≤ 200
  article_sentences: string[];   // 逐字出自課文、含有句型的固定字
  in_article: boolean;           // article_sentences 是否非空
}
```

課文沒有這個句型時 `message` 是「這篇文章裡沒有這個句型，會改用你貼的課本例句。」，沒有貼例句時「這篇文章裡沒有這個句型，你也沒有貼課本例句，例句會由 AI 編寫。」。三欄都要是完整的句子（開頭大寫、句尾有標點），`function` 用「We use」開頭，而且不能和 `meaning` 說同一件事；不符合時請模型重寫一次，還是不符合就由程式補成句子（`checks::pattern_rule`）。prompt `pattern_rule`，用量紀錄 `pattern_rule_asked`。

---

# 例句：歷屆試題、日常短句、文章、文學

單字學習單和句型學習單可以放老師勾選的真實例句（#643、#674）。「找例句」一次找四欄，同一套比對程式、同一個勾選清單；搜尋、原文和出處全部由程式處理，不呼叫模型。

| 欄（`shelf`） | 老師看到 | 資料集（`source`） |
|---|---|---|
| `exam` | 歷屆試題 | `exam`：平台教材裡的學測／統測英文試卷 |
| `daily` | 日常短句 | `tatoeba`（Tatoeba） |
| `articles` | 文章 | `gum`（GUM）、`global_voices`（Global Voices）、`voa`（VOA Learning English） |
| `stories` | 文學 | `gutenberg`（Gutenberg 的公有領域英文書） |

歷屆試題以外的句子隨程式打包（`api/data/example_sentences.tsv.gz`），授權、來源和挑選方式見 [`research/example-corpora/README.md`](../../research/example-corpora/README.md)。伺服器啟動時在背景讀進記憶體並建字的索引（程式：`worksheet/examples/corpus.rs`）；資料庫只存隱藏了哪些句子。

## 型別

```ts
type Source = "exam" | "tatoeba" | "gum" | "global_voices" | "voa" | "gutenberg";
type Shelf = "exam" | "daily" | "articles" | "stories";
interface Credit {
  site: string;                     // 「Tatoeba」「Wikinews」「OpenStax」「Global Voices」「VOA Learning English」，其他是網址的主機名稱（去掉 www.）
  title: string | null;             // Tatoeba 是 null
  author: string;
  url: string;
  licence: string;                  // "CC BY 2.0 FR"｜"CC BY 2.5"｜"CC BY 3.0"｜"CC BY 4.0"｜"Public domain"
  licence_url: string | null;       // 公有領域是 null
  attribution: boolean;             // 授權或網站要求寫出處
}
interface RealExample {
  source: Source;
  material_id: number;              // exam：那份試卷；其他 0
  key: string;                      // exam：""；`tatoeba:<id>`、`<source>:<文件>:<行>`（gum 的文件是 `GUM_news_clock`，global_voices、voa 是文章編號，gutenberg 是電子書編號）
  text: string;                     // 原文
  kind: "sentence" | "question";    // question：整題含選項（只有 exam）
  blank: boolean;                   // 句子裡有要填的空格（只有 exam）
  label: string;                    // 出處：「114 統測」，或語料的出處註記（見下）
  no: string;                       // exam：「第 12 題」「第 31–34 題」或 ""
  word: string | null;              // 為哪個字挑的；句型是 null
  note: boolean;                    // 「加入來源註記」
  credit: Credit | null;            // exam：null
}
interface WorksheetSettings { /* … */ real_examples?: RealExample[]; }   // 沒有時沒有這個欄位
// WordStep 多了 "exams"；句型的 ExampleSource 多了 "exam" 和 "corpus"，PatternExample 多了 label?: string（只有要印出處時）
```

語料句子的 `label`（老師要註記時印的字）：

- Tatoeba：`CK, Tatoeba #1276, CC BY 2.0 FR`
- GUM：`作者, “標題”, 網站, CC BY 4.0`；作者就是網站名（Wikinews）時不寫作者；超過兩位（依逗號與「 and 」分）寫 `第一位 et al.`；公有領域寫 `public domain`。
- Gutenberg：格式同 GUM，例如 `Lewis Carroll, “Alice's Adventures in Wonderland”, gutenberg.org, public domain`（網站故意寫網址，Project Gutenberg 這個名稱是商標）。
- Global Voices：網站要求附短網址，`作者, “標題”, Global Voices (globalvoices.org/?p=832660), CC BY 3.0`；`credit.url` 仍是資料檔裡的完整網址。
- VOA Learning English：網站要求註明出處，`“標題”, VOA Learning English (learningenglish.voanews.com/a/7040276.html), public domain`（作者就是網站名，不寫）；雖然是公有領域，`attribution` 仍是 true；`credit.url` 是資料檔裡的完整網址。

用戶端只送 `{ source?, material_id?, key?, text, word?, note? }`（沒有 `source` 就是 `exam`，舊的勾選和舊版用戶端照舊）：`POST /api/prep-sessions` 與 `PATCH` 的 `options.real_examples`、`POST`／`PUT /api/worksheets` 的 `settings.real_examples`（整份取代；沒有這個欄位＝不改）。伺服器用試卷或 `key` 找到一字不差的那一句、確認它符合那個字或句型，自己填出處；用戶端說的出處一律不採用。找不到（含隱藏的句子）→ 400「有例句找不到原文了，請重新找一次。」。

同一筆＝`source`、`material_id`、`key`、`text`、`word` 都相同（`note` 不算）。已經存好的直接沿用、只換成新的 `note`，考卷刪掉或句子隱藏也不擋儲存。句型最多 6 句、單字合計最多 20 句，不分來源（400「最多選 N 句例句。」）；重複的、字已經不在清單裡的直接丟掉；換了句型又沒有送 `real_examples`，舊句型的句子也丟掉。舊資料沒有 `key`、`note`、`credit`，讀出時是 `""`、`false`、`null`。

## `POST /api/example-sentences`

取代原本的 `/api/exam-sentences`。請求：`{ "words": [...] }`（1–60 個）或 `{ "pattern": "so … that" }`（≤ 120 字元），只能一種（400「請先填要教的字或句型。」）。

```ts
interface ExampleResults {
  message: string | null;           // 句型沒有固定字（「S + V + O」）時，groups 是 []
  groups: {
    word: string | null;            // 依問的順序一字一組；句型只有一組，word = null
    shelves: {                      // 一定四欄，依序：exam、daily、articles、stories
      shelf: Shelf;
      message: string | null;       // 只有 exam：「平台教材裡還沒有學測或統測的英文試題。」
      more: number;                 // 沒列出來的
      hits: ExampleHit[];           // 最多 24
    }[];
  }[];
}
interface ExampleHit {
  source: Source; material_id: number; key: string; text: string;
  parts: { text: string; hit: boolean }[];   // 接起來就是 text
  kind: "sentence" | "question"; blank: boolean;
  label: string; no: string; credit: Credit | null;
  level: number | null;             // 語料：句子裡的字在大考中心詞彙表的最高級（1–6）；沒有詞彙表或一個都查不到是 null
  before: string | null;            // gum、global_voices、voa、gutenberg：前一句；遇到沒收進檔案的句子就停
  after: string | null;
}
```

- 用量紀錄 `example_sentences_searched` 只記數量：幾個字、是不是句型、每一欄找到幾句。
- **語料三欄**：詞形、詞族、片語和句型的比法和試題相同。排序：字本身先於詞族（句型打的字先於變化形），再依資料檔的排名（0 最好），再依固定順序（Tatoeba 依編號；其他讓每篇文章、每本書輪流各出一句，免得一本書占滿）。同一欄字母相同的句子只列一次。只找得到例句（檔案的 `T`、`S` 行），前後文不算命中。

### 歷屆試題一欄

- **試卷**：平台教材、用途是教材、分類「學測英文」或「統測英文」、文字可讀。標題、檔名或標籤有 答案、解析、詳解、指引、特色、說明、詞彙、答題卷、答案卷、評分、級分、統計、參考試卷、研討、意見、反映 的不算；其餘要有 試題／試卷，或內容看起來是考卷。年度（80–199）依序看標題、檔名、標籤、內文開頭的「114 學年度」，沒有年度就不用。
- **同一份考卷**：標題、檔名或標籤有「外語群」的統測另標「統測外語群」（和共同科目是兩份考卷，同一句兩邊都列）。同一個標示有不是 OCR 讀的那一份時，OCR 讀的那份不搜（OCR 會漏題號、移動空格）。
- **題組**：「第 21–24 題為題組」或「▲ …第21 － 24題…」（只認 ▲、△；寫單選題、多選題、每題的行不算）。偶數頁、奇數頁各自重複的頁首頁尾和「第 N 頁 … 共 N 頁」不算內文。
- **空格**：Word 檔的底線空格見 `docs/api/knowledge.md`「文字擷取與段落」。PDF 短文裡沒有底線、只印題號的空格，按題號順序認出來寫成 `__21__`；篇章結構（選項一半以上是句子）的空格代表整句，直接拿掉。
- **原文**：讀卷時把 PDF 的合字（「ﬁ」「ﬃ」等，U+FB00–U+FB06）換回字母、去掉軟連字號和零寬字元；回傳、儲存和比對都用這份文字。
- **克漏字**：只有 (A)–(D) 的題目，配上同一題組短文裡有那個空格的句子（「People would 3 the umbrella every day. (A) carry … (D) sell」），就能單獨使用、拆成選擇題；沒有題號時，只有選項組數等於空格數才按順序配。配不出來的照原樣。已經在題目裡的短文挖空句不再另列。
- **選項庫、篇章結構**（沒有題幹，選項到 (L)）：選項本身是完整句子時，命中的是那一句（不含代號）；否則單字命中整組。
- **單字**：任何詞形，或同一詞族（waste → wasteful）；片語要連在一起。只有選項裡有 → 整題。題幹有空格 → 整題。
- **句型**：固定字要照順序，被 S、V、adj.、… 分開的幾段之間至少 1 個字（… 、子句、主詞最多 25，其他最多 8），同一段的字要相鄰（「found that」不會找到「found out that」）。兩段之間只有 adj./adv. 時，中間要有形容詞或副詞。整題顯示的題目（對話、好幾句的題幹）也一樣，固定字要在同一句、同一個人說的話裡。
- **排序與上限**：字本身先於詞族、句型打的字先於它的變化形（搜「found that」時「find that」排後面）；完整句子、整題、挖空句；年度新的在前。每個字、每個句型在每一欄最多 24 筆。同一句只出現一次（PDF 和 Word 版的同一份考卷算同一句）。
### 試題索引

考卷的句子和題目切好存起來，搜尋不必每次重讀重切。索引只挑出**可能**符合的項目，符不符合仍由同一套比對程式決定，所以結果和整份掃描一字不差。和教材的語意索引（`docs/SEARCH.md`「語意搜尋」）是兩回事：不用嵌入服務。

| 項目 | 內容 |
|---|---|
| 存什麼 | `exam_papers`：每份看過的平台教材一列（出處標示、年度、是否 OCR、用到的字、指紋；不是考卷的 `label` 是 NULL）。`exam_entries`：短文的每一句、每一題，各帶自己的字（GIN 索引） |
| 何時更新 | 指紋（標題、檔名、標籤、分類、文字來源與狀態、範圍、段落、版本）變了的教材才重做；刪掉或改了分類的跟著移除。背景索引每次先跑這一步（嵌入關閉時也跑），每次搜尋和存檔確認前再比一次指紋 |
| 改了切法要做什麼 | 讀卷、切題、切句的程式（`papers.rs`、`units.rs`、`sentences.rs`、考卷重建 `materials::exam`）改了，就加 `papers.rs` 的 `INDEX_VERSION` |

程式：`worksheet/examples/exams/index.rs`（存與查，不知道什麼是考卷）。

## 印在學習單上

考卷的句子或題幹後面一定緊接「（114 統測）」，學生版和教師版都有。語料句子只有勾了「加入來源註記」才印「（出處註記）」；沒勾時，勾選的語料句子（含教師版）沒有任何出處。單字學習單的片語例句不是老師勾的，一定印出處。由 `RealExample::printed_source` 一處決定。

該區的 `teacher_notes`「出處：…」列出考卷的句子（含題號）和有註記的語料句子（出處註記和網址），用句子開頭的四個字指認（學習單自己的題號是整份連著編的）：「出處："The air is cool…" 114 統測 第 9–10 題；…」。考題沒有附答案。

- **單字學習單**：課文沒有的字，第一句勾選的、含有該字本身、沒有空格的句子就是它的例句（猜意思題與字詞表，不再有「例句由 AI 編寫」）；其他勾選的放在步驟 `exams`（在造句之前）。這一步全是考卷的句子時是「See the Words in Real Exams」「These come from past exams. Read each one and answer.」，否則是「See the Words in Real Sentences」「These are real sentences. Read each one and answer.」。能乾淨拆成 (A)–(D) 的整題做成選擇題。給模型的提示詞裡，考卷的句子標「歷屆試題裡的句子：」，語料的標「真實例句：」。
- **句型學習單**：例句順序是課本、勾選的句子（全部都放）、課文、AI；勾選的整題放在練習最後。讀句子那一步用勾選的句子時，只要有一句是語料的，指示語是「Read these real sentences. What does each one say?」（只有一句時「Read this real sentence. What does it say?」）。
- **Manna 不能改寫**：和 Manna 對話、逐區修改時（`worksheet::checks::real_quotes`），下列情形不套用：
  - 「（出處）」出現次數多過一字不差的原句。
  - 沒印出處的語料句子：原句在該區出現次數變少，而該區有一行新的字含有原句七成以上的字。刪掉句子可以。
  - 單字和句型學習單上，新增勾選裡沒有的「（NNN 學測）」「（NNN 統測）」。

  考卷的訊息是「歷屆試題的句子要和原文一樣，不能改寫。可以刪掉這一句，或寫成沒有出處的新句子。」；語料的是「例句要和原文一樣，不能改寫。可以刪掉這一句，或自己在學習單上修改。」。詞彙級別檢查的套用也一樣：那一處不改，回應的 `not_applied` 說明，其他照常套用。差異化學習單三版都不改這些題目。老師自己打字不受限。
- `POST /api/pattern-rule` 多一個選填的 `real_examples`（勾了幾句）：課文沒有這個句型而有勾時，`message` 是「這篇文章裡沒有這個句型，會用你選的例句。」。

## 隱藏句子（Migration `0128_hidden_examples.sql`）

語料的挑選靠字表，仍可能有不適合上課的句子。知識庫管理（`pi` 或 `kb_manager`，`manage_knowledge`；其他人 403）可以隱藏：

| 方法 | 路徑 | 請求 | 回應 |
|---|---|---|---|
| GET | `/api/admin/hidden-examples` | – | `{ items: { key, text, source, hidden_at }[] }`，新的在前 |
| PUT | `/api/admin/hidden-examples` | `{ key, hidden: boolean }` | `{ key, hidden }`；沒有這個 `key` → 404「找不到這個例句。」；重複隱藏或顯示沒關係 |

隱藏的句子搜尋不到、也不能新勾；已經在學習單上的保留。考卷的句子不能隱藏。

---

# 圖像組織（Graphic organizers）

作答方式是「圖像組織」的題目可以帶一張**由程式畫的圖表**（不是 AI 產圖）：模型只選類型、寫標題與每一格的參考答案；伺服器檢查後在編輯器預覽、DOCX、PDF 用同一份投影畫出來。學生拿到空白或部分預填的圖表，教師版印出參考答案。依據：docs/SIOP_DESIGN_RULES.md Q2（教學鷹架：圖表組織）、A4（應用活動：完成圖表組織）、T3（基礎版支持最多）。Migration：`0029_graphic_organizers.sql`。

## 九種類型與版面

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
| `concept_map` | 概念圖 | relations：一列一條關係「方框 ──連接詞──▶ 方框」；相連幾列左邊的字相同時共用一個左框 | 3–6（一條關係一個：`label` 是左邊的字） | 正好 2（連接詞、右邊的字或想法） |

前八種是一般題目由模型選的（`OrganizerKind::FOR_MODEL`）：它們是 SIOP 教學鷹架與應用活動提到、高中英文閱讀學習單實際會用的圖表（比較、排序、因果、問題解決、記敘結構、讀前讀後、概念網）。魚骨圖、有分支的流程圖、有日期的時間軸、矩陣沒有收：需要自由版面或兩個以上的維度，表格類的需求已有「表格整理」。`concept_map`（#687）由單字學習單的概念圖用，不給其他產生器的模型選；老師在編輯器可以換成它。

## 資料

```ts
interface WsItem {
  // …
  organizer?: WsOrganizer | null;   // 只在 answer_format 是「圖像組織」時印出；舊題目沒有這個鍵 → 印空白方框
}
interface WsOrganizer {
  type: WsOrganizerType;            // 上表九種之一（存檔時不是這九種 → 400）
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

**DOCX**：Word 原生表格（固定欄寬，可以在 Word 裡改）。columns 與 rows 是表格；chain 是「方框｜→｜方框｜→｜方框」的表格，方框標題前加編號；**venn 用三欄表格近似**（A｜Both｜B，欄標題加底色），因為 Word 的圖形加文字在不同版本的 Word 裡位置不穩、也不好編輯；mind_map 是 3 欄的表格，中心格加底色，分支在上下兩列，中間的列放 ↖ ↑ ↗／↙ ↓ ↘ 箭頭；concept_map 是「方框｜連接詞｜→｜方框」的表格，連接詞下面的框線就是連線，共用的左框是合併儲存格。
**PDF**：真的畫線：columns／rows 是格線（可以在列之間換頁），chain 是方框加箭頭，venn 是兩個橢圓、三區文字，mind_map 是方框與從中心拉出的線，concept_map 是方框與上面寫著連接詞的箭頭（同一個左框的關係印在同一頁，長到一頁放不下才分開）。標題和圖表的第一部分一起換頁。
**編輯器與對話頁預覽**：同樣的版面（CSS grid＋SVG）；手機寬度時順序鏈改成直排、箭頭朝下。

## 模型輸出

四個提示詞的 schema 多一個 `organizer`，放在 `options` 後面、`answer` 前面；其他作答方式的題目填 `null`（`anyOf: [organizer, null]`）：

| prompt key | 新版本 | schema 何時有 `organizer` |
|---|---|---|
| `worksheet_tasks` | 4 | 一律（模型可以選任何作答方式） |
| `worksheet_bloom_level` | 3 | 這個層次能用的作答方式有圖像組織時 |
| `worksheet_template_section` | 3 | 版型這一區的作答方式有圖像組織（或沒有指定）時 |

（版本號是「目前最新版 + 1」，上表是 main 上的情形。新版本＝前一版全文＋一段圖像組織的規則。）

```
organizer: { type: enum(八種), title: ≤80, center: ≤60,
             sections: [2–6] { label: ≤40, cells: [1–6] { answer: ≤120, prefilled: boolean } } }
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

- 圖像組織的題目在題目下方畫出圖表，標題、中心詞、每一格的標題與空格都直接在圖上改；「圖表類型」可以換（老師寫的標題留著，還是預設標題的跟著換成新類型的預設，格數依新類型調整）；「加一格」「刪除這一格」「＋空格」「×」在類型的範圍內。概念圖的每條關係固定是左邊的字、連接詞、右邊的字或想法，沒有「＋空格」「×」。
- 學生版的檢視改預填的文字，每一格有「預填」勾選：差異化學習單的題目只改目前的版本，其他題目改全部版本；勾起來時空的預填文字先填入參考答案。教師版的檢視改參考答案。
- 作答方式換成圖像組織、題目還沒有圖表時，自動建立一張 T 字表（Topic A／Topic B，可以改）。舊的圖像組織題目顯示「這一題印成空白方框。改成圖表」。

## SIOP 自我檢核

`render_worksheet` 在圖像組織題目下多一行：`圖像組織：因果鏈（cause_effect）｜標題：…｜Cause：It rained.〔預填：基礎版〕｜Effect：…`，第 4 項（補充教材）與第 14 項（鷹架）看得到類型、標題與預填的格子。

## 測試用假模型

每一題圖像組織依題號輪流用八種類型（`fake_organizer`）：標題依類型、答案取自段落的字、第一格預填。`FAKE_ORG_BAD`：完整學習單與閱讀理解題的圖表類型是 `fishbone`、8 格各 3 個空格、全部預填（伺服器改成順序鏈、6 格各 2 個空格、留一格給學生寫）。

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

- 什麼時候算：貼上、修改貼上的文字、上傳（用擷取出來的文字）時計算並存在 `materials.looks_like_worksheet`；還沒貼上內文的網址教材是 `false`。這個欄位在 0016 之前的教材是空的，**第一次讀取時**（清單或單一教材）用同一套規則算好並存起來（`updated_at` 不變）；migration 不另外寫一份 SQL 版本的規則。
- 前端用它提示「這份看起來是一份學習單。要照它的樣式為新課文出題嗎？」；**不會**擋住把它當課文產生。

## 從範本建立備課對話

`POST /api/prep-sessions` 新增 `template_material_id?: number`：老師的學習單範本，教材庫裡自己的、有文字的教材。

- 只能和 `kind: "worksheet"` 一起用，否則 400「範本只適用於完整學習單」。同時給了 `template_id` 時以 `template_id` 為準，`template_material_id` 完全不看（也不檢查）。
- 範本的檢查和 `POST /api/worksheet-templates` 相同（400）：不是自己的或不存在 →「找不到這份教材。」；圖片、影音、還沒貼上內文的網址 →「這份教材沒有文字可以讀…」；讀不到文字 →「這份檔案讀不到文字（可能是掃描檔）…」；超過 30000 字 → 400。任何一項不合格，整個請求 400，什麼都不建立。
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
| `IMAGE_MAX_PER_WORKSHEET` | 每份學習單自動產生的圖最多幾張（老師指定的先，其餘依學習單順序），預設 6；`0` 表示一律不自動產圖 |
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
  - 暖身與 Exit ticket（`worksheet_warmup`、`worksheet_exit_ticket`）：最多 1 個，而且**只有**老師為那個位置指定了圖，或「教師的要求」提到圖（圖、照片、插畫，或 picture／image／photo／illustration，不分大小寫）時才問；否則送給模型的請求和以前一模一樣；
  - 閱讀理解題／分層練習、備課對話的「改學習單」不寫圖片位置（改學習單會保留區塊原本的圖片位置）。
- **老師指定的圖**（`settings.pictures`，`images::asked`）：圖片規則後面多一行。逐段任務步驟：至少一個區塊要寫圖片位置（老師的話，或「選最能幫助學生理解這一區的畫面」）；暖身、Exit ticket：這一區一定要寫 1 個。只有提到圖時：說的是這一區才寫。照版型產生時，暖身與 Exit ticket 的區塊、以及第一個任務區塊也帶這一行。
- **保證**（`images::asked::settle`，整份產生存檔前）：指定的位置沒有任何圖片位置時，伺服器自己加一個（`tasks` 加在第一個任務區塊；id `{區塊}-r{輪次}-ask`）。有寫要畫什麼：同「加一張圖」的「請 Manna 畫」；沒寫：`purpose_zh`「老師指定這一區要配圖」、`prompt_en` 由這一區第一題寫成（清理後沒東西就用一句通用的描述）。產生失敗的空區塊照樣加。圖片關閉或沒有儲存空間時也加，圖片紀錄是 `skipped`，老師可以上傳自己的圖。學習單上沒有那一區時寫進 `content.notices`，例如「你要放在暖身活動的圖沒有放：這份學習單沒有暖身活動。」（「閱讀任務／題目」「Exit ticket」同樣寫法）。閱讀理解題只有指定了圖才排圖。
- **schema**：每個字串有 `maxLength`、陣列有 `maxItems`，屬性依寫出順序，`kind` 是 enum（scene／object／icon）。圖片規則（prompt key `worksheet_image_slots`，可在管理頁改）以「圖片位置：…」附在 user 訊息後。
- **伺服器清理**（`images::clean_slots`，不會因此多一次修正呼叫）：字串截到上限；寫了網址或 e-mail 的拿掉；模型仍寫出 `photo_needed` 時改成 `scene` 照常產圖（沒有畫面描述就用替代文字）；沒有畫面描述也沒有替代文字的拿掉；重複的拿掉；超過上限的只留前面；`alt_en`／`purpose_zh` 空的由其他欄位補。**需要真實照片的改成 `photo_needed`**：提到地圖、國旗、肖像、名人、總統、國王、歷史、戰爭、地標、紀念碑、商標、品牌、照片，或出現連續兩個大寫開頭的字（`Eiffel Tower`、`Taylor Swift`；`Mrs. Lin` 這種有句點的稱謂不算）。`photo_needed` **從不產圖**，只留空框請老師放。
- **存檔**：`PUT /api/worksheets/:id` 送回的 `image_slots` 照樣檢查：每區最多 2 個、id 1–40 字元且整份唯一、各欄位不超過上限、`kind` 只能是四個值之一，否則 400。編輯器的存檔會原樣送回；老師改區塊、搬移、逐區修改都會保留。
- **重新產生區塊**：這次有問模型要圖片位置時，新區塊用模型新寫的位置（新 id，所以會產新圖；舊圖還在，按「復原上一版」就回來）；沒有問時（圖片關閉、沒有指定也沒有提到的暖身與 Exit ticket、閱讀理解題）保留原本的位置與圖。暖身、Exit ticket 或指定了圖的任務區塊，模型一個都沒寫時也保留原本的。照「產生時的設定」（`content.chosen`）指定了圖、而那個位置還是沒有圖片位置時，照上面的保證補一個（任務區塊：其他任務區塊都沒有圖時才補，也才要求模型寫）。

## 產圖

**所有圖片位置都會產圖**（主持人 2026-11-17 決定）：以前地圖、國旗、真實人物、地標、歷史這類「需要真實照片」的位置會跳過、留給老師；現在一律由 AI 畫成插圖，畫得不對由老師重畫、換圖或拿掉（`0026_images_always_drawn.sql`：`worksheet_image_slots` 第 2 版拿掉 `photo_needed`）。舊學習單裡已經被跳過的位置可以直接按「重畫」。

1. 學習單或單一區塊產生完、存檔後（`cause = generate`／`regenerate`），伺服器依學習單順序看每個啟用區塊的圖片位置（老師指定的那幾個排在最前面，所以每份的張數上限不會先丟掉它們）；從沒有圖片紀錄的位置各新增一筆（`images::enqueue`）：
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
3. Manna 正在產生這份學習單（`ws_ai::ensure_not_running`）→ 409「Manna 正在產生這份學習單，好了之後再加圖。」；有配合新課文調整在跑 → 409（`crate::worksheet::ai::adapt::ensure_not_adapting`）。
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

# 學習單：逐區修改與註記

設計見 [WORKSHEET_BLOCK_EDIT_RESEARCH.md](../WORKSHEET_BLOCK_EDIT_RESEARCH.md) §4–§5。Migration `0020_worksheet_block_revise.sql`（兩張新表、prompt `worksheet_block_revise` 第 1 版、鷹架 `SC-WS-BLOCK-REVISE`）。既有端點只多了選填欄位；舊的學習單照常讀寫。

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
- 修改的題目保留 id、`levels`、`hint`、`purpose`，換掉作答方式、題幹、選項與 Bloom 層次；參考答案變了才換答案與依據。內容和原本一樣的不算修改。`origin` 改成 `ai`。差異化學習單的題目只有在題幹沒變時保留各版本的支持與答案（`tiers`），題幹變了就沒有 `tiers`。新題目有新 id（`<block>-p<proposal>n<k>`），出現在學習單的所有版本（差異化後的學習單每一題都在三個版本）。依 Bloom 層次產生的區塊，每一題都用那個層次。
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

挑大題合成時選「請 Manna 配合新課文調整」（`mode: "adapt"`，見 [COMMUNITY.md](../COMMUNITY.md)）後，合成的學習單每一區都標成 `pending`（`worksheet_compose_blocks.adapt`），Manna 一區一區用「改這一區」改成新課文，**每一區改好由伺服器自己採用**（同「採用」的函式，寫成新版本；老師不用按）。Migration `0078_worksheet_compose_adapt.sql`。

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

1. **草擬**（`objective_draft`，鷹架 `SC-OBJ-DRAFT`，`max_tokens` 1500）。輸入：用途（工具，例如「閱讀理解題（依 Bloom 認知層次出題…）」；不同工具的請求因此不同）、學校類型、班級特性、教師的要求、這位老師最近 3 次草擬的語言目標類別、以教材做混合檢索的前 8 個課綱條目、加段落標記的教材（全部段落，不設上限；`paragraph_ids` 選了的話只有選的）。輸出 schema（欄位照撰寫順序，每個字串都有上限）：`{ content_objectives: [1–2] { zh ≤100, en ≤180, check_zh ≤160 }, language_objectives: [1–2] { category（enum 四類）, supports（"C1"｜"C2"）, zh ≤100, en ≤180, relation_zh ≤160, check_zh ≤160 } }`——先寫內容目標，再從內容目標推出語言目標。
2. **R1 規則檢查**（程式，`objectives::check_rules`），每一項各自判斷，不合格的拿掉：`en` 是英文、以 "I can" 開頭（"Students will be able to …" 改成 "I can …"）、不超過 30 個字、主要動詞（I can 後的第一個字與 and／or 後的字）不是 learn、know、understand 等看不到表現的動詞；`zh` 有中文、開頭（去掉「學生能」）不是了解、理解、知道、學會…；語言目標的類別是四類之一、`supports` 是通過的內容目標、`relation_zh` 寫成「學生要……才能……」；不重複。**R2**：有學習策略時排到語言目標的第一個——除非最近兩次草擬的語言目標都以策略為主（這時 prompt 請模型這次改用其他三類，讓一個單元的語言目標有變化；「單元」以這位老師最近的草擬近似，備課對話沒有單元）。**文字不完整**（#574，`objectives::garbled`）：括號（半形、全形）不成對，或句尾在英文標點後多出一個不相干的中文字（「…how did the) 伏」）——`zh` 或 `en` 這樣的目標拿掉；只有「怎麼檢核」（`check_zh`）這樣時，那一行清空、目標保留，並記在修正說明。規則檢查後一組都沒有時，同一次呼叫**重試一次**（temperature +0.4，附上問題）。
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

**每一項各自勾選**（前端）：每一項有「使用」勾選（預設勾；沒勾的變淡、還是可以改）。按鈕「用勾選的 N 個目標(產生)」只用勾了的；擬好語言目標、兩種目標配成一組之後，按鈕改說「用這 N 組目標（內容＋語言）(產生)」（issue #544：一組＝一個內容目標加上支持它的語言目標，避免老師以為只用了一個目標）（沒勾任何一項時按鈕關閉，說明「不用目標，直接產生」才是出口）；沒勾的目標不放進欄位。決定照每一項的狀態送：沒勾＝`skip`；勾了沒改字＝`adopt`；勾了改了字＝`revise`；勾了但清空＝`reject`（和以前一樣）。只勾了一種目標時（只有內容目標或只有語言目標）在按鈕旁提醒 R1（兩種各寫一個以上，語言目標用來支持內容目標），不擋——是否採用由教師決定（G2）。

**換掉沒勾的**：有勾也有沒勾的時候，「換一組」變成「換掉沒勾的」，只重擬沒勾的。請求帶 `avoid`（沒勾的句子）與 `keep`（勾了的，句子是她現在的版本）；伺服器照常整組草擬並經過 R1、R3 檢查，`{{avoid_note}}` 另外說明留下來的目標（照教師的句子、不重複、不衝突、語言目標仍要說明支持哪個內容目標），不需要新的 prompt 版本。前端把新的草稿放進沒勾的位置（同一種、先取代號相同的），勾了的原地不動（改過的字也留著）、全部重新勾選。紀錄：沒勾而被換掉的在換的當下記 `skip`（記在原本那一輪）；留下的在最後用的時候記 `adopt`／`revise`（也記在原本那一輪，`item_index` 是原本的）；新的記在新的那一輪。`objectives_drafted` 事件多 `kept`（留下的代號），`again` 也是 true。全勾或全沒勾時還是「換一組」（整組重擬，沒有 `keep`）；換不成（失敗、沒有草稿）就維持原樣並說明，不記任何決定。

決定送出後才建立備課對話，目標放在 `options.content_objective`／`language_objective`；記錄失敗不擋產生。

**前端**：`/create` 的六種工具與首頁的快速輸入（選了工具、不是直接問 AI 時）在兩個目標都空著時，按「產生」／送出先草擬：出現「Manna 先幫你草擬目標」，每一項顯示學生版句子、中文、（語言目標）類別與「學生要用…才能…」、怎麼檢核，可以採用、修改、改寫或重選；「全部採用並產生」一鍵完成；另有「不用目標，直接產生」「換一組」（有勾有沒勾時是「換掉沒勾的」）「收起」。教師自己寫了任何一個目標就不草擬（在草擬時開始寫，草擬就收起）。說明句寫出列了幾個目標（「Manna 先依文章擬了 2 個內容目標，都通過了 SIOP 的檢查」；只有一個時不說「都」），有草稿沒通過檢查時接著說「（另有 N 個沒通過檢查，沒有列出）」（#574，`hidden`）。`usage_logs` 新事件 `objectives_drafted`（`kind`、`status`、`shown`、`hidden`、`again` 等，沒有文字）。

## 完整學習單的三條規則

### E1：Exit ticket 檢核所有目標

- `worksheet_exit_ticket` 第 2 版：「教師確認的目標」的每個代號（內容與語言目標都算）至少出現在一題的 `objective_refs`，一題可以檢核兩個目標；檢核語言目標的題目要學生真的用到那個語言。
- 檢查新增 `covers_every_objective`：有目標沒被任何一題檢核 → 修復一次（附上沒檢核到的代號）；還是沒有 → 照樣使用，並在 `content.notices` 加一行「Exit ticket 沒有檢核到語言目標「I can …」。可以在 Exit ticket 加一題，或按它的「重新產生」。」（重新產生 Exit ticket 也一樣）。

### 學習目標不是題目

- **提示詞**（`0060_objectives_not_items.sql`，各加一版：`worksheet_template_section`、`worksheet_tasks`、`worksheet_warmup`、`worksheet_exit_ticket`、`worksheet_bloom_level`、`worksheet_block_revise`、`sop_paragraph_tasks`、`sop_warmup`、`sop_exit_ticket`）：學習目標只說明這一課要學生學會什麼，不可以寫成題目、空格、選項或答案（例如把「I can explain how …」挖空，或在前面加「Complete the self-assessment statement:」）；自我評量是學生自己檢查、沒有標準答案（勾 can-do 方框、1–4 分自評、寫出自己現在會做什麼），可以引用目標；照版型時 section 標「自我評量」但作答方式要標準答案（填空、選擇、是非、配對）→ 出新教材內容的題目。Exit ticket 的「檢核目標」是出能看出有沒有達成的題目，不是把目標句挖空。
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
- 學生版預設是英文；老師把字義改成中文或中英雙語時才有中文（見「Key Vocabulary」）。

### Key Vocabulary（字詞表）

- **版面**：標題「Key Vocabulary」；分成兩欄：Content（課文的關鍵字）與 Academic（作答指示的功能詞，`task_word`）；每一欄是一張 `Word | POS | Meaning` 的小表。螢幕上（編輯器與預覽）左右並排、窄螢幕上下疊；PDF 兩欄並排（超過一頁時下一頁重印欄標題）；DOCX 用一張無框線的兩格版面表，每格放一張 `Word | POS | Meaning` 的表（所以 Word 裡也是左右並排）。其中一欄沒有字時只印另一欄，滿版寬度。教師版在 Content 的字後面加「(Level n)」。
- **資料**（學習單內容）：`Vocab.pos`（`n.`、`v.`、`adj.`、`adv.`、`prep.`、`conj.`、`pron.`、`det.`、`aux.`、`interj.`、`phr.`；空＝未知，不印）、`Vocab.meaning_zh`（簡短繁體中文字義；空＝還沒有）；`definition` 仍是英文字義。都是選填，舊內容照常讀。`Content.vocabulary_language`（`"zh"` 或 `"both"` 時才有這個鍵；沒有＝英文）：整份學習單印哪一種字義，和 `vocabulary_at_end` 一樣是內容的一個欄位，老師選了以後由 `PUT /api/worksheets/:id` 存成新版本；重新產生時沿用。兩種字義都留在每一列，所以來回切換不會遺失任何一種；投影（`GET …/sheet`、DOCX、PDF、教學套件）把選定語言的字義放在 `SheetWord.definition`（選中文而這個字沒有中文字義時，印英文字義；`both` 是英文字義、一個空格、中文字義，少一種就只印另一種），並帶 `pos`。`Content.vocabulary_language_by_level`（選填，例如 `{ "basic": "both", "advanced": "en" }`；空的就沒有這個鍵）：差異化學習單自己選了語言的版本，沒列出的版本照 `vocabulary_language`。每一版印哪一種一律問 `Content::vocabulary_language_for(level)`（網頁是 `vocabLanguage`）；學習單現在沒有的版本留著不影響，所以重新產生版本後老師的選擇還在。只有一個版本時在「顯示」選，或請 Manna 改，會清掉各版的選擇。單字學習單選英文時，缺英文字義的字不印中文。
- **關鍵字的詞性與中文字義**：暖身的提示詞（`worksheet_warmup`、`sop_warmup`）與 JSON schema 每個關鍵字多回 `pos`（這個字在 `context_sentence` 裡的詞性）與 `meaning_zh`。伺服器檢查詞性（`key_vocab::resolve_pos`）：先正規化成固定集合；詞彙表（`vocabulary_items.pos`，如 `n./v.`）有這個字時，模型的詞性必須是表裡給的其中一個，否則表裡只給一個就用那一個，給多個則保留模型正規化後的值。候選字彙清單每一行附「詞彙表詞性」。`meaning_zh` 沒有中文就丟掉（留空）。「改這一區」新增的字：詞性只在詞彙表只給一個時填，中文字義留空；改了英文字義的字，中文字義清空，切到中文時再補。老師存檔時（`relookup_levels`）沒有詞性的字、字詞表鷹架的字也用同樣的規則從詞彙表補詞性。
- **切到中文或中英雙語時補字義**（`POST /api/worksheets/:id/vocabulary-meanings`，`tables: true`）：沒有中文字義的字（舊學習單、老師新增的字）用**一次**模型呼叫補上，沿用 `worksheet_vocab_gloss`（字義、詞性、英文解釋；logged 成一筆 `ai_interactions`）；指示用語的中文提示是固定的，不用模型。沒有缺的就不呼叫。AI 關閉或失敗時不擋住切換：那些字印英文字義，回應的 `notice` 說明。
- **字詞表鷹架（Word bank）**：學習單上畫在表下面的「Word bank」是暖身區塊的 verbal 鷹架（`kind = "字詞表"`）。`Scaffold.bank`（`{ lang?（`en`／`zh`，沒有 `both`）, words: [{ word, pos?, definition?, meaning_zh?, show_meaning? }] }`）把它存成一個個字：每個字**一定印詞性**（`plain (adj.)`；還不知道詞性的字只印字）；老師勾選的字（`show_meaning`）才在旁邊印字義，語言是這個字詞表鷹架自己的 `bank.lang`（`"zh"`／預設英文）。沒有勾選時是一行、逗號隔開；有勾選時每個字一行，勾選的字寫成 `plain (adj.): easy to see`。`content` 仍是同樣的字用逗號隔開（與 `bank` 同步，所以讀 `content` 的地方照舊）。舊的純文字字詞表讀進來就是它的字（`parse_word_list`；「Linking words for …: …」這類不是一串單字的沒有 `bank`，照原文印）。詞性與字義：產生（與重新產生區塊）後伺服器先用詞彙表的詞性（只給一個時；-ed／-ing 結尾、只能靠原形查到的字不用原形的詞性，因為它常是形容詞：annoyed 以前被標成 v.，issue #289），其餘整份學習單**一次**模型呼叫補上（同一個 `worksheet_vocab_gloss`）；舊學習單在編輯器第一次打開、或勾選一個沒有字義的字時補（`banks: true`）。失敗或 AI 關閉時照樣印（沒有詞性的字只印字），`notice` 說明；產生時的 `notice` 放進 `content.notices`。這是產生步驟之後的一次伺服器端補齊，字詞表的提示詞（`worksheet_scaffolds`、`sop_scaffolds`）仍照舊只列字，不改它們的 schema。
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

# 我的備課：卡片預覽

`/prep`（我的備課）預設是卡片格狀：每張卡片上方是一張 A4 直式的預覽框。沒有資料表變動。

## 對話列表多兩個欄位

`GET /api/prep-sessions`（和 `GET /api/prep-sessions/:id` 的 `PrepSessionSummary` 部分）每個對話多：

- `preview_worksheet: { id, version_no } | null`：這個對話最近一個做出學習單的輪次的學習單（沒有被刪除的），與它最新的版本；沒有學習單（課堂活動、問 Manna、找教學資源）→ `null`。卡片用它的 `id` 去要預覽圖；`version_no` 讓前端在版本變了時換掉網址參數。同一個對話做過好幾張時，`sheets`（見 docs/api/prep.md）依 `seq` 列出每一張還在的學習單，卡片上的分享選單用它挑要分享哪一份。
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
| `FAKE_REVISE_PIC_ADD`／`REDRAW`／`REMOVE` | 逐區修改：另外提出在這一區加圖／重畫這一區第一張圖（「no text in the picture」）／移除這一區最後一張圖 |
| `FAKE_REVISE_PIC_BAD` | 逐區修改：兩個不合格的動作（不存在的 slot、別的區塊） |
| `FAKE_REVISE_PIC_ONLY` | 逐區修改：題目全部 keep，只有圖片動作 |
| （自動）請求帶圖片 | 假模型在 `reply` 後面加「（收到 N 張圖片）」 |

測試：`api/tests/worksheet/block_history.rs`；網頁：`web/src/__tests__/prepImages.test.tsx`。

### 沒做的

- 附圖只用在 `revise` 與逐區修改，「問 Manna」不收圖。逐區修改的建議卡只顯示附上的小縮圖（網頁）。
- 模型不能新增超過一區 2 個位置，也不能真正刪除位置（「移除」是不印）。
- 沒有用 tool call（gemma 支援，但其他呼叫都是 strict JSON schema，維持一致）。

## 教師長期記憶（Issue #82）

Phase 1 的確認／修改／停止使用與不可覆寫歷程，以及 Phase 2 的可重建 Graphiti 索引、
研究開關、模型轉發及完整端點契約，見 [TEACHER_MEMORY.md](../TEACHER_MEMORY.md)。摘要：

| 方法／路徑 | 說明 |
|---|---|
| `GET /api/me/memories` | 本人全歷程（每項有 `kind`、`scope`；`kind=custom` 為自由習慣）、`enabled`（研究開關）、`max_active`（100）、`scopes`（適用範圍代碼與名稱）、`pending`（對話中偵測、還沒回答的建議）、`graph_enabled`、`index`（未設定索引時 `null`） |
| `POST /api/me/memories/preview` | `{text}`（1–1000 字）→ `{candidates: [{id, statement, kind, scope, replaces_id, replaces_statement}], note}`，一個習慣一筆；`note` 說明沒列出的部分，沒有時 `null`；一個都沒有（單次要求、含個人資訊、看不出習慣）400 |
| `POST /api/me/memories` | `{candidate_id, confirmed: true}` → `{id}`（加 `keep_both: true`：和相近的自由習慣並存，不取代），與有效習慣相同時 `{id, unchanged: true}`（不新增版本）；`{candidate_id, confirmed: false}` 取消預覽或「不用」→ `{ok, cancelled: true}`（記 `teacher_decisions` reject）；加 `edit: true`（「修改後記住」）記為 revise；過期／已確認／已取消／過時 409；已有 100 項有效習慣且不是取代時 409 |
| `GET /api/me/memories/candidates` | 對話中偵測到、等老師回答的建議（15 分鐘內；研究開關關閉時是空的）：`{candidates: [{id, kind, scope, statement, replaces_id, replaces_statement, source, prep_session_id, prep_turn_id, worksheet_id, proposal_id, created_at, expires_at, intro}]}`；可加 `prep_session_id` 或 `worksheet_id` 篩選。`source` 為 `prep_turn`、`block_revise` 或 `worksheet_request` |
| `POST /api/me/memories/candidates/{id}/shown` | 頁面已顯示這則建議（研究紀錄 `memory_candidate_shown`，只記一次） |
| `DELETE /api/me/memories/{id}` | 停止使用（只標失效） |
| `GET`／`PUT /api/admin/memory-settings` | PI；`{enabled, wide_detection?, class_memory?}`，都預設 false，省略後兩者維持原值，切換寫 `usage_logs` |
| `GET /api/classes/{id}/memory` | 班級與教材記憶：`{enabled, memories: [{id, statement, title, pending}]}`；`enabled` 是總開關與 class_memory 都開啟，關閉時只列已確認的；封存的班級是空的 |
| `POST /api/classes/{id}/memory` | `{action, ids?, statement?}` → `{ok: true}`；`suggest`（不帶 `ids`）從最近一份學習單列出候選，含已過期的；`confirm`、`stop`、`delete` 一次最多 50 則；`edit` 一則加 `statement`（含個資 400）。過期、無法操作或開關關閉 400，但 `stop`、`delete` 關閉時仍可用；班級已封存或不是本人的 404 |
| `GET /api/admin/memory-index` | PI；`{pending, failed, graph_enabled, providers_ready, compatible, sidecar}`，未設定索引時計數為 0 |
| `POST /api/admin/memory-index/rebuild` | PI；從正本完整重建（一般變更只索引被改的習慣） |

- `graph_enabled` 代表部署接線完整；`providers_ready` 依目前生效（含管理員覆蓋）的文字模型與 embedding 設定計算；`compatible` 獨立表示 sidecar 健康與介面相容。provider 不可用時仍保留 outbox 與待同步數，恢復可用後自動接續。
- 研究開關關閉時，任何產生步驟的提示詞與學習單檢查都不變。開啟時只有出題／內容產生步驟
  （`memory::HABIT_STEPS`）附加版本化提示詞 `teacher_memory_context`，`ai_interactions.input_snapshot.teacher_memory`
  記錄習慣、附加的原文（`system_appended`／`user_appended`）、提示詞版本與 Graphiti 排序 metadata。
- 選擇題／配對題的選項數檢查：預設不變；開關開啟且有確認的選項數習慣時，另外接受該數目，也接受自由習慣句子寫到的選項數（「單字題用三個選項」）。
- 對話中偵測（研究開關開啟時）：老師在備課對話打的訊息（含首頁快速輸入）、逐區修改的修改指示、建立學習單時的
  「教師的要求」，預設比對固定詞，另開 wide_detection 才用新版前置篩選（以後／每次／我通常／我的學生比較…／from now on…，只針對這一份的不算），命中才在背景呼叫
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

`AI_PROVIDER`、`AI_MODEL`、`AI_EFFORT`、`AI_TIMEOUT_SECS` 現在是**預設值**：主持人可以在後台管理切換正式環境的文字模型，不必改 Coolify 環境變數、也不必重新部署。後台設定存在 `app_settings.ai_text_model`（`{provider, model, effort, timeout_secs, thinking}`），有就蓋過環境變數；刪除（「恢復環境變數預設」）就回到環境變數。金鑰與位址（`OPENAI_API_KEY`、`OPENAI_COMPAT_BASE_URL`、`OPENAI_COMPAT_API_KEY`）仍只能由環境變數設定。

可以切換：模型來源（`openai`＝OpenAI，需要 `OPENAI_API_KEY`；`openai_compatible`＝國網中心，需要 `OPENAI_COMPAT_BASE_URL`）、模型名稱、推理強度（`openai` 用 `low／medium／high／xhigh／max`；`openai_compatible` 用「思考程度」`default／low／medium／high`，`default`＝模型預設、不送 `reasoning_effort`，其他值會送 `reasoning_effort`，`max_tokens` 一樣多留 16,000；`Mistral-Large-3-675B-Instruct-2512` 不接受，會回 400）、等待上限秒數、推理型模型（`thinking`，只有 `openai_compatible` 用得到；會先思考再回答的模型，思考也算在 `max_tokens` 裡，所以每次呼叫多留 16,000 tokens，避免輸出被截斷）。**不能**切換：embedding、OCR、圖片；也不能選 `anthropic`、`fake`、`none`（`anthropic` 受 `DEMO_MODE` 與境外資料規定限制，伺服器一律拒絕）。環境沒有設定金鑰或位址的來源不能選。

| 方法／路徑 | 說明 |
|---|---|
| `GET /api/admin/ai-model` | PI。`{active, source, changed_by, changed_at, env_default, providers, efforts, timeout_range}`。`active`／`env_default` 為 `{provider, model, effort, timeout_secs, thinking}`；`efforts` 是 `openai` 的思考程度清單（`low／medium／high／xhigh／max`）；`source` 是 `env`（環境變數預設）或 `admin`（後台設定，此時 `changed_by` 為設定者的研究編號、`changed_at` 為時間）；`providers` 是 `[{id, label, available, models, efforts, uses_effort, uses_thinking, thinking_models}]`（`models` 是建議名稱：`openai` 為 `gpt-6.2-sol`、`gpt-6.3-astra`、`gpt-5.6-sol`、`gpt-5.6-terra`，`openai_compatible` 為 `gemma-4-31B-it`、`gemma-4-26B-A4B-it`、`Muse-Spark-Open-816B-A42B`、`Mistral-Large-3-675B-Instruct-2512`、`Inkling-2-Small`、`Kimi-K3`，再加上環境變數預設的模型；也可以自行輸入；`efforts` 是這個來源的思考程度清單：`openai` 為 `low／medium／high／xhigh／max`，`openai_compatible` 為 `default／low／medium／high`）；`uses_effort` 兩個來源都是 `true`；`uses_thinking` 只有 `openai_compatible` 是 `true`，`thinking_models` 是 `openai_compatible` 預設勾選「推理型模型」的模型（`openai` 為空陣列）；`timeout_range` 為 `{min: 30, max: 900}` |
| `PUT /api/admin/ai-model` | PI。`{provider, model, effort?, timeout_secs, thinking?}`。先驗證（來源、模型名稱 1–100 字元且只含英數與 `. - _ : /`、`effort` 屬於 `low／medium／high／xhigh／max`（`openai`）或 `default／low／medium／high`（`openai_compatible`）、秒數 30–900；沒給 `effort` 時 `openai` 沿用環境變數的值、`openai_compatible` 用 `default`（模型預設，不送 `reasoning_effort`）；`thinking` 只有 `openai_compatible` 有意義，沒給就照模型預設：`Muse-Spark-Open-816B-A42B`、`Inkling-2-Small`、`Kimi-K3` 是推理型，其他不是），再用**新設定**做一次很小的測試呼叫（最多等 120 秒）；選 `openai` 或 `openai_compatible` 時都做第二次：備課對話的呼叫（`openai` 走 Responses API，`openai_compatible` 走 chat completions 且工具不帶 `response_format`；用備課對話的工具與回答格式、選定的推理強度，最多等 120 秒），因為模型可能接受一般呼叫卻不接受工具呼叫；模型回工具呼叫或任何文字都算通過。測試都成功才儲存並立刻生效，回傳與 GET 相同的內容加上 `test_latency_ms`；測試失敗或驗證不過回 400（中文原因，例如模型名稱可能打錯；輸出被截斷時會請你勾選「推理型模型」再試一次；模型不接受思考程度設定時回「這個模型不接受思考程度設定，請改選「模型預設」。」），**什麼都不儲存**，目前的模型不變 |
| `DELETE /api/admin/ai-model` | PI。刪除後台設定，回到環境變數預設，回傳與 GET 相同的內容；沒有後台設定時什麼也不做 |
| `GET /api/admin/ai-traffic` | PI。AI 請求流量，只有彙總（沒有老師內容、沒有每位老師的數字）。`{now, last_hour, last_7_days}`：`now` 為 `{max_running, running, queued, oldest_wait_secs, queue_enabled, quota_blocked_secs, quota_blocked}`（來自 `ai_jobs` 與設定；佇列沒在用時為 0；`quota_blocked` 為 `[{key, secs}]`：每個正在冷卻的額度，`openai` 是整個 OpenAI 帳號、`openai_compatible:<模型>` 是國網中心的一個模型，最久的在前；`quota_blocked_secs` 是這些之中最久的冷卻剩餘秒數，沒有冷卻為 `null`）。`last_hour` 為 `{jobs: {done, failed, cancelled}（一小時內結束的工作）, wait_secs: {p50, p95}（started_at − queued_at）, run_secs: {<kind>: {p50, p95}}（finished_at − started_at，只列有工作的 kind）, calls（ai_interactions 筆數）, errors（status 為 error／timeout）, rate_limited, quota, overloaded（依 error_detail 前綴 `rate_limited:`／`quota:`／`overloaded:`，可能與 errors 重疊）, tokens: {prompt, cached, completion, reasoning}, latency_ms: {p50, p95}}`。`last_7_days` 固定 7 筆（今天在最後，沒有資料的日子補 0），日期為 Asia/Taipei：`{date, calls, jobs（當天排入的工作）, prompt_tokens, cached_tokens, completion_tokens}`。百分位數為 `percentile_cont`，四捨五入到小數一位；沒有資料時為 0 |

- **生效時機**：新開始的 AI 工作立刻使用新設定；已經在跑的工作（例如正在產生的學習單）會用開始時的模型跑完，不會半途混用。每次呼叫與每個背景工作（學習單產生、備課對話的一輪及其 SIOP 自我檢核、版型讀取、區塊修改、課程 SOP 分析與目標、記憶索引同步）在開始時取一份設定快照，請求、逾時與 `ai_interactions` 的記錄都用這一份；一個備課對話的輪次（含事後由頁面輪詢觸發的自我檢核）沿用輪次開始時的設定。使用者在頁面按「再試一次」是新的工作，用當時的設定。伺服器重新啟動時會讀回後台設定（沒有就用環境變數），並在啟動記錄寫明使用哪一種來源；若後台設定的來源已不在環境中（例如金鑰被移除）會被忽略並改用環境變數。目前只有一個 API 實例，切換與這些快照都存在該實例的記憶體；若日後有多個實例，需要各自重新讀取 `app_settings`。
- **研究記錄**：每筆 `ai_interactions` 的 `provider`／`model` 是該次呼叫快照裡實際使用的值。測試呼叫也記成一筆，`module = admin_model_test`（`teacher_id` 是主持人、`input_snapshot` 是固定的測試題目與新設定、失敗時 `status = error／timeout` 並有 `error_detail`），不會混進教師的流程；OpenAI 的第二次測試是另一筆（`attempt = 2`，`input_snapshot` 另有 `tools` 與 `request.api = "responses"`）。`test_latency_ms` 只算第一次。
- **稽核**：每次儲存或恢復預設都寫 `usage_logs`（`event = setting_changed`、`payload = {key: "ai_text_model", from, to}`；儲存另有 `test_latency_ms`，恢復另有 `reset_to_env`）。
- `GET /api/config` 只有 `ai_enabled` 反映目前生效的設定；不回傳模型來源與名稱（#614），主持人從 `GET /api/admin/ai-model` 看。
- 逾時改成每次呼叫由快照決定，所以「執行中工作被視為中斷」的門檻（`n × AI_TIMEOUT_SECS + 60`）改用**自啟動以來用過的最長逾時**計算，避免主持人縮短逾時後把還在跑的工作誤判為中斷。
- 記憶索引（Graphiti）：每個索引工作在被領取時固定設定，模型轉發（sidecar 另開的 HTTP 請求）依工作的權杖查出該工作固定的來源、模型、推理強度與逾時，工作進行中切換不影響它。

## 模型盲測（後台管理 → 平台設定 → 模型盲測，#615）

主持人選幾個文字模型開始一輪「盲測」：每段**新建立**的備課對話隨機分到其中一個，整段對話（含改學習單、「再試一次」）都用它，老師看不到模型名稱。程式在 `api/src/blind.rs`（分配與每輪用哪個模型）與 `api/src/routes/admin/blind_test.rs`（後台）；資料表見 migration `0114_blind_test.sql`。

- **分配**：建立備課對話（`POST /api/prep-sessions`）時，在有進行中的一輪、而且還有沒停用的模型時分配。以老師為單位上鎖（`teachers` 那一列 `FOR UPDATE`），所以同一位老師同時建立兩段對話也算得對。從「這位老師在這一輪分到的次數 ÷ 比例」最小的模型裡隨機挑一個，讓每位老師依比例輪過所有模型。開始前建立的對話、為既有學習單開的對話（用對話修改）不參加。分配寫在 `prep_session_models`，`usage_logs` 記 `blind_model_assigned`（只有編號）。
- **每一輪**：輪次開始時讀這段對話的分配（`blind::for_session`）。模型還在比較：整個輪次（包括排進佇列的工作）在這個模型的設定裡執行，輪次記 `prep_turns.blind_model_id`；排隊的工作在 `ai_jobs.ai_settings` 另存 `compared: true`。模型已停用或這一輪已結束：改用平台的文字模型，輪次記 `blind_excluded = true`（不列入比較）。模型失敗就是失敗，不會換模型重試。
- **評審與其他呼叫**：SIOP 自我檢核、Bloom 層次檢查與記憶偵測一律用平台的文字模型（`AiClient::outside_comparison`），讓每個模型由同一位評審檢查。課例逐步設計、單元想法、社群、OCR 與圖片本來就不在備課對話的輪次裡，照舊。
- **老師看到的**：`GET /api/prep-sessions/{id}` 多了 `comparing`（新的輪次會用比較中的模型：頁面顯示「目前正在比較不同的 AI 模型，完成後歡迎告訴我們結果好不好用。」），每個輪次多了 `compared`（這一輪用了比較中的模型）。都不含模型名稱或編號。
- **不能改**：一輪開始後，名單、設定與比例都不能改（資料庫觸發器只允許停用模型與結束一輪，各一次）。要改就結束，再開新的一輪。

| 方法／路徑 | 說明 |
|---|---|
| `GET /api/admin/blind-test` | PI。`{round, suggested, weight_range, models_range}`：`round` 是進行中的一輪（沒有為 `null`），`{id, started_at, ended_at, models: [{id, provider, model, settings, weight, stopped_at, sessions, teachers, test_latency_ms}]}`（`sessions`／`teachers` 是分到這個模型的對話數與老師數）；`suggested` 是總表 #612 的 8 個模型 `[{provider, model, thinking}]`；`weight_range` 為 `{min: 1, max: 100}`，`models_range` 為 `{min: 2, max: 12}` |
| `POST /api/admin/blind-test/tests` | PI。與 `PUT /api/admin/ai-model` 相同的內容與驗證，做相同的測試呼叫（一般呼叫＋備課對話的工具呼叫），但**不改變**平台的模型。成功或失敗都記一筆 `blind_model_tests`，回 `{test_id, ok: true, latency_ms, settings}` 或 `{test_id, ok: false, message}`；驗證不過回 400 |
| `POST /api/admin/blind-test/rounds` | PI。`{models: [{test_id, weight}]}`，2–12 個模型。每個 `test_id` 都要通過、在 60 分鐘內，同一個來源＋模型不能出現兩次，比例 1–100，否則 400（中文原因）；已經有一輪在進行回 409。設定取自測試那一筆，回 201 `{round}`，`usage_logs` 記 `blind_round_started` |
| `POST /api/admin/blind-test/rounds/{id}/models/{model_id}/stop` | PI。停用一個模型：它的對話之後的輪次改用平台的模型並標記不列入比較，新對話不再分到它。回 `{round}`；模型不在這一輪 404，這一輪已結束或模型已停用 409。記 `blind_model_stopped` |
| `POST /api/admin/blind-test/rounds/{id}/end` | PI。結束這一輪：新對話不再分配，所有對話之後的輪次改用平台的模型。回 `{round}`（已結束的那一輪）；不存在 404，已結束 409。記 `blind_round_ended` |

前端：後台「平台設定」的「模型盲測」卡（`web/src/components/admin/BlindTestSettings.tsx`）：帶入建議名單或自行新增模型、逐一測試、設定比例、開始；進行中顯示各模型的對話數與老師數，可以停用單一模型或結束這一輪。備課對話頁在 `comparing` 時顯示一行說明；隱私說明（`/privacy`）補上比較模型的說明。測試：`api/tests/admin_ai/blind_test.rs`、`api/tests/prep_sop/blind_test.rs`、`web/src/__tests__/adminBlindTest.test.tsx`。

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

# 產生學習單時讀單元想法

產生學習單和單區「重新產生」時，Manna 會讀這份學習單所屬單元的單元想法（CoRe）。

**哪個單元**（依序，取第一個有的）：

1. 學習單連結課例（`lesson_id`）：課例的單元。
2. 從初稿檢核轉成的學習單：那份初稿的「對照單元」。
3. 備課對話做的學習單：建立對話時選的單元（`unit_id`）。從學習單開啟時建立的對話沿用那份學習單的單元。

單元不是這位老師的、已刪除，或都沒有，就不帶任何東西。

**帶什麼**：最新的課前版本裡、有寫內容的回答（「不知道」與空白不算；只有學習重點、沒有任何回答也不帶），每個學習重點一組，各題附題目。每則回答最多 240 字，合計最多 3600 字。前面附一句說明：這是老師的備課筆記，供設計時參考，不要抄進學生看到的內容。每次產生都讀當下的回答。

**帶到哪些步驟**：一般學習單四步（`worksheet_tasks`、`worksheet_warmup`、`worksheet_scaffolds`、`worksheet_exit_ticket`）、Bloom 各層次（`worksheet_bloom_level`）、差異化學習單（`worksheet_differentiate`）、照我的學習單做各區（`worksheet_template_section`）。Bloom 層次檢查（評審）、讀範本、逐區修改與對話修改（`worksheet_block_revise`，含社群的改寫）**不**帶。逐步設計第 2–7 步的 AI（`sop_passage_analysis`、`sop_objectives`、`sop_objective_english`、`sop_paragraph_goals`、`sop_paragraph_tasks`、`sop_scaffolds`、`sop_warmup`、`sop_exit_ticket`、`sop_text_english`）目前也**不帶 CoRe**。

**提示詞**：變數 `{{unit_core}}`（`auto`）：版本裡沒有這個佔位時，附在訊息最後「單元想法（CoRe）：…」，主持人改過的提示詞照樣收得到。

**紀錄**：`ai_interactions.input_snapshot` 裡這一段只留字數與雜湊，`worksheet.core_used` 記有沒有帶入；`worksheet_generated`、`worksheet_block_regenerated` 有 `core_used`。研究資料的模型原文（`research_model_payloads`）照既有做法保存實際送出的完整提示詞，**包含這段單元想法的文字**（見「學習單製作歷程（研究儀表板）」）。產生步驟的「Manna 已帶入的資訊」多一項「單元想法：單元名稱（n 則回答）」。

**資料表**：`prep_sessions.unit_id`（migration 0079，可為空）。

# 學習單製作歷程（研究儀表板）

研究前端由原站 `/dashboard` 提供獨立打包入口。下列 API 一律要求主持人角色、12 小時內建立的原站 bearer session，以及獨立的研究唯讀資料庫登入。回應使用 `Cache-Control: no-store`。部署設定見 README 的「研究儀表板」。

| API | 內容 |
|---|---|
| `GET /api/research/session` | 檢查登入與研究資料連線，回傳主持人代號及研究存取到期時間 |
| `GET /api/research/overview` | 教師、學習單、AI 呼叫、採用與入口統計 |
| `GET /api/research/teachers` | 教師研究代號、類別、學習單數量、教學年資與研究同意（見下） |
| `GET /api/research/teachers/{id}` | 一位老師，欄位同上；不存在 → 404。稽核 `action = 'teacher'`、`scope = {"teacher_id":7}` |
| `GET /api/research/teachers/{id}/worksheets` | 入口、範本、建立日期、版本和模型呼叫等學習單摘要，含已隱藏的學習單 |
| `GET /api/research/teachers/{id}/core-assists` | 按單元列出 CoRe 協助層級和是否繼續 |
| `GET /api/research/teachers/{id}/core-assists/{event_id}` | 一筆 CoRe 協助的留存內容 |
| `GET /api/research/worksheets/{id}` | 一份學習單，欄位同老師的學習單列表，另有 `teacher_id`、`teacher_research_id`、`exportable`（這位老師的資料能不能匯出）；不存在 → 404。稽核 `action = 'worksheet'`、`scope = {"worksheet_id":12}` |
| `GET /api/research/worksheets/{id}/timeline` | 老師操作、要求、AI 呼叫、版本、採用和檢核的時間軸摘要 |
| `GET /api/research/worksheets/{id}/events/{kind}/{event_id}` | 該學習單一筆歷程的完整留存內容 |
| `GET /api/research/worksheets/{id}/export?format=csv\|xlsx\|jsonl` | 匯出一批時間軸摘要（CSV／XLSX）或完整留存內容（JSONL）；老師沒有同意 → 409（見下「研究同意與匯出」） |
| `GET /api/research/teachers/{id}/core-export?format=csv\|jsonl` | 匯出一位老師單元想法每一格的紀錄（見「Manna 有個問題想問你」與 CoRe 研究紀錄）；老師沒有同意 → 409 |
| `GET /api/research/graph?scope=all\|teacher\|worksheet&id=` | 圖譜：全覽、一位老師或一份學習單的脈絡（見下「研究圖譜」） |
| `POST /api/research/graph/exports` | 下載圖譜的 SVG／PNG 前先記一筆 `research_export_logs`（見下「研究圖譜」） |
| `GET /api/research/explanations?state=none\|unopened\|opened&offset=&limit=` | 老師採用別人的大題，有沒有說明可開、有沒有開啟（見下「採用與說明」） |
| `GET /api/research/explanations/{id}` | 一筆採用：當時可以看到的內容、之後的修改和接手教師寫的話；不存在 → 404 |
| `GET /api/research/explanations/export?format=jsonl\|csv\|xlsx&offset=&limit=` | 匯出採用紀錄，只含同意研究使用的接手教師 |
| `GET /api/research/blind/rounds` | 模型盲測的每一輪（新的在前）與各輪比較的模型（見下「模型比較」） |
| `GET /api/research/blind/rounds/{id}?result_kind=&school_track=&include_staff=` | 一輪各模型的比較數字，和同樣篩選下 CSV 會少掉的筆數（`not_exported`） |
| `GET /api/research/blind/rounds/{id}/models/{model_id}/comments?…` | 一個模型的老師留言（只有研究代號） |
| `GET /api/research/blind/rounds/{id}/export?…&comments=true` | 一輪每一筆結果的 CSV，只有同意的老師（預設不含留言） |

列表接受 `offset` 及 `limit`，回傳 `{ items, next_offset }`，每頁最多 100 筆。匯出每批最多 500 筆，JSONL 另受 8 MiB 限制，檔案中包含匯出者及時間。回應的 `X-Content-SHA256` 是檔案檢查碼，`X-Next-Offset` 表示下一批。研究查閱和匯出分別寫入稽核表。

**研究同意與匯出（#710，migration `0139`）**：匯出的檔案只有同意研究使用的老師（見 [foundation.md](foundation.md)「研究說明與研究同意」）；第一版研究說明發布之前照舊全部可以匯出。在儀表板上查看不受影響。

- `research.teachers` 每位老師多 `consent`（`pending`／`agreed`／`declined`）、`consent_at`、`consent_version`（她回答的那一版）和 `exportable`。
- 學習單匯出、CoRe 匯出、一位老師或一份學習單的圖譜下載：還沒回答 → 409「這位老師還沒有回答是否同意研究使用，所以不能匯出。」；不同意 → 409「這位老師沒有同意把資料用於研究，所以不能匯出。」。不寫匯出紀錄。老師改成不同意後，下一次（包含同一份資料的下一批）就不能匯出；已經下載的檔案不受影響。
- 模型比較的 CSV 略過不能匯出的老師，畫面上的數字仍然算所有人。「採用與說明」的匯出也只含同意的接手教師，另看來源作者有沒有同意（見下）。
- 檔案記下依據哪一次同意：CSV、XLSX 最後多 `consent_version`、`consent_at` 兩欄，JSONL 在第一行的 `export` 裡。還沒發布研究說明時是空的。

**儀表板的操作**：所在位置記在網址（`/dashboard?teacher=7&worksheet=12&view=graph&section=core`，只放編號，不放標題；`view` 是 `graph`、`models` 或 `explanations`，清單不寫），所以瀏覽器的上一頁回到上一層、重新整理留在原處、網址可以存起來或傳給其他主持人；重新登入後也回到同一個網址。進到一位老師或一份學習單會多一筆瀏覽紀錄，切換清單／圖譜或「學習單／單元 CoRe 協助」只改網址。直接打開網址時，頁首的研究代號和學習單標題由上面兩個單筆 API 讀取；網址看不懂的部分當作總覽。老師清單、老師的學習單和製作歷程一次讀完全部頁面（各最多 3000 筆，超過時說明只列出多少），以便搜尋、排序和分組：老師清單可以用研究代號搜尋，每張卡只寫學習單數和年資，完整的教學經歷（起始學年度、TALIS、VITAE、十年分組）放在老師頁頂端；學習單是可排序的表格（標題、建立時間、版本數、AI 呼叫數；AI 呼叫數連推估一起排），可以搜尋標題，時間只到分；製作歷程頂端是學習單摘要（入口、建立時間、版本、AI 呼叫、歷程筆數與歷時），依台灣時間分日，每一步只寫時間和距上一步多久（一小時以上標成停頓），可以只看某一種紀錄（間隔照篩選後的步驟算）。提示詞、對話訊息、模型回應和完整留存紀錄都有「複製」鈕；瀏覽器不讓網頁寫剪貼簿時改用選取文字複製，都不行才說無法複製。看圖譜時老師清單收起，讓圖譜用滿寬度，可以用「老師清單」再打開。

**採用與說明（#713，migration `0142`）**：研究儀表板的「採用與說明」（`?view=explanations`，`web/src/research/Explanations.tsx`）列出每一個「老師從別人的學習單採用的大題」（拿來改、挑大題）：採用當時有沒有原作者的說明可開、第一次什麼時候開啟，以及之後這一大題怎麼改。資料從 migration `0141` 之後的採用開始，更早的副本沒有紀錄。程式在 `api/src/research/explanations.rs`；權限、唯讀連線和 `no-store` 跟其他研究 API 相同，查閱寫 `research_access_logs`（`action = 'explanations'`，`scope = {"state":null,"offset":0,"limit":30}`；單筆是 `'explanation'`、`{"adoption_id":5}`）。

- **狀態**（`state`）：`none` 無說明可開（作者只分享學習單，或分享的內容沒有作者自己寫的話）、`unopened` 有說明，尚未開啟、`opened` 已開啟（`first_opened_at` 是第一次，之後不變）。「說明」只算作者自己的話（`own`），Manna 的回應和學習單版本不算。
- **列表** `{ summary, items, next_offset }`，新的在前，每頁預設 30 筆。`summary = { adoptions, none, unopened, opened, open_rate }` 算全部的採用，不受 `state` 和分頁影響；`open_rate = opened ÷ (unopened + opened)`，`none` 不在分母，分母是 0 時為 `null`。`state` 是別的值 → 400。
- **一列**（view `research.process_adoptions`）：`id`、接手教師（`adopter_id`、`adopter_research_id`、`adopter_exportable`、`consent_version`、`consent_at`）、作者（`author_id`、`author_research_id`、`author_exportable`、`author_consent_version`、`author_consent_at`）、副本（`copy_id`、`block_id`、`block_title` 採用當時的標題）、來源（`source_id`、`source_title`、`source_version_no`、`source_block_id`、`process_version_no` 分享歷程的版本）、`items_available` 和其中作者自己的話 `own_items_available`、`state`、`adopted_at`、`first_opened_at`。
- **單筆**另有四項：
  - `items`（view `research.process_items`）：採用當時可以打開的內容，照當時的文字，只含關於這一大題或整份學習單的部分。
  - `edits`（view `research.process_edits`）：副本之後每一版裡這一大題有改的版本：`version_no`、`cause`、`at`、`before`、`after`（整個區塊；刪掉時 `after` 是 `null`）、`automatic`（挑大題之後 Manna 自動配合新課文改的，不是老師要求的）。
  - `words`（view `research.process_words`）：接手教師之後寫的話：`source` 是 `comment`（這一大題的註記）、`block_request`（改這一區的要求）、`decision`（對這一大題的 AI 建議選的理由 `reason` 和補充 `text`；伺服器自己寫的註記不算）、`chat`（這份副本的備課對話要求，`whole_worksheet: true`，說的是整份學習單，不一定是這一大題）。
  - `reason_reuse`：理由是否沿用。已開啟是「待判讀」，其他是「不適用」。開啟只表示說明顯示過，系統不自動判斷，由研究者對照 `edits` 和 `words` 判讀。
  - `edits`、`words` 每一筆都有 `after_opening`（在第一次開啟之後嗎；沒開啟過是 `null`）。註記看的是寫下的時間，之後改過文字也照原來的時間。
- **匯出**：一列一筆採用，舊的在前，每批預設 200 筆、最多 500 筆，每種格式都受 8 MiB 限制。只含接手教師 `adopter_exportable` 的列；有採用紀錄但沒有一位接手教師能匯出 → 409，這一批沒有列 → 400。作者沒有同意時這一列留著，`author_withheld` 是 true，作者的研究代號、同意紀錄、`source_id`、`source_title`、`source_block_id` 和分享的內容都是空的（件數、版本號和狀態保留；副本本身和它的修改屬於接手教師，照樣匯出）。只有研究代號，沒有老師的內部編號。欄位同上，另有中文狀態 `state_label`、分開的 `own_items`（作者的說明）和 `other_items`。JSONL 是完整內容；CSV、XLSX 把清單寫成幾行文字，修改只寫版本、原因、時間和開啟前後，前後的題目只在 JSONL；XLSX 一格放不下（32,767 字）時截斷並註明。寫一筆 `research_export_logs`（`subject = 'explanations'`、格式、筆數、起點、`sha256`，不記學習單或老師）。

**模型比較（#617，migration `0116`）**：研究儀表板的「模型比較」（`?view=models`，`web/src/research/ModelComparison.tsx`）把模型盲測（#615）一輪裡的模型並排比較。資料來自三個唯讀 view：`research.blind_rounds`、`research.blind_models`，以及每一筆有分配模型的結果一列的 `research.blind_results`（輪次、模型、老師的研究代號與學校類型、等待時間、token、`prep_turn_ratings` 的評分、有幫助／不合用、匯出、修改次數，以及這筆結果自己的 AI 呼叫實際用到的模型 `used_models`，不含評審與記憶的呼叫）。所有數字都在 `api/src/research/blind.rs` 算（純函式，有單元測試），API 在 `blind_api.rs`；權限、唯讀連線、`no-store` 和存取紀錄（`blind_rounds`、`blind_compare`、`blind_comments`、`blind_export`）跟其他研究端點相同。

- **算哪些**：永遠不算 `blind_excluded`（模型停用或這一輪結束後的輪次）。預設只算 `teacher` 角色，`include_staff=true` 才算主持人與工作人員。`result_kind`（`worksheet` 含閱讀理解與差異化學習單、`assessment`、`activity`、`kit`）與 `school_track` 可以篩選；回應的 `tracks` 列出這一輪有的學校類型（不受學校類型篩選影響）。
- **每個模型**：老師數、對話數、結果數、完成數、失敗率、逾時率（有逾時的呼叫）、等待時間的中位數與 95 百分位（完成的結果，最近排名法）、token、評分筆數與評分老師數、平均滿意度、每位老師平均（先算每位老師的平均再平均，避免評很多次的老師主導）、1–5 分布、填答率（評分 ÷ 顯示過評分的結果）、原因次數、有幫助／不合用、匯出比例與每筆修改次數（完成的結果）。比例與平均取到小數兩位，分母是 0 時為 `null`。
- **`enough`**：評分至少 30 筆、評分老師至少 10 位，畫面才不顯示「資料還不夠比較」。這是先訂的顯示門檻，不是統計檢定。
- **`mismatched`**：完成的結果裡，實際用到的模型不是只有分配的那一個的筆數（`used_models` 是空的不算）。正常應該是 0。
- **CSV**：UTF-8（含 BOM），每筆結果一列：研究代號、學校類型、模型、種類、狀態、等待秒數、token、分數、原因（以 `|` 分隔）、是否顯示過、是否略過、學習單版本、有幫助／不合用、是否匯出、修改次數、是否不一致、同意的研究說明版本和時間；只有能匯出的老師。`comments=true` 才在最後多一欄留言（可能含個資，畫面上的勾選框註明）。不含老師姓名或 Email。

**研究圖譜（#366，migration `0105`）**：研究儀表板的「圖譜」把老師的作品怎麼連起來畫成點和線。只畫資料庫已經記錄的關係，不做相似度推算。資料來自兩個 view：

- `research.graph_nodes`（`id`、`kind`、`label`、`teacher_id`、`created_at`、`deleted`）：`id` 是「種類:編號」（`teacher:3`、`worksheet:12`、`material:7`、`curriculum:<item_code>`），`teacher_id` 是擁有者（社群資源是分享者），平台教材和課綱條目是 null。`kind`：`teacher`（`label` 是研究代號，只含 `research.teachers` 列出的老師，其他點也只畫這些老師的作品）、`unit`、`lesson`、`own_material`、`platform_material`（有課或學習單用到才畫）、`worksheet`、`activity`（做完的「課堂活動」，`label` 是活動標題）、`curriculum`（有課堂活動的目標引用才畫，一個條目代碼一個點）、`resource`（社群資源）。`deleted`：學習單、單元、課（或它的單元）已刪除，課堂活動所在的對話已刪除，社群資源已收回或被隱藏；教材、課綱條目一律是 false。
- `research.graph_edges`（`source`、`target`、`kind`、`created_at`）：從「引用的一方」指向「被引用的一方」。`own`（老師 → 她的單元、教材、學習單、課堂活動、社群資源；課透過單元算她的，沒有這條線）、`belong`（課 → 單元、學習單 → 課）、`use`（課或學習單 → 教材，來自 `material_links`，直接貼上課文的學習單沒有；學習單 → 搭配的社群資源）、`plan`（課堂活動 → 依據的學習單，#351 之後才有）、`aligns`（課堂活動 → 目標引用的課綱條目）、`remix`（改編的學習單 → 原本的）、`compose`（合成的學習單 → 每一份來源）、`save`、`sticker`（老師 → 收藏或貼了貼紙的學習單或社群資源）。view 裡的線可能指到 `graph_nodes` 沒有的點（例如非老師帳號的學習單），API 只回兩端都有畫的線。

`GET /api/research/graph?scope=all` → `{ nodes, edges }`（欄位同上兩個 view，點另有 `exportable`：老師的資料能不能匯出，沒有老師的點一律 true），點依 `id`、線依 `source`、`target`、`kind` 排序。權限、唯讀連線和 `no-store` 跟其他研究 API 相同；每次呼叫寫一筆 `research_access_logs`（`action = 'graph'`、`scope = {"scope":"all"}`，或 `{"scope":"teacher","id":7}`、`{"scope":"worksheet","id":12}`）。範圍（`api/src/research/graph.rs`）：
- `scope=all`：所有點，和兩端都有畫的線。
- `scope=teacher&id=`：這位老師的點（`teacher_id` 是她），一步之內的外部點（別的老師的作品、平台教材、課綱條目），碰到她的點的所有線。
- `scope=worksheet&id=`：這份學習單沿「改編自／合成自」往上、往下各三步的學習單，這些學習單用的教材和社群資源，依它們規劃的課堂活動，誰收藏、誰給這份學習單貼紙。
- 後兩種也畫出每個點的擁有者（老師的點和 `own` 線），看得出借了誰的。

走「逐步設計」的學習單（`worksheets.source_sop_version_id` 有值，migration `0106`）也有 `aligns` 線，連到它那一版課例 SOP 目標（`objectives[].links[].item_code`）引用的課綱條目；這些條目和課堂活動引用的一樣會畫成點，知識庫裡沒有的代碼不畫。

老師或學習單不在圖上（不存在，或不是研究對象）→ 404，不寫存取紀錄。`scope` 是別的值、老師和學習單沒帶 `id`、全覽帶了 `id` → 400。點超過 2,000 個 → 400「圖上的點超過 2,000 個，請先選一位老師或一份學習單再看圖譜。」，不寫存取紀錄。

前端（`web/src/research/GraphView.tsx`、`graphModel.ts`）：全覽、老師、學習單三層的標題旁都有「清單／圖譜」切換（三層共用一個選擇，從圖譜往下一層還是圖譜），圖譜用 SVG 畫、`d3-force` 排版（只在研究儀表板的打包檔裡）。點用顏色和形狀區分種類，跨老師的線（兩端屬於不同老師，`own` 以外）用橘紅色。可以勾選顯示哪幾種點和線、顯示已刪除的、搜尋標題或研究代號、「只看跨老師的關係」（跨老師的線、至少兩位老師用到的平台教材和課綱條目、每位老師和她被畫到的學習單）；滑到或用 Tab 移到一個點，它和相連的點亮起來；點一下（或按 Enter）右邊列出種類、老師、建立日期、數量和關聯，關聯可以點過去；老師的點可以「看這位老師」，學習單的點可以「看脈絡圖」或「看製作歷程」（切回清單）。老師圖譜把她放在中間、借用往來的老師圍成一圈；學習單脈絡由左到右是教材 → 學習單 → 課堂活動，來源在上、被改編的在下，老師排在最下面；這兩層的主角一開始就被選起來，已刪除也畫。「顯示到」時間軸以台灣日期為刻度，只畫到那一天（含）為止建立的點和線。 拖曳、滾輪縮放、「重設視角」；`prefers-reduced-motion` 時拖動點不跑排版動畫。

圖譜有自己的研究圖表外觀，不沿用備課網站的樣式（`dashboard.css` 的 `.graph-view` 定義自己的 `--g-*` 變數）：紙面加細格線的圖版、左上角圖名、右上角「重設視角」、右下角縮放比例、像論文的圖說（點線數、資料截至哪一天、下載）和圖例；標題用襯線字，研究代號、編號、日期和數字用等寬字；點的顏色取色盲友善的 Okabe–Ito 色票，每種點也有自己的形狀。

立體圖：工具列「視圖」可以切換「平面／立體」，選擇記在這個瀏覽器（`localStorage` 的 `manna.research.graphDimension`）。立體圖用 three.js（`web/src/research/Graph3D.tsx`，第一次切到立體才載入，平面頁不多下載）和 d3-force-3d（`graphLayout3d.ts`）：全覽和老師圖把老師排在球面上（老師圖的那位老師在中心），各自的作品聚在老師周圍，課綱條目、平台教材、社群資源這些共用的點被拉向中間，所以跨老師的線會穿過球心；學習單脈絡和平面一樣由左到右、來源在上，同一步的學習單前後排開。每種點有對應的立體形狀，線依種類上色、跨老師為朱紅、有方向的線帶小錐形箭頭，遠處的點、線和標籤隨霧淡出。篩選、搜尋、時間軸、詳情和平面共用；拖曳旋轉、右鍵拖曳平移、滾輪縮放、點一下看詳情（點太小時取 10 px 內最近的點），選取的點會轉到畫面中央；可以「自動旋轉」，鍵盤方向鍵平移、Shift 加方向鍵旋轉、加減號縮放、Esc 取消選取。排版一邊算一邊畫（每格畫面約 14 ms，超過 800 個點改算 200 步），所以大圖也不會卡住頁面；`prefers-reduced-motion` 時只畫排好的結果、不跑鏡頭動畫。立體圖只能下載 PNG（畫面的兩倍大小，含老師標籤），下載紀錄的 `filters` 多一個 `view: "3d"`；瀏覽器不支援 WebGL 時改回平面圖並說明原因。用鍵盤逐一瀏覽各個點仍要用平面圖或清單。

下載圖（#366 第 3 階段）：「下載 SVG」「下載 PNG」把目前畫出的點和線存成圖檔（瀏覽器產生：所有畫出的點都在畫面內、樣式內嵌、白底，不含滑鼠所指或搜尋的標示；PNG 是兩倍大小，一邊最多 8,000 px）。存檔前先 `POST /api/research/graph/exports`，body `{ scope, id?, format: "svg"|"png", sha256, nodes, edges, filters }`（`sha256` 是圖檔的小寫十六進位 SHA-256；`filters` 是 `until`、`cross_only`、`show_deleted`、`exportable_only`、`hidden_nodes`、`hidden_edges`，最多 4 KB）→ 201 `{ id }`，寫一筆 `research_export_logs`：`subject = 'graph'`、`format`、`row_count` = 點數、`page_offset = 0`、`sha256`、`graph_view = { scope, id?, edges, filters }`（不記學習單或 CoRe 老師）。記不成功就不存檔。格式、雜湊、點數（0–2,000）、線數、範圍不對 → 400；老師或學習單不在圖上 → 404；這位老師（或學習單的老師）沒有同意研究使用 → 409。伺服器看不到圖檔內容，所以圖上還有其他不能匯出的點（`exportable: false`）時由前端擋下，勾「只看可以匯出的」拿掉那些點才能下載。權限同其他研究 API。

**教學年資（#287，migration `0089`）**：`research.teachers` 從每位老師最新一版偏好多給 `teaching_start_year`、`teaching_break_years`、`experience_years`（目前學年度 − 起始學年度 − 離開年數，第一年任教＝0；8/1 換學年度，查詢當下計算）與三個分組：`exp_talis`（`0-5`／`6+`，OECD TALIS 新手定義）、`exp_vitae`（`0-3`／`4-7`／`8-15`／`16-23`／`24-30`／`31+`，Day et al. VITAE 專業生涯階段）、`exp_10yr`（`0-10`／`11+`）；還沒填起始學年度時都是 null，另有 `experience_legacy` 給舊版 P1 的分級。學習單匯出的 CSV／XLSX 每列多這六欄（學習單擁有者的值，依匯出當下計算），JSONL 第一行的 `export.teacher` 是同樣的欄位。

歷程使用研究代號。舊紀錄只有在對應到同一位老師唯一涵蓋該次呼叫的學習單工作時間時才標為「推估」。新捕捉的提示詞留存實際傳送的文字，較舊的紀錄依當時的欄位顯示。備課對話留存文字和工具交換。伺服器刪除相關來源教材時，清除研究用的原始提示詞與對話回應副本。

提示詞裡帶的單元想法（CoRe）文字（產生學習單、初稿檢核、CoRe 協助）是研究資料：留在這份原始副本裡，研究儀表板的事件詳情與 JSONL 匯出看得到。**刪除單元不會清除它**（刪除單元是軟刪除，CoRe 本身也保留）；只有提示詞用到的教材庫教材被刪除時，那一次呼叫的原始提示詞與回應副本才整份清掉。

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

