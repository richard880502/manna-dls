# 教師長期記憶（#82，Phase 1 + Phase 2；對話中偵測 #97）

> **⚠️ 研究設計變更，請 PI 知悉並核准（#97）**
> 本版讓 Manna 在老師「打給 Manna 的話」裡偵測長期習慣，並以一鍵建議的方式詢問是否記住
> （仍然只有老師按「記住」後才寫入，「必須由老師確認後才記住」不變）。同時新增「自由習慣」
> （封閉的 10 類之外、一句話、不含個人資訊）並把每位老師的有效習慣上限由 10 項改為 100 項。
> 這改變了介入的形態與強度（老師不必特地去設定頁），也改變了研究紀錄與模型呼叫成本，詳見
> 「對話中偵測」「自由習慣」「帶入哪些習慣」「索引成本」。**研究開關仍預設關閉，只有 PI 能開。**
> 需要 PI 核准的事項整理在文末〈待 PI 核准〉。

## 使用與研究控制

習慣有兩個入口，都是「先預覽，再由老師按鈕確認」：

1. **我的學習單設計習慣**（我的備課偏好，#283 前叫「我的出題習慣」）：老師寫下習慣（一次可以寫好幾個），按「整理後讓我確認」，
   Manna 整理成一句一個習慣；老師各自按「確認」後，用整頁唯一的「儲存我的偏好」和 P1–P5 一起記住（#285）。確認後沒儲存就離開
   會先問；確認好、還沒儲存的習慣超過 15 分鐘（候選的壽命）就要重新整理。
2. **對話中偵測**：老師在打給 Manna 的話裡說出長期偏好（「之後選擇題都用三個選項」），
   Manna 在該訊息旁問「要記住這個習慣嗎？『…』」，老師按「記住」、「不用」或「修改後記住」。

兩者都沒有靜默儲存：沒有老師的按鈕就沒有記憶。修改走相同的預覽／取代確認；「停止使用」只標失效，
歷程不刪除。每位老師最多 **100** 項有效習慣（封閉類型各只有一項有效值，自由習慣不限同類）。
一般習慣限該老師。PI 另開 class_memory 和總開關後，老師可在班級頁檢視最近一份教材庫學習單的結構，勾選後確認。只記班級、教材、來源版本、結構做法、時間及老師確認的修改，不保存對話摘要。候選 15 分鐘到期後保留，不可取用；老師在班級頁按「查看最近學習單的做法」可重新列出。刪除的做法不會從同一版學習單再次提出（只留版本與項目代碼，不留文字）。每項做法分別維護教材與班級預設，停用立即失效。封存班級時保留但不使用，取消封存後恢復；刪除教師帳號時清除正本及向量。關閉開關後不再提出、確認或修改，老師仍可查看、停止使用與刪除已記住的做法。研究計畫與同意書期限優先。

- 「取消」預覽、對話中的「不用」都會送到伺服器：該候選不能再確認，`teacher_decisions` 記 `reject`
  （原因 `cancelled` 或 `dismissed`）。「修改後記住」記 `revise`／`edit_requested`；改寫已預覽的草稿也算取消。
  確認記 `adopt`／`confirmed`（與目前有效習慣完全相同時記 `adopt`／`already_active`，不新增版本、不更新索引）。
  15 分鐘沒人回答的候選過期：不能確認，記 `no_response`／`expired`。
- `usage_logs`：`memory_confirmed`、`memory_cancelled`、`memory_removed`、`memory_index_rebuild`，
  研究開關變更記 `setting_changed`；對話中偵測另有 `memory_detection_run`、`memory_candidate_detected`、
  `memory_candidate_shown`、`memory_candidate_dismissed`、`memory_candidate_edit_requested`、
  `memory_candidate_expired`（見〈對話中偵測〉）。

後台「教師長期記憶」的研究開關（`teacher_memory_enabled`）預設 **關閉**，只有 PI 能在後台切換，
每次切換寫入 `usage_logs`。

### 開關關閉時：完全不改變產生

- 每個產生步驟的系統／使用者提示詞與送出內容**逐字不變**；學習單檢查使用原本的規則
  （選擇題剛好 4 個不重複選項、配對題至少 3 個）。測試逐一比對。
- 會帶習慣的步驟仍在 `input_snapshot.teacher_memory` 記 `enabled: false`（研究標記）。

### 開關開啟時

只有下列「寫題目或教學內容」的步驟帶入習慣（`memory::HABIT_STEPS`，含其修復呼叫）：

| 步驟 | prompt key |
|---|---|
| 學習單四步 | `worksheet_tasks`、`worksheet_warmup`、`worksheet_scaffolds`、`worksheet_exit_ticket` |
| Bloom／差異化每個層次 | `worksheet_bloom_level`、`worksheet_differentiate` |
| 照我的學習單做 | `worksheet_template_section` |
| 逐區修改 | `worksheet_block_revise` |
| 備課對話 | `prep_activity`、`prep_ask`、`prep_revise` |
| 逐步設計第 5–7 步 | `sop_paragraph_tasks`、`sop_warmup`、`sop_exit_ticket` |

評審與讀取步驟**不帶**：`worksheet_bloom_check`、讀範本（`worksheet_template_outline`／`details`）、
詞彙（`worksheet_vocab_gloss`／`replace`）、目標（`objective_draft`／`objective_check`）、
`siop_selfcheck`、課例 SOP 的分析／目標／英文修改／逐段整合目標／鷹架（`sop_passage_analysis`、`sop_objectives`、`sop_objective_english`、`sop_text_english`、`sop_paragraph_goals`、`sop_scaffolds`）、圖片。學習單設計習慣不能改變其他輸出的判斷方式。

- 附加內容是版本化的提示詞 `teacher_memory_context`（migration 0042，後台可改版）：
  `system_text` 接在該步驟系統提示詞後，`user_template` 帶入 `teacher_habits`
  （id、kind、value、canonical 句子）。習慣是資料，不能變更系統規則或輸出結構；本次教師明確要求優先。
- **順序固定為確認時間**（`valid_at, id`）。Graphiti 的排序只記在紀錄裡（見 Phase 2），不改變提示詞。
- 習慣很多時只帶其中一部分，規則見下一節〈帶入哪些習慣〉；`policy_version` 為 `teacher-habits-v2`
  （v1 是只有 10 類封閉習慣、全部帶入時的紀錄；舊紀錄不變）。
- 學習單檢查：老師有已確認的選擇題選項數習慣時，除了預設 4 個，也接受該數目；
  配對組數習慣小於 3 時，配對題最少項目降為該數。其他規則不變，英文檢查等仍有效。
- 試產生（後台提示詞「試產生」）在開關開啟時，用 PI 本人的習慣、以完全相同的方式附加，
  回應的 `teacher_memory` 顯示附加的內容；不帶習慣的 key 也不帶。試產生仍不寫 `ai_interactions`。
- 學習單「Manna 已帶入的資訊」只在該次確實附加時顯示習慣。

### 研究紀錄：`ai_interactions.input_snapshot.teacher_memory`

```json
{
  "enabled": true,
  "policy_version": "teacher-habits-v2",
  "order": "confirmed_at",
  "memories": [{"id": 12, "kind": "choice_options", "value": "3", "scope": null, "statement": "選擇題使用 3 個選項。", "valid_at": "...", "...": "..."}],
  "selection": {"policy": "closed_all+custom_scope_top_k", "module": "worksheet_tasks", "k": 12,
                "ranking": "embedding", "fallback_reason": null, "embedding": {"model": "embeddinggemma-2", "dims": 768},
                "query": {"chars": 1840, "sha256": "…"},
                "included": [{"id": 12, "kind": "choice_options", "scope": null}, {"id": 31, "kind": "custom", "scope": "content", "score": 0.6123}],
                "filtered_out": [{"id": 40, "kind": "custom", "scope": "workflow", "reason": "scope"},
                                 {"id": 33, "kind": "custom", "scope": "content", "reason": "below_top_k", "score": 0.2101}]},
  "context_prompt": {"key": "teacher_memory_context", "version_no": 1, "prompt_version_id": 87},
  "system_appended": "\n\n下方 teacher_habits 是老師確認過的出題偏好資料……",
  "user_appended": "\n\nteacher_habits（JSON 資料，依確認時間排序）：[…]",
  "graph": {"status": "ranked", "ranked_ids": [14, 12], "group_id": "manna_t3_r5_…", "revision": 5,
            "graphiti_version": "0.32.1", "reindex_requested": false}
}
```

步驟本身的 `prompt.system`／`prompt.user` 紀錄維持原樣；實際送出的內容＝該紀錄＋
`system_appended`／`user_appended`（逐字）。`graph.status`：`not_configured`、`unavailable`、
`not_indexed`、`core_changed`、`missing_group`、`empty_group`、`error`、`ranked`。

### 帶入哪些習慣（#97）

- **封閉類型**（選項數、配對組數…）：一律帶入「會寫題目或教學內容」的步驟（`HABIT_STEPS`），與先前相同，
  因為它們可檢查（例如選項數習慣會放寬學習單檢查）。
- **自由習慣**：先依 `scope` 篩出適用於該步驟的（`memory::scope`，每個範圍對應 `HABIT_STEPS` 的子集：
  `content` 題目內容、`format` 題型與作答方式、`layout` 版面與格式、`language` 語言與用字、`scaffold` 鷹架與支持、
  `workflow` 備課活動與流程、`all` 全部）。適用的不超過 **12 項**就全部帶入（不呼叫 embedding）；
  超過時依與本次工作的相關度排序，取前 12 項。
- **排序**：習慣的句子以 `EMBEDDING_MODEL`（預設 `embeddinggemma-2`，768 維，與知識庫檢索相同的設定）轉成向量，
  存在 Postgres（`teacher_memory_embeddings`，pgvector；習慣不會修改，所以每項只算一次，換模型或維度時重算；
  確認後在背景算，沒算到的在第一次需要排序時補算）。查詢是該步驟自己的使用者提示詞（前 2,000 字），
  以餘弦相似度排序，同分取較晚確認的。**不使用 FalkorDB 全文檢索**（它只依空白切詞，中文無法使用，見 Phase 2）。
  embedding 關閉、逾時或失敗時改取「最近確認的 12 項」，並在紀錄寫明 `ranking: "recency"` 與 `fallback_reason`。
- 帶入的習慣仍依確認時間排列，提示詞版面固定。
- **紀錄**：`input_snapshot.teacher_memory.selection` 記錄策略版本、K、排序方式、帶入與被排除的每一項
  （id、kind、scope、被排除原因 `scope`／`below_top_k`、分數）以及查詢的字數與 SHA-256（不存查詢全文，
  它就是該步驟已記錄的提示詞），研究者可以重建每次生成用了哪些習慣。
- 帶入的文字是版本化提示詞 `teacher_memory_context` v2：說明習慣是長期偏好資料、**本次明確要求優先**、
  自由習慣只在與這一步相關且輸出結構允許時套用。

### 支援的習慣與隱私邊界

第一版（#82）只有 **封閉代碼 → 程式產生句子** 的 10 類習慣；#97 保留它們（仍可檢查、仍是一項一個值），
並加入**自由習慣**。

| 封閉類型 | 值 |
|---|---|
| 選擇題選項數 | 2–5 |
| 配對組數 | 2–10 |
| 避免題幹開頭 | Which of the following |
| 作答說明／題目語言 | 英文、繁中、中英雙語 |
| 教師參考答案、字彙提示、題號 | 提供／省略 |
| 題幹長度 | 簡短、一般 |
| 預設難度 | 基礎、一般、挑戰 |

#### 自由習慣（`kind = custom`）

- 內容：`statement`（一句繁體中文、≤120 字，由模型整理成教學形式）、`scope`（上述七個封閉代碼之一）、
  `valid_at`／`invalid_at`／`superseded_by` 歷程（與封閉習慣相同的 append-only 規則與資料庫 trigger；
  `scope` 也納入不可修改的內容）。`value` 欄位存同一句話。
- 取代：模型可在 `replaces_id` 填目前有效的某項**自由習慣**（講同一件事、不能兩個都照做）；id 不屬於同一位老師、
  已失效或不是自由習慣時當作沒填。頁面寫「和這個習慣很像」，由老師選「取代舊的」（同一個交易內失效舊版並寫入新版）
  或「兩個都留」（確認時送 `keep_both: true`，只新增）。封閉類型一項一個值，要取代哪一項由伺服器決定，不看模型。
- **個人資訊一律不記**。三層防線：
  1. 模型被要求拒絕：涉及特定學生、姓名、班級座號、健康或身心狀況、家庭、成績等可辨識資訊時
     `supported=false`、`reason=personal_information`；
  2. 伺服器再檢查句子（`memory::statement`）：長度 ≤120、單行單句、至少含中文、不含聯絡方式
     （`@`、網址、6 位以上數字）、姓名加稱謂（小明同學、王老師、Tom 同學）、座號／班級編號、
     健康／家庭／成績詞彙、疑似對模型下指令的語句（忽略以上…、system prompt…）。不通過就**不建立候選**，
     紀錄只寫關閉的原因代碼（`statement_personal_information` 等），句子**不寫入**任何資料表或紀錄
     （只存字數 `statement_chars`）；
  3. 老師在按「記住」前會看到完整一句話。
  這些檢查刻意保守（寧可誤擋，老師可改寫）；它們是備援，不保證擋掉所有識別資訊，所以仍需要第 3 層。
- 老師輸入的原始文字（草稿）只存字數與雜湊，見下方〈待 PI 核准〉。通過檢查的句子（模型整理後的版本）
  會存在候選、被記住的習慣與抽取紀錄的 `output`（這是與 v1 的差異：v1 只存封閉代碼）。

**一段話可以有好幾個習慣**（`memory::answer`，每次最多 10 個）：每個習慣各自檢查、各自成為候選，一個不通過不影響其他。設定頁寫的做法都算長期習慣，不必有「之後」「都」；對話與修改指示要明確表示長期才算，夾帶的單次修改（「之後選擇題都用三個選項，這一區改成選擇題」）略過。限定對象的（「單字題的選擇題用四個選項」）是自由習慣，不併進封閉類型；句子寫到的選項數，學習單檢查也接受。設定頁有內容沒列出時，`note` 告訴老師。整理模型由目前生效的文字模型設定（部署的 `AI_PROVIDER`／`AI_MODEL` 為預設，主持人可在後台覆蓋）
決定，不偷偷切換供應商；對話中偵測使用**該工作（那一輪對話、那一次修改）開始時固定的模型**。
未進行付費供應商品質評估；測試使用合成輸入與模型 fixture。

### 對話中偵測（#97）

- **在哪裡**：老師「打給 Manna」的文字——首頁快速輸入開始的備課對話、備課對話中後續的訊息
  （改學習單、問 Manna、再試一次的要求文字）、學習單逐區修改的修改指示、建立學習單時的「教師的要求」。
  **不看**教材、附件、圖片與註記。學習單「教師的要求」只在建立時看（不看之後的自動儲存）。
- **何時**：研究開關開啟、AI 開啟。先過確定性的前置篩選（`memory::persistent::looks_persistent`），沒有命中的文字不呼叫模型。
  主持人可在教師長期記憶設定另開「放寬備課習慣偵測」（teacher_memory_wide_detection，預設關閉）。
  只開總開關時沿用原有固定詞、每位老師最多 5 則待答、15 分鐘防重問。以下為兩個開關都開啟時的規則：
  - 明說長期：以後／之後／每次／每份／一律／不要再／幫我記住…，from now on／every time…。旁邊提到這一份也算
    （「之後選擇題都用三個選項，這一區改成選擇題」）；「讀完之後」「之後再做配對」是步驟，不算。
  - 說自己或學生平常怎樣：我通常／我習慣／我不太出…／我都會…／我的學生比較…／每一課…，I usually／my students need…。
    同一個子句在講眼前這一份（這份、第 2 題、今天）就不算。
  - 都要／一直／固定：整句都沒有提到眼前這一份、也不是在改題目才算。
  - 引號裡的字，和中文句子裡的英文頻率副詞（always、usually），當成教材內容，不算。

  對照例句在 `api/src/memory/persistent_examples.tsv`（自編，不含真實老師或學生資料），測試規定不能比現在差：

  | 例句 | 該抓到：修改前 → 後 | 不該抓到卻抓到：修改前 → 後 |
  |---|---|---|
  | 和規則一起寫的（35＋35 句） | 4 → 35 | 20 → 1 |
  | 沒看過規則的人寫的第一組（45＋45 句），看過結果後再調整規則 | 19 → 40（調整前 34） | 7 → 1（調整前 5） |
  | 沒看過規則的人寫的第二組（40＋40 句），規則定稿後才量 | 17 → 36 | 7 → 4 |

  這只是要不要問模型；命中後仍由模型判斷是不是單次要求，老師按「記住」才存。
- **怎麼做**：命中的文字（≤1,000 字）在**背景**送 `teacher_memory_extract`，不拖慢本次對話。
  輸入是文字、出處（哪一種輸入）、老師目前有效的習慣（≤30 項全給，更多時給全部封閉習慣與最相近的自由習慣）。
  輸出 `habits`（每項 `kind`、`value`／`statement`／`scope`、`replaces_id`）與 `reason`；
  檢查（封閉詞彙、自由句子、scope）不過的那一項不建立候選。每次呼叫是獨立的 `ai_interactions`，
  `input_snapshot.source` 記出處（`prep_turn` 含 session／turn／entry、`block_revise` 含 worksheet／proposal、
  `worksheet_request`）。單次要求、不支援、含個人資訊、已經記住、已達 100 項的不建立候選。
  同樣的文字在同一段對話（或同一份學習單）24 小時內不重複詢問，換一段對話則是 15 分鐘內；
  同一段對話（或學習單）同時等待回答的建議最多 5 則，別段對話沒回答的不佔名額。
  按「不用」後，同一段對話或學習單不再提出新建議，即使換句話說也一樣。修改不算拒絕。
- **可以回答多久**：15 分鐘。到期不能確認，保留原句，不算已記住。到期後首次清查記一次 no_response／expired。
- **老師看到什麼**：該訊息旁的「要記住這個習慣嗎？『…』」，按鈕「記住」（走與設定頁相同的確認路徑：
  同樣的檢查、歷程與索引更新）、「不用」（記 reject）、「修改後記住」（開啟原本的習慣對話框、預填句子）。
  會取代既有的固定類型時顯示「會取代：『…』」；和既有的自由習慣很像時，「記住」換成「取代舊的」和「兩個都留」。第一則建議附一次性說明：Manna 只會在你按「記住」後才記，可隨時停止使用。
  等待中的建議也列在「我的學習單設計習慣」（標題「Manna 問你要不要記住的習慣」），在那裡按「記住」照舊立即記住。
  逐區修改的建議：學習單頁的問句固定在畫面上方（捲到下面的區塊也看得到，「已記住」幾秒後收起）；
  備課對話中則出現在底部輸入列上方，只列這段對話的學習單。送出「改這一區」後頁面立刻重新讀取建議
  （修改建議要按「採用」才改版本，所以不能只等版本改變）。
- **研究紀錄**（不含老師的文字）：`memory_detection_run`（出處、結果 `candidate`／`not_persistent`／`refused`／
  `already_active`／`limit_reached`／`failed`、拒絕原因）、`memory_candidate_detected`（出處、kind、scope）、
  `memory_candidate_shown`（頁面顯示時回報，只記一次）、`memory_confirmed`、`memory_candidate_dismissed`、
  `memory_candidate_edit_requested`、`memory_candidate_expired`，與 `teacher_decisions`（adopt／reject／revise／no_response）。

#### 整理呼叫的紀錄（`teacher_memory_extract`）

- 回覆落在封閉詞彙內時（每項的 `kind`∈KINDS 或 `custom`、`value`∈VALUES、`scope`、id，以及 `reason`），
  **一律保存在 output**，伺服器拒絕的也保存，`check_results.reasons` 寫原因：`unsupported`、`not_persistent`、
  `value_not_allowed_for_kind`、`scope_not_allowed`、`statement_*`。
  自由句子只有通過個資檢查才寫進 output（否則 `statement: null`，只留 `statement_chars`）。
- 其他回覆（可能含自由文字）不保存，`error_detail` 只寫失敗類別，不寫供應商本文
  （本文可能引用草稿）：`bad_format: …`、`refusal: …`、`http_error: HTTP 503`、
  `http_error: network error`、`timeout: …`。

#### ⚠️ 待 PI 核准：原始草稿只存雜湊與字數

老師輸入的原始草稿（我的學習單設計習慣、備課對話訊息、逐區修改指示、學習單要求，視出處而定）只在整理請求的記憶體中存在，會傳給已設定的模型，但**不寫入** Postgres／
Graphiti／研究紀錄。研究紀錄只有其字數與 SHA-256 摘要（`input_snapshot.draft`）及不含草稿的
完整提示詞／版本。因此 **無法從研究紀錄重播或還原原始草稿**。這是實作者採取的隱私預設，
與「每次模型呼叫輸入都可追溯」的研究原則有出入，**尚待 PI 正式核准**；若 PI 決定要保存全文，
需另行調整（並評估學生資訊的風險）。

確認後的習慣、生成時附加的內容、Graphiti 的全部模型請求／回覆則完整可追溯。
Graphiti 的 episode 只有程式產生、老師確認過的習慣句子，不包含原始對話／教材／草稿。
新增封閉習慣類型需擴充代碼、驗證與 canonical renderer；自由習慣不需要。
（備課對話的訊息與修改指示本來就存在各自的資料表；記憶系統不另存，也不從那裡讀回。）

## Phase 1：Postgres 正本

Migration `0040_teacher_memory.sql`、`0041_memory_sidecar_version.sql`、
`0042_teacher_memory_hardening.sql`（0040／0041 未修改；所有修正都在新的 0042）、
`0046_memory_in_conversation.sql`（自由習慣、候選的出處、embedding、增量索引；同樣不修改舊檔）：

- `memory_candidates`：老師專屬的安全預覽，15 分鐘有效，確認或取消（`cancelled_at`）只能一次。
  0046 加 `source`（`manual`／`prep_turn`／`block_revise`／`worksheet_request`）、連到出處的 id、`scope`、
  文字摘要 `source_digest`（不存文字）、`shown_at`、`expiry_logged_at`。
- `teacher_memories`：`valid_at`、`invalid_at`、`superseded_by`、失效原因及整理 interaction。
  資料庫 trigger：
  - 禁止 DELETE 與 **TRUNCATE**；
  - INSERT 必須是有效狀態（無 `invalid_at`／`superseded_by`／原因），`valid_at` 必須是該交易內
    的資料庫時間（不能補登過去或未來）；
  - UPDATE 只允許第一次失效，內容與確認時間不可改，`invalid_at` 必須是當下時間；
  - `superseded_by` 必須是**同一位老師、同一類型**、在失效同一時點生效的新版本（commit 時檢查）。
  停止使用保留研究歷程，並非個資硬刪除。
- 確認與停止使用鎖該老師列；取代、時點與索引 outbox 在同一交易內完成。
  同一**封閉類型**只能有一項有效（0046 起這個唯一索引不含自由習慣）；每位老師最多 100 項有效習慣，
  計數在同一個鎖內檢查。過期、已取消或與目前版本不一致的候選回 409，必須重新預覽。
  同時確認同一預覽、同時兩個取代、確認與停止使用同時發生，都只會有一個成功（測試涵蓋）。

## Phase 2：Graphiti 索引（可選）

Rust API → 內部驗證 HTTP → 自寫薄 FastAPI sidecar → graphiti-core **0.32.1** → FalkorDB。
只需要維護 `memory-sidecar/app.py`。採薄服務而非官方參考 REST server，原因是官方
`POST /messages` 先回 202，工作留在不持久的程序內佇列；這裡需要同步完成回覆與
每個老師／revision 專屬的模型追蹤 token。來源：
[官方 0.32.1 ingest](https://github.com/getzep/graphiti/blob/v0.32.1/server/graph_service/routers/ingest.py)。

**索引只產生研究用的排序 metadata，永遠不改變提示詞內容或順序。** Graphiti 失效、離線或
不相容時，生成照常帶入全部有效正本。

### 啟用條件

主服務同時設定 `GRAPHITI_URL`、`GRAPHITI_TOKEN`、`MEMORY_PROXY_URL` 才代表部署接線完整
（`graph_enabled`）。缺少接線時不啟動 worker／內部連接埠、不排入索引工作，管理頁計數為 0。

接線完整時，worker 與內部連接埠會啟動，即使環境的文字模型預設關閉。文字模型以**目前生效設定**
為準（包含啟動後載入的管理員覆蓋），必須為 `openai` 或 `openai_compatible` 且有對應 key／位址；
embedding 必須為 `openai_compatible` 且有 `EMBEDDING_BASE_URL`，才能領取索引工作或搜尋。
管理頁 `providers_ready` 回報這項能力，`compatible` 則獨立表示 sidecar 健康與介面相容。

provider 不可用時只使用 Postgres，正本修改仍排入 outbox，待同步數仍可見；不領取 lease、
不增加失敗次數。主持人切到可用文字模型後，下一次 worker 輪詢（最多約 10 秒，仍依健康快取／
既有退避時間）自動接續。已啟動的索引工作使用原本固定的模型完成。embedding 與接線設定仍來自
環境，修改後需要重新部署。

worker 啟動時會比對每位老師最後變更時間與已發布快照時間，自動排入需要重建的老師
（`indexed_snapshot_at`），也可以按「從正本重建」。

### 同步、搜尋、失敗與重建

1. 每次確認／停止使用（有設定索引時）在交易內增加 `memory_indexes.revision`，並把**被改動的那一項**
   寫進 `memory_index_ops`（`add` 新確認的習慣、`remove` 被停止或取代的習慣）。worker 每 10 秒接手；
   lease 10 分鐘，HTTP 索引上限 8 分鐘。中斷後 lease 到期就能由新程序恢復。
2. **完整重建**（沒有已發布的 group、PI 按「從正本重建」、核心版本改變、group 不見、啟動時發現快照過時）：
   每次嘗試使用獨立 group（老師 + revision + 隨機碼），把 **目前有效的正本快照**
   按確認時間順序寫入。`reference_time` 使用老師確認時間，不用索引重建時間。
   **增量更新**（一般的確認／取代／停止使用）：sidecar `POST /index` 的 `mode: "delta"` 對**已發布的 group**
   只加入新確認的習慣（`memories`）並移除被停止的習慣的 episode（`remove_ids`，Graphiti `remove_episode`，
   不呼叫模型）。一次最多處理 25 項，其餘留在佇列，處理完才讓 `indexed_revision` 追上。先加入又停止、
   尚未索引的習慣不會被加入。sidecar 回 409（group 不見了）時標記 `full_rebuild`，下一輪改做完整重建。
   增量工作不產生新 group，也沒有舊 group 要清除。
3. 寫完、版本相符、而且 **lease 仍有效、revision 未變** 時才 CAS 發布，並記下建立它的核心版本
   （`indexed_graphiti_version`）。索引期間老師又改了習慣：舊 revision 不發布，該次 group 排入清除，
   下一輪重建最新快照（測試涵蓋）。
4. HTTP／模型錯誤指數退避，最長 1 小時；失敗時重新檢查 sidecar 健康狀態。
5. 搜尋使用 **BM25 + RRF**，不呼叫 LLM 或 embedding；查詢只有 canonical 習慣。只送 FalkorDB
   **唯讀查詢**（`GRAPH.RO_QUERY`），sidecar 也先確認 group 存在，**搜尋絕不會建立或重建 group**。
   排除 `invalid_at`／`expired_at` 的事實，以 episode 來源回傳 id，Rust 再與本人有效 id 取交集。
6. 以下情況不搜尋、改為排入該老師重建（`reindex_requested`）：
   - 已發布 group 由不同的 graphiti-core 版本建立（核心升級後）；
   - sidecar 回報 group 不存在（`missing`）或沒有任何 episode（`empty`），但 Postgres 有有效習慣。
7. 清除：`memory_index_garbage` 持久記錄未發布的嘗試（15 分鐘後）與被取代的 group
   （2 分鐘寬限，讓進行中的搜尋結束）；**目前發布的 group 永不刪除**，即使誤排入。
   worker 每 10 分鐘列出 FalkorDB 中的 Manna group（`GET /groups`），沒有任何紀錄指向的
   （例如舊版 sidecar 搜尋時意外建立的空 group）排入清除。FalkorDB 一個 group 是一張圖，清理用 graph delete。

**中文全文檢索的現況**：FalkorDB 全文索引只依空白與 ASCII 標點切詞，一段連續中文是一個 token。
中文事實只有在與查詢共享完全相同的一段文字（或其中的 ASCII 詞如「3」）時才會命中；
模型改寫過的中文事實通常查不到。sidecar 的 Chinese smoke test 記錄了這個行為。這也是
排序只當 metadata、提示詞順序固定的原因。

#### 索引成本（#97）

每項習慣寫入 Graphiti 要數次模型呼叫（擷取實體／關係、去重、embedding）。#82 每次變更都重建該老師的整份快照
（最多 10 項）；上限提高到 100 項後這不可行，所以一般變更現在只索引被改的那一項（成本與習慣總數無關），
完整重建只在上述情況發生，仍是 PI 的「從正本重建記憶索引」。完整重建 100 項仍要數百次模型呼叫、可能超過 8 分鐘
的 HTTP 上限（那次嘗試會失敗並以退避重試；Postgres 不受影響），這是已知限制，**尚未實測**。
索引只供研究 metadata，不影響生成，所以索引落後或失敗不影響老師。API 與 sidecar 的介面版本升為 2（`SIDECAR_API_VERSION`、
`API_VERSION`）；先部署的主服務遇到舊 sidecar 會視為不相容、只用 Postgres，直到 sidecar 也部署為止。

### 模型轉發（只在內部連接埠）

Sidecar 沒有上游 API key。它的 chat／embedding 請求回到主服務的 **內部連接埠**
`INTERNAL_PORT`（預設 **8081**）的 `/api/internal/memory/v1/*`：

- 只在設定索引時開啟；公開的 `PORT`（8080）路由裡**沒有**這些路徑（回 404）。
  主服務 compose 只發布 `127.0.0.1:8080`，nginx／Coolify proxy 只轉到 8080，8081 從未發布。
- 驗證在讀取 body **之前**完成：`X-Manna-Service-Token`（= `GRAPHITI_TOKEN`）**與**
  每個工作的短期 job token（`Authorization: Bearer`，資料庫只存 hash，完成、失敗或 lease 到期即失效）
  都必須正確，否則 401。
- 必須帶 `X-Manna-Memory-Api-Version`（不符 409）；`X-Manna-Graphiti-Version` 必須等於
  **領取工作時檢查到的核心版本**，否則 409（升級途中不混用）。研究紀錄的 `graphiti_version`
  是 API 在領取工作時檢查的版本；sidecar 回報的另記為 `graphiti_version_reported_by_sidecar`。
- 請求只接受白名單欄位，其餘一律 400：
  - chat：`messages`（1–32 則，role 只能 system／user／assistant，內容為純文字）、`temperature`
    （0–2）、`max_tokens`（夾在 256–8192）、`response_format`（text／json_object／json_schema）、
    `n`（只能 1，而且不轉送：預設就是 1，有些模型不接受這個欄位）、`model`（忽略，一律用設定的 `AI_MODEL`）。不接受 `tools`、
    `stream` 等。
  - embeddings：`input`（字串或最多 64 筆，每筆 ≤ 8192 字）、`encoding_format`（float／base64）、
    `model`（忽略，用 `EMBEDDING_MODEL`）。
- 每個工作最多轉發 300 次模型呼叫，超過回 429。
- 每次上游嘗試各自寫 `ai_interactions`（`memory_graph_extract`／`memory_graph_embedding`），
  含實際轉發的 request、revision、版本、`job_call_no`。chat 回覆完整保存；**embedding 回覆只存每個向量
  的維度與 SHA-256**，不存向量本身。失敗的 `error_detail` 分 `http_error`／`bad_format`／`timeout`。
- Graphiti telemetry 在 import 前關閉。任何故障都不改用別的模型。

### 健康檢查與版本

`GET /health`（服務 token）只對 FalkorDB 做一次 PING 並回報：

```json
{"ok":true,"api_version":2,"graphiti_version":"0.32.1","policy_version":"teacher-habits-v1"}
```

不建立 driver、不建索引（索引在 `/index` 建立該 group 時建立一次；每個 group 是獨立的圖）。
Manna 將結果（相容或不相容）**快取 45 秒**，不會在每次搜尋前呼叫；索引失敗時立即重新檢查。
只接受相容的 `api_version`、`policy_version` 及有明確核心版本的回應，不把 graphiti-core
鎖死成某個 patch 版本。離線、缺欄位或不相容時不領取寫入工作、不搜尋圖，直接帶入 Postgres 的有效習慣，
不讓老師的生成請求出錯，也不修改研究開關。服務恢復相容後自動接續（最多等一個快取週期）。

## 獨立 Coolify 資源（先在測試環境）

主服務使用根目錄 `docker-compose.yml`；`memory-sidecar/docker-compose.yml` 是**另一個 Compose 專案**，
只包含 sidecar 與 FalkorDB。兩邊沒有 build 或 depends_on 關係，不合併成同一個 compose。

### 1. 在同一台 Docker 主機建立專用網路

```sh
docker network create --internal manna-memory
```

只給兩個資源使用的 external network，不是所有 Coolify 應用共用的網路。
注意：Coolify 會自動把它自己的「每個資源一個」網路（以資源 UUID 命名，非 internal）接到每個用
`networks:` 的服務上，所以 sidecar 仍能經由該網路連外；`--internal` 只保證 `manna-memory` 這段
不能當出口。FalkorDB 用 `network_mode` 只接本資源的 internal 網路（見下），完全沒有對外路徑。

### 2. 建立記憶資源

在 Coolify 同一主機建立 **Git repository / Docker Compose Application**：

| 欄位 | 設定 |
|---|---|
| Resource name | `manna-memory` |
| Repository | 與 Manna 相同的 GitHub repo |
| Branch | `deploy`（與主服務相同；CI 在 main 測試全過後才快轉，只改 `memory-sidecar/` 時也會快轉，主服務不會因此重新部署） |
| Base Directory | `/memory-sidecar` |
| Docker Compose Location | `/docker-compose.yml`（相對於 Base Directory） |
| Watch Paths | `memory-sidecar/**`（相對於 repo 根目錄） |
| Connect to predefined network | **關閉**；不接全域 Coolify 應用網路 |
| Domains | 留空；sidecar 與 FalkorDB 都不設定網域、不發布 host port |

Environment Variables：

| 變數 | 誰設定 | 值 |
|---|---|---|
| `GRAPHITI_TOKEN` | **人工**（產生一次，兩個資源都填同一個） | 例如 `openssl rand -hex 32` 的輸出 |
| `SERVICE_PASSWORD_FALKORDB` | **Coolify magic variable**（自動產生，不要手填） | FalkorDB 的 `requirepass`，同時傳給 sidecar 的 `FALKORDB_PASSWORD` 與健康檢查 |
| `MEMORY_NETWORK_NAME` | 人工（可省略） | `manna-memory`（預設值） |
| `MEMORY_PROXY_URL` | 人工（可省略） | `http://manna-api:8081/api/internal/memory/v1`（預設值；**8081 內部連接埠**） |

FalkorDB 設定（compose 已寫好）：

- 映像 `falkordb/falkordb:v4.12.0@sha256:7927eb19…`（digest 固定），`BROWSER=0` 關閉內建瀏覽器 UI。
  （`falkordb/falkordb-server` 沒有 v4.12.0 版本，為了不在同一 PR 換資料庫版本，沿用原映像並關閉 browser。）
- `REDIS_ARGS="--requirepass ${SERVICE_PASSWORD_FALKORDB}"`；`FALKORDB_ARGS` 覆寫時保留映像預設：
  `THREAD_COUNT 2 MAX_QUEUED_QUERIES 25 TIMEOUT 1000 RESULTSET_SIZE 10000`。
- **資料 volume 掛在 `/var/lib/falkordb/data`**（映像的 `FALKORDB_DATA_PATH`；舊設定的 `/data`
  不會被寫入，重啟後索引會消失）。
- `network_mode: ${MEMORY_PRIVATE_NETWORK:-manna-memory-private}` + `hostname: falkordb`：FalkorDB 只在本資源的
  internal 網路上（預設名稱 `manna-memory-private`；Coolify 不接受網路欄位裡的巢狀變數或「變數＋字尾」，所以用單一變數加固定預設值），連 Coolify 的資源網路也不接
  （Coolify 不替使用 `network_mode` 的服務加網路）。sidecar 以 `falkordb` 解析它。
- 兩個容器各限 512 MB。這是限制，**不是實測峰值或容量保證**。不要設定固定 container_name。

[Coolify 官方 Compose 說明](https://coolify.io/docs/applications/builds/docker-compose)
說明 Base Directory 與 Compose Location 的組合方式；載入設定後檢查 deployable compose 確實保留
external network、aliases 與 FalkorDB 的 `network_mode`，再部署此資源。

### 3. 設定主服務

主服務保持原本根目錄 compose，設定：

| 變數 | 誰設定 | 值 |
|---|---|---|
| `MEMORY_NETWORK_EXTERNAL` | 人工 | `true` |
| `MEMORY_NETWORK_NAME` | 人工 | `manna-memory` |
| `GRAPHITI_URL` | 人工 | `http://manna-memory:8000` |
| `GRAPHITI_TOKEN` | **人工**，與記憶資源完全相同 | （秘密） |
| `INTERNAL_PORT` | 可省略 | `8081`（預設；不可等於 `PORT`） |
| `MEMORY_PROXY_URL` | 可省略 | `http://manna-api:8081/api/internal/memory/v1`（預設） |

主服務在 `manna-memory` 網路的固定別名為 `manna-api`。**不要**為 8081 設定網域、port 對應或
nginx 轉發。既有 Postgres／MinIO 網路、`127.0.0.1:8080` 入口不變（主服務原本就開啟
predefined network 以連到資料庫；同網路上的其他容器若連到 8081，仍需服務秘密與有效 job token）。
模型仍由 `AI_PROVIDER=openai_compatible`（或 `openai`）、`AI_MODEL` 與對應 key 決定，embedding 設定也留在主服務。
主服務 Watch Paths 設為 `web/**`、`api/**`、`Dockerfile`、`.dockerignore`、`docker-compose.yml`（與 CI 的 `app` 路徑相同），不含 `memory-sidecar/**`。CI 的 deploy job 只在這些路徑有變動時才等主服務的部署，所以兩份清單必須保持一致。

未啟用 Phase 2 時，`MEMORY_NETWORK_EXTERNAL` 預設 false、網路名稱預設 `manna-memory-link`（由 compose 自己建立），
不要求主機預先建 external network；空的 `GRAPHITI_URL`／`GRAPHITI_TOKEN` 不啟動 worker、不開 8081。
Preview／測試資源必須用不同的 network name，避免固定別名指到正式資源。

### 4. 部署後檢查

```sh
# FalkorDB 只在 manna-memory-private 上，沒有其他網路（network_mode）
docker inspect --format '{{.HostConfig.NetworkMode}} {{json .NetworkSettings.Networks}}' <falkordb 容器>
# 資料目錄與 volume
docker inspect --format '{{json .Mounts}}' <falkordb 容器>   # Destination 應為 /var/lib/falkordb/data
# 沒有密碼不能連
docker exec <falkordb 容器> sh -c 'REDISCLI_AUTH= redis-cli ping'   # 應回 NOAUTH
```

再確認兩邊可用固定別名解析、後台顯示記憶介面版本與 Graphiti 版本、待同步／失敗數歸零，
最後由 PI 在後台開啟研究開關。沒有相容模型或 embedding 時，索引不啟用，正本不受影響。

### 本機分開啟動與獨立升級

```sh
# 建好網路及環境變數後，app 與記憶服務屬於不同資源；不要合併成同一個 compose 專案。
# app 的映像平常從 GHCR 拉（正式站那一版）；要跑本機的程式碼，先建同名映像，再用 --pull never 啟動。
docker build -t ghcr.io/richard880502/manna-dls:deploy .
MEMORY_NETWORK_EXTERNAL=true MEMORY_NETWORK_NAME=manna-memory docker compose up -d --pull never
# 第二個命令只部署 memory + falkordb（需要 GRAPHITI_TOKEN 與 SERVICE_PASSWORD_FALKORDB）。
docker compose --project-directory memory-sidecar -f memory-sidecar/docker-compose.yml up -d --build
```

相容的核心升級：修改 `requirements.in`、重新產生鎖定檔、通過 sidecar CI、合併後等 main 的 CI 全過，CI 就快轉 `deploy`，記憶資源依其 Watch Paths 重新部署，主服務則不會。新核心啟動後，舊核心建立的 group 不再被搜尋，worker 依序為每位老師重建。
介面不相容時必須升 `API_VERSION`；主服務會留在 Postgres，直到另外升級支援該介面。
若圖索引格式或核心升級失敗，可先回退記憶資源版本，保留 Postgres 正本，再清空此獨立資源的
FalkorDB volume 並重建。**不要**刪主服務或主資料庫的 volume。

### 鎖定相依套件

`memory-sidecar/Dockerfile` 使用 digest 固定的 `python:3.12-slim`，以
`pip install --require-hashes --only-binary=:all: -r requirements.txt` 安裝。`requirements.in` 是頂層版本，
`requirements.txt` 是含 hash 的鎖定檔，在同一個 digest 的映像中產生：

```sh
docker run --rm -v "$PWD/memory-sidecar":/w -w /w \
  python:3.12-slim@sha256:5e2bdb1b0d542d5039cffb8181c65930093949194a65c365dfb1b0fe13a4fa5b \
  sh -c 'pip install -q pip-tools==7.5.2 && pip-compile --allow-unsafe --generate-hashes \
         --no-emit-index-url --strip-extras --output-file=/tmp/r.txt requirements.in && cp /tmp/r.txt requirements.txt'
```

### 備份還原與回復

Coolify Postgres 備份涵蓋所有正本、歷程、研究與 outbox 表。`memory-graph` volume
不在該資料庫備份範圍；它可整個丟棄再由正本重建。

1. 還原 Postgres；啟動 sidecar 與空 FalkorDB（API 暫時依正本工作；搜尋發現 group 不存在時自動排入重建）。
2. PI 到後台按「從正本重建記憶索引」，或 `POST /api/admin/memory-index/rebuild`。
3. worker 重新寫每個老師有效的習慣，使用原確認時間，等待待同步／失敗數歸零。
4. 若需停止介入，PI 關閉研究開關；若需停用索引，清空主服務的 `GRAPHITI_URL`／`GRAPHITI_TOKEN`，
   並獨立停止記憶資源。不要移除 Postgres 表；老師歷程與研究紀錄應保留。

## API

所有教師端點要求有效登入，僅能讀寫本人：

| 方法／路徑 | 輸入／用途 |
|---|---|
| `GET /api/me/memories` | 全歷程（含 `kind`、`scope`）、研究開關、`max_active`（100）、`scopes`、`pending`（等待回答的建議）、`graph_enabled`、索引狀態（未設定索引時 `index: null`） |
| `POST /api/me/memories/preview` | `{text}` → `{candidates:[{id,statement,kind,scope,replaces_id,replaces_statement}],note}`；`note` 說明沒列出的部分，沒有時 `null` |
| `POST /api/me/memories` | `{candidate_id,confirmed:true}` 確認 → `{id}`（加 `keep_both:true` 為「兩個都留」）；與有效習慣相同 → `{id,unchanged:true}`；`{candidate_id,confirmed:false}` 取消／不用 → `{ok,cancelled:true}`（加 `edit:true` 為「修改後記住」）；過期／已確認／已取消／過時／已有 100 項（非取代）409 |
| `GET /api/me/memories/candidates` | 對話中偵測到的待回答建議；`?prep_session_id=` 或 `?worksheet_id=` 篩選 |
| `POST /api/me/memories/candidates/{id}/shown` | 頁面已顯示建議（只記一次） |
| `DELETE /api/me/memories/{id}` | 停止使用本人有效的習慣 |
| `GET/PUT /api/admin/memory-settings` | PI；`{enabled, wide_detection?}`（未指定保留原值）與 `graph_enabled` |
| `GET /api/admin/memory-index` | PI；`{pending,failed,graph_enabled,providers_ready,compatible,sidecar}`（未設定索引時皆為 0／false） |
| `POST /api/admin/memory-index/rebuild` | PI；從全部正本完整重建（一般變更是增量索引） |

內部連接埠（`INTERNAL_PORT`，不經 proxy）：

| 方法／路徑 | 用途 |
|---|---|
| `POST /api/internal/memory/v1/chat/completions` | 服務秘密 + job token + 版本 header；白名單欄位；研究轉發 |
| `POST /api/internal/memory/v1/embeddings` | 同上；batch ≤ 64 |

Sidecar（只在記憶資源內部，服務 token）：`GET /health`、`POST /index`（`mode: full｜delta`、`remove_ids`；delta 在 group 不存在時回 409）、`POST /search`
（回 `{memory_ids, group: ok|missing|empty}`）、`GET /groups`、`DELETE /groups/{id}`（冪等）。

## 驗證

- API（`api/tests/admin_ai/teacher_memory.rs`）：確認前不存記憶、取消送到伺服器並記錄、跨老師隔離、
  取代／移除歷程、相同習慣重複確認不新增版本、trigger 擋補登／預先失效 INSERT、TRUNCATE、
  跨老師 superseded_by；開關關閉時每個步驟提示詞逐字不變、檢查規則不變；開關開啟時只有名單內步驟
  帶入、紀錄附加內容與版本；端到端學習單（開關關：4 個選項；開：3 個選項且不需修復）；試產生；
  同時確認／取代／停止使用；索引失敗重試、lease 復原、索引期間有新變更不發布、核心升級／group 消失
  觸發重建且不搜尋、清除不刪已發布 group 並回收孤兒 group、健康檢查快取、不相容（介面與 policy）
  回到 Postgres；轉發只在內部連接埠、先驗證再讀 body、服務秘密與 job token、版本 header、
  欄位白名單、n／max_tokens／batch／每工作次數上限、embedding 只存維度與 hash。
- 對話中偵測（`api/tests/admin_ai/memory_in_conversation.rs`）：前置篩選命中／未命中（含單次要求）；單次要求
  `persistent=false`、個人資訊被拒（句子不寫入任何表）、不合格的句子、`replaces_id` 檢查；備課訊息與逐區修改產生候選
  （顯示、確認建立記憶與歷程、不用記 reject、修改記 revise、過期、重複文字不再詢問、已記住不再詢問）；開關關閉不偵測；
  100 項上限（含取代）；scope 篩選與前 K 項選擇寫入 snapshot（fake embedding）、無 embedding 時改取最近確認、
  項數少時不呼叫 embedding；封閉類型不變（選項數放寬仍有效）；增量索引只送被改的習慣、取代時移除舊的、完整重建、
  group 不見後改完整重建、分批 25 項。
- Web：先預覽再明確確認、取消送到伺服器、重複確認提示、取代提示與歷程、停止使用二次確認、
  PI 開關與索引重建；對話旁的「要記住這個習慣嗎？」記住／不用／修改後記住；很多習慣時分組、搜尋與「N / 100」。
- Sidecar（`memory-sidecar/test_app.py`、`test_deployment.py`）：服務驗證、canonical episode／reference_time、
  失效／過期事實過濾、搜尋只用唯讀 driver 且不建立 group、missing／empty 回報、`/health` 只 PING、
  SDK 實際送出的欄位都在 API 白名單內且帶兩種憑證；真正的 Graphiti + FalkorDB 寫入／搜尋／清除、
  刪除後搜尋不會重建 group、中文全文檢索現況（模型／embedding 為合成 fixture）；兩份 compose 的
  網路隔離、FalkorDB 只在 private 網路、volume 路徑、密碼與 browser 設定、8081 不發布。

```sh
python -m pip install --require-hashes -r memory-sidecar/requirements.txt
python -m unittest discover -s memory-sidecar -v
# 有測試 FalkorDB（--requirepass）時：
MEMORY_SMOKE=true FALKORDB_HOST=127.0.0.1 FALKORDB_PASSWORD=<密碼> python -m unittest discover -s memory-sidecar -v
```

CI 的 `memory` job 在 `memory-sidecar/**`、`api/src/memory/**` 或根目錄 `docker-compose.yml` 變更時執行
上述測試（FalkorDB 服務同樣關 browser、設密碼）、兩份 Compose 的檢查與 sidecar 映像建置；
單改 sidecar 不觸發主應用建置／部署。

## 待 PI 核准（#97）

1. **偵測本身**：老師在對話裡打的文字（只有命中前置篩選的）會在背景送給目前設定的模型整理（與設定頁的整理同一個模型與隱私處理，
   原文只存字數與雜湊）。這是新的模型呼叫與新的資料流，雖然仍須老師確認。
2. **自由習慣的內容留存**：通過檢查的一句話（模型整理後的版本）會存在資料庫、研究紀錄與（若啟用）Graphiti；
   個資檢查是模型指示加伺服器的保守規則加老師確認三層，**不保證**擋掉所有識別資訊。
3. **上限由 10 項提高到 100 項**，帶入提示詞的自由習慣最多 12 項（依相關度或最近確認），改變介入強度；
   研究者可由 `selection` 紀錄重建每次實際帶入的習慣。
4. 原始草稿只存雜湊與字數（沿用 #82 的待核准事項，現在涵蓋更多輸入處）。
5. 一般變更改為增量索引；完整重建 100 項的成本與時間尚未實測。

### 班級記憶接入備課（草稿，尚未通過模型審查）

總開關、class_memory、class_memory_prep 都開啟才查詢，而且只用在寫學習單；備課聊天、教學活動和初稿檢核都不帶入。以老師、班級、教材和設定項目限制有效範圍。排序前先由固定規則（class_relevance.rs）決定是否帶入，不靠模型自己忽略：

- 只帶這份學習單有的區塊（第一次產生時依設定或版型判斷）；「不設」某區塊的紀錄不帶。
- 老師改寫過的紀錄：句子仍是系統的固定句型（例如只改數字）才照上面的規則帶；其他自由文字一律不帶。
- 句型學習單的選擇題固定 4 個選項，所以不帶任何選項數的紀錄。
- 選項數少於 2 的紀錄不帶，也不會讓只有一個選項的選擇題通過檢查。

實際帶入的活動選擇題選項數也併入一般學習單的活動題檢查，所以班級用 3 個選項時，4 個或 3 個選項都能通過。

聊天曾試過「老師的要求提到該項目才帶」。離線評測（不用模型，門檻事先寫定）沒過門檻，所以聊天不帶，關鍵字規則也已移除：32 題無關要求擋掉 29 題（門檻 30），20 題該帶的帶到 11 題（門檻 16）。題目留在 `api/src/memory/class_relevance_block.json` 和 `class_relevance_carry.json`；當時的規則和固定這個結果的測試在 commit `a40a253d`。這 52 題已經看過，要再試別的規則須另出新題。

沒有帶入任何紀錄時，提示詞與功能關閉時逐字相同。全部被規則擋下時，研究事件 status 記 not_relevant，not_relevant 列出被擋的 ID（聊天和教學活動有紀錄時都是這個狀態）。「這次不要用」排除的仍記在 removed。

pgvector 依本次要求排序，沒有向量時採最新確認順序。向量最多等 250 毫秒，太慢或失敗就改依確認時間排序（候選範圍不變），整次查詢仍以 500 毫秒為限，超過即放棄。研究事件 ranking 記錄排序方式：vector、recent（沒有向量服務或沒有要求文字）、recent_fallback（向量失敗）。研究事件 used 表示放進提示詞的 ID，不能證明模型有採用。「這次不要用」在整段備課期間有效，涵蓋屬於同一對話的所有學習單；在學習單上按，也作用於它所屬的對話。對已被編輯取代的紀錄按下時，排除會跟著編輯記到目前的文字；被新確認的紀錄取代則不跟。別段備課不受影響，既有結果不改寫。

僅在隔離的本機 manna_memory_eval 設定核准模型後，從 api 執行
`cargo test --locked -j1 --test admin_ai approved_class_memory -- --ignored --nocapture --test-threads=1`。
固定閱讀三選項及單字五選項兩題，不得引入無關拍手活動。mask 0 無記憶、1 只有相關、2 只有無關、3 混合。逐筆人工核對題目、選項及步驟，分報遺漏和誤用，呼叫失敗另計。這是小型離線驗收，不能取代完整工作流程審查或 150 題檢索評測。
