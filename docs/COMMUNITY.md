# 社群

老師可以選擇把自己的學習單分享出來，其他老師可以瀏覽、收藏，或「拿來改」成自己的副本。
分享時可以附說明文字、連結和圖片，也可以分享不是學習單的「資源」（影片、文章、圖片，加上自己的話）。
牆上的每一則東西都是一筆「貼文」（`community_posts`），之後的留言、讚、追蹤都指向它。
這是研究平台：老師只用研究代號識別，隱私與研究紀錄比功能完整更重要。原則：**老師看不到彼此的私人資料**，
只看得到對方用同一個名字分享的作品，以及對方自己選擇放上名片的資訊（#313「名片」；在那之前老師連「這位老師還分享了什麼」都看不到）。
端點契約見 [API.md](API.md)「社群」。

## 研究開關

- `app_settings.community_enabled`，預設**關閉**，只有主持人（`pi`）能改：`GET`／`PUT /api/admin/community-settings`，
  後台管理 →「模型與研究設定」有一張「社群」卡片，「總覽」有一列。
- 每次改動寫一筆 `usage_logs`（`setting_changed`，`key`、`from`、`to`），和教師長期記憶的開關一樣。
- 關閉時：所有社群端點回 503「社群功能目前沒有開放。」（包括分享、取消分享），側邊欄沒有「社群」，
  `/community` 會導回首頁，學習單頁也不再顯示「改編自」。`GET /api/config` 的 `community_enabled` 帶著開關狀態，網頁靠它決定要不要顯示。
- 第二個開關 `app_settings.community_resources_enabled`，**預設開啟**（沒有儲存值就是開），同樣只有 PI 能改（`PUT` 的 `resources_enabled`），
  同樣記 `setting_changed`。它管所有自由文字：說明文字、連結、圖片和資源貼文；分享學習單本身不受它影響。
  關閉時：資源與圖片端點回 503「說明文字與資源分享目前沒有開放。」；分享學習單時帶非空的 `note`／`links` 被拒絕（503）；
  學習單的回應 `note: ""`、`links: []`、`images: []`、`has_note: false`；已存的內容一律不刪。
  `GET /api/config` 的 `community_resources_enabled` 在主開關關閉時一律是 false。
- 關閉**不會**清掉分享的設定：老師分享的狀態與收藏都留著，只是看不到；再開啟就回來。
  需要真的撤回時，由老師自己取消分享。

## 貼文（資料模型）

- `community_posts`：一筆貼文。`kind = 'worksheet'`（每份學習單最多一筆，`worksheet_id` 唯一）或 `'resource'`。
  `share_name`、`shared_at` 同時有或同時沒有；`shared_at` 為空＝不在牆上（草稿或已取消分享）。取消分享**保留**貼文，
  所以說明、連結、圖片和收藏在再次分享時都回來。`hidden_at`／`hidden_by`＝主持人下架（見「主持人隱藏貼文」）。
- 學習單的分享狀態（是否分享、怎麼顯示名字、是否允許改編）**只**存在貼文裡；`visible(alias)` 是「這份學習單在牆上」的唯一判斷：
  學習單沒被刪，而且它的貼文 `shared_at` 不為空、`hidden_at` 為空。
- 說明文字放在貼文的 `body`（學習單貼文的 `title` 是空的，標題用學習單自己的）。

## 分享什麼

- 分享是老師對**自己的一份學習單**做的選擇（只有擁有者；別人的學習單回 404），預設不公開。
  學習單要已經產生內容才能分享（`generated`）。
- 分享時老師選：名稱怎麼顯示（`name` 顯示她的**公開名稱**，名字連到她的名片並帶大頭貼；`anonymous` 顯示「一位老師」；還沒有公開名稱時可以在分享視窗直接填，會存進帳號；網頁預設：已經有公開名稱就先選公開名稱，沒有就先選匿名，分享過的貼文則保留上次的選擇；API 本身沒有預設，`name` 沒帶且貼文沒有存過的選擇時回 400）、
  是否允許改編（預設允許）。網頁在打開開關前會先跳出說明視窗（別人看得到什麼、看不到什麼、可隨時撤回）。
- 分享的是這份學習單的**目前版本**：老師之後修改，別人看到的也跟著變。取消分享立即生效（每一次讀取都檢查貼文）。
- 分享時還可以附 說明文字（≤ 2000 字）、連結（≤ 5 個，只收 `http`／`https`）和圖片（≤ 4 張）；需要第二個開關。
  這些**所有老師都看得到**，網頁會提醒不要放學生的姓名、照片或成績。說明文字、連結名稱都不進研究紀錄。
  圖片在按下「分享」／「儲存設定」時才上牆，按「取消」什麼都不變（見「圖片」）。
- 名稱選匿名，是對**其他老師**匿名：主持人（研究團隊）管理社群時看得到每則貼文是誰分享的（見「主持人隱藏貼文」），
  兩個分享視窗在名稱選項下都明講。
- 已經做出的副本留在各自的老師那裡；取消分享不會收回。
- **從「我的備課」分享**（#253）：社群打開時，「我的備課」每一列有學習單的都多一個「分享」（已分享的顯示「已分享」；備課對話有好幾份學習單時見下方），
  卡片和清單兩種檢視都有。按下去先讀那份學習單的分享狀態（`GET /api/worksheets/{id}/share`，形狀和「我的分享」的一列相同），
  再開同一個分享視窗；「已分享」開的是分享設定，裡面多一個「撤回分享」（立即撤回，不再確認，和「我的分享」的開關一樣）。
  備課對話的那一列用 `sheets`（見 docs/api/prep.md）知道這段對話做過、還在的每一張學習單，依輪次順序（`seq`）：
  只有一張時按鈕和以前一樣；有兩張以上時「分享」開一個選單讓老師挑要分享哪一份，順序和備課對話頁的選擇器相同
  （先「原本的學習單」＝開啟這份對話的那張（`source_worksheet_id`），再「第 N 則」、「第 N 則・差異化學習單」等），
  挑完開和「我的分享」同一個分享視窗（不再只分享最新的那張，較早的也不必跑到「我的分享」）。
  按鈕文字說的是分享過什麼，不管是在這裡或社群→「我的分享」分享的：沒分享過是「分享」，一份是「已分享：第 2 則・差異化學習單」，好幾份是「已分享 2 份」。
  還沒產生內容的學習單、沒有學習單的列（從沒做過學習單的課堂活動或問 Manna 對話、逐步設計的課例）都沒有這個按鈕。
  清單靠 `WorksheetSummary.shared` 知道哪些已分享（被主持人隱藏的仍算已分享，分享設定視窗裡會說）。

## 別人能看到什麼

探索、收藏、預覽只回這些：編號、標題、顯示名稱（依 `share_name`）、分享時間、收藏數與改編數、
`is_mine`、`saved`、`allow_remix`、學習單類型（`output`）與版本（`levels`）、封面或預覽的**學生版學習單**（印在學習單上的內容）。

- 預覽是學生版的投影：沒有參考答案、依據、教師備註、評分說明；教材只出現在「該版本自己會印的原文」。
- 貼文的圖片只有**已儲存**（`published`）的，而且只在貼文在牆上時；擁有者正在編輯、還沒按分享／儲存的圖片別人讀不到（404）。
  不回教材庫的資料、`material`、段落、教師的要求、備課對話、記憶、AI 呼叫紀錄，也不回任何擁有者的內部編號
  （`teacher_id`、`lesson_id`、`class_id`、`prep_session_id`、`interaction_id`、`material_id`…）。
- 唯一的例外是作者自己逐筆勾選的「教師歷程」（見下面），而且只有拿來改或挑大題的老師，在自己的副本旁邊看得到；
  探索、收藏、預覽都不列，也不提有沒有。
- 研究代號**從不**給其他老師看（只有主持人看得到）。名字在查詢裡就只選出公開名稱（`owner_code!()`），匿名貼文什麼名字都不選，不只是回應時遮掉。
- 圖片：預覽裡的圖用 `GET /api/community/worksheets/{id}/images/{image_id}` 讀，只有分享中、該位置**目前**的圖才讀得到。
- 封面是學生版開頭的 2 個區塊、每區 3 題（不含圖與答案），網頁用真正的學習單元件縮小畫出來，不產生圖片。
- 收藏與改編只有**次數**，沒有誰：擁有者看不到誰收藏、誰改編。

## 收藏

收藏的是一份分享中的學習單（不能收藏自己的）。收藏記在 `community_saves(teacher_id, post_id)`，
取消分享或刪除後，那一筆從收藏清單消失（清單回 `unavailable` 數量），重新分享時又會回來。

首頁「從範本挑選」的「我的收藏」會列出仍在分享的收藏。選用時呼叫
`POST /api/community/worksheets/{id}/template`，把分享出去的最新學生版區塊結構做成呼叫者自己的 ready
版型；端點只接受呼叫者已收藏且仍在分享的學習單。轉換只讀分享學習單本身已公開的區塊、題型、指示與提示框，
不讀、不複製原作者私人版型的 style notes、原檔或教材庫資料。

## 拿來改

`POST /api/community/worksheets/{id}/remix`：只有貼文的 `allow_remix` 為真、不是自己的、仍在牆上時，
替呼叫者做一份**私人副本**（不公開，`remixed_from` 指回原件）。權限在交易裡重新檢查，並以 `FOR SHARE`
鎖住學習單和它的貼文（和「挑大題合成」同一個做法）：已經在進行中的取消分享或主持人隱藏以取消為準。

同一交易也把原件加入「我的收藏」。已收藏時保留原收藏時間，不重複記錄 `community_save`。取消收藏不影響副本。
原版分享時附的連結和同名義公開關聯資源的連結，會在副本的「搭配資源」即時顯示。原版或資源下架時移除相應連結，私人掛載項目不公開。

同一交易裡替原作者寫一則 `borrowed` 通知（「有老師借用了〈標題〉」）；通知只帶學習單編號和標題，不含借用者的任何身分，
作者看不到是誰（見 API.md「通知」）。

副本帶走：標題、教材文字（段落，沒有它副本無法重新產生或改寫）、學習單設定、最新版本的內容（含參考答案、依據、
評分說明）與圖片（圖片檔共用同一個儲存物件，各自有自己的資料列）。

副本**不帶**：課例、班級、備課對話、版型、課例 SOP 版本、教材庫來源（`material_id`、教材來源備註）、
教師的要求、教師寫的備課想法（brief）、註記／建議／修改歷程，以及內容裡指向原作者 SOP 與版型的編號；
區塊的**教師備註**（`teacher_notes`，分享視窗承諾其他老師看不到）和區塊的 `message`（原作者自己產生時留給她的提示：
哪一步沒產生成功、這區要她提供素材，屬於她帳號的 AI 呼叫結果）都清空（`drop_author_notes`）。
檔名重新依教材產生。副本的版本紀錄從 1 開始。

副本的學習單頁顯示「改編自「標題」（顯示名稱）」，只在原件還在牆上（分享中、沒被主持人隱藏）、開關也開著時顯示；
之後原件取消分享或被隱藏，副本就不再提它。顯示名稱和其他地方同一條規則：依原件貼文**現在**的 `share_name`，匿名時查詢不選任何名字。
原件只累計「被改編幾次」（含副本之後被刪除的），沒有名單。

> 取捨：允許改編就代表改編的老師會拿到教材文字與參考答案（但沒有教師備註）；分享說明視窗有明講。不想給就把「允許改編」關掉。

## 分享教師歷程（#713）

分享學習單時，作者可以另外勾選自己怎麼設計它的紀錄；拿來改或挑大題的老師，在副本的每個大題旁邊打得開。
程式在 `api/src/community/process.rs`（儲存、採用、讀取）與 `process/candidates.rs`（有哪些可以勾）。

- **可以勾的紀錄**只有這份學習單自己的，每一筆有固定的 `ref`：
  單元想法（`core`，教學前最新一版的每個回答）、備課對話（`chat`，做完的輪次與「改這一區」，老師的要求和 Manna 的回應各一筆；只按按鈕、沒有打字的要求不列）、
  學習單版本（`version`，每一版改了哪些區塊）、課堂書籤（`bookmark`）、課後補寫（`followup`）、課後反思（`reflection`）。
  班級、學校、學生名單和其他學習單的紀錄都不會列出來。
- **說明**（`own: true`）是作者自己寫的字；Manna 的回應和學習單版本可以分享，但不算說明。
- 學習單版本只讀**學生版**（第一個級別），沒有參考答案、依據和教師備註。連續的手動編輯、字詞、圖片修改合成一筆；
  前面多一區或少一區造成的字母、題號變動不算改了內容。
- **存的是當時的文字**：每次儲存分享時，勾選或文字和上一次不同才寫一個新的 `community_process_versions`。
  之後作者改了單元想法，已分享的文字不變，要再儲存一次才會換。紀錄被刪掉後仍列在視窗裡（存下來的文字），讓她能取消勾選。
- **採用時記一列**：`remix` 與 `compose` 在同一個交易裡，替副本每個來自別的老師的區塊寫一列 `community_adoptions`：來源、
  真正複製的版本號（`source_version_no`）、當時打得開的項目（`item_ids`）、裡面有沒有說明（`explained`）。來源那一列已鎖住，
  所以讀到的是完整的一次勾選。副本的副本只記直接的來源，也不帶原作者的說明。
- **打不打得開每次讀取時決定**：來源在牆上（`visible`）、開關開著，而且作者最新的勾選還有那個 `ref`。所以撤回分享、主持人隱藏、
  刪除學習單、取消勾選其中一筆，都立即打不開（直接呼叫端點也一樣，404）。資料列都留著。
- **撤回之後再分享，歷程不會自己回來**：現在沒有在分享（第一次，或撤回之後）而請求沒帶 `process`，就是只分享學習單；上一次有勾選時，
  同一個交易寫一個空的新版本。作者在視窗裡看到並勾選、送出 `process`，之前的副本才又打得開那幾筆。分享中改選項而沒帶 `process` 則維持不變。
- **第一次打開**：說明真的顯示在畫面上時，網頁呼叫 `…/explanation/opened`，`first_opened_at` 只寫第一次；讀取本身不算。
  作者不會知道誰打開過。

## 挑大題合成

`POST /api/community/compose`：老師在幾份分享中的學習單裡勾選**大題（區塊）**，合成**一份**自己的私人學習單
（端點見 [API.md](API.md)）。規則：

- 1–6 份不同的來源、共 1–20 個區塊、同一區塊不能挑兩次；順序就是新學習單裡區塊的順序。
  來源必須在牆上（`visible`：學習單沒被刪，貼文分享中、沒被主持人隱藏）且貼文的 `allow_remix` 為真（自己分享中的學習單也可以，
  不論有沒有開放）；只能挑學生版會印的區塊（已關閉或不存在的區塊 400，訊息帶學習單標題）。
  這些權限只在 `compose.rs` 的 `lock_sources`、`available`、`sources_of` 讀，讀的是貼文（`community_posts`），和其他社群端點同一條規則。
  權限在交易裡重新檢查並以 `FOR SHARE` 鎖住學習單**和貼文**那一列（分享狀態在貼文上）：中途送進來的取消分享或主持人隱藏
  要等合成完成；已經在進行中的則以取消為準（鎖定的那一列本身也寫上「在牆上」的條件，等待後重新檢查時看的是新的值）。
- 做法與「拿來改」同一個原則：只帶走印在學習單上的內容，不帶任何屬於原作者的東西（課例、班級、備課對話、版型、SOP、
  教材庫來源、教師的要求、brief、教師備註與區塊 `message`、註記與歷程），檔名重新依標題產生，版本紀錄從 1 開始。
  例外：從**自己**分享中的學習單挑的區塊保留自己的教師備註（那本來就是她的）。因為是「組」出來的，
  只在單一來源裡唯一的編號都重新編：
  - **區塊**：`b1…bN`（依序）；區塊內的題目與鷹架沿用原本的尾碼（`r1b3-i2` → `b3-i2`，題目文字裡的「Question 2」仍對得上），
    圖片位置 `b3-p1…`；`sop_block_id`、`template_section_id` 清空。
  - **教材段落**：只複製被挑的區塊用到的段落，來源接著來源，各給新編號 `p1…pN`（`paragraph_seq` = N）；字詞列的
    `paragraph_id` 跟著改（沒帶來的段落變 `null`）。**區塊沒寫段落（空的 `paragraph_ids`）代表「整篇」**：
    這種區塊帶走該來源的全部段落，並明確列出它們，免得它在新學習單裡變成「所有來源的整篇」。
    教材標題＝新學習單標題，來源種類 `pasted`。限制：題目或指示文字裡寫的「paragraph 3」是原本的段落編號，合成後不會改，
    要請老師自己檢查。
  - **學習目標**：只帶被挑的區塊指到的，新編號 `o1…`，`sop_id` 清空。
  - **圖片**：被挑的區塊的圖（完成或已移除的）複製成自己的資料列，指向同一個儲存物件，換成新的區塊與位置編號。
  - **設定**：第一份來源的，但清掉內容目標與語言目標（它們只描述那一份；學習目標以上面帶來的為準）。
    `chosen` 清空、沒有 `notices`；標題＝給的標題（1–80 字）或「組合學習單」。
- **版本**：新學習單的版本（`content.levels`、`student_order`）與字詞表的字義語言以**第一份來源**為準，來源的版本不同不算錯。
  其他來源的區塊要改成對應的版本：新學習單的每個版本 T，內容取來源的 T，沒有 T 就取來源的一般版，再沒有就取來源的第一個版本；
  區塊裡所有按版本分的欄位都照這個對應改（題目與鷹架與字義註解的 `levels`、題目的 `tiers`（每個版本複製對應版本的那一份，
  版本改成 T）、圖像組織格子的 `prefilled`）。結果：單一版本的區塊放進三個版本的學習單，每個版本印一樣的內容；
  三個版本的區塊放進單一版本的學習單，只留一般版（沒有就第一個版本）的內容，不會留下孤兒的 tiers；
  只在別的版本才有的題目會被拿掉。拿掉之後在新學習單的任何版本都沒有內容可印的區塊 400（訊息帶學習單標題）。
- 記錄來源：`worksheet_compose_sources(worksheet_id, source_id, blocks, position)`，`worksheets.entry = 'community_compose'`，
  `remixed_from` 維持 `NULL`。來源的「被改編數」（`remixes`）每份合成學習單算一次（與拿來改的副本合計），
  **只算別的老師合成的**：老師可以從自己分享中的學習單合成，但那不會讓自己的改編數變多（拿來改本來就不能改自己的）；
  擁有者看不到誰合成。同一個交易也會對每份被挑走的來源學習單各寫一則 `borrowed` 通知給那位老師（一份來源一則，
  只帶學習單編號與標題，不說誰合成；挑自己的不通知），見 [API.md](API.md)「通知」。
  合成的學習單頁顯示「改編自「A」（名稱）、「B」（名稱）」，只列仍在牆上、開關開著的來源（`composed_from`），
  名稱規則同「拿來改」（依來源貼文現在的 `share_name`）。
- 預覽（`GET /api/community/worksheets/{id}`）多 `blocks`：所選版本會印的區塊，網頁的「挑大題」用它。
- 網頁：別的老師開放改編的學習單，磚上是「收藏」和「拿來改」，按「拿來改」出現小選單：「整份拿來改」或「只挑幾個大題」（打開預覽並移到勾選處）；預覽側欄的「拿來改」區放同樣兩種做法。沒開放改編的磚只有「收藏」；自己的磚和預覽仍是「挑大題」。沒有大題可挑時說明一句；勾選處下面寫組合籃已挑多少，預覽裡挑了之後有「完成」。另有頁面底部的「組合籃」（存在這台瀏覽器的 localStorage，依老師分開）、
  查看與調整順序的視窗、「合成一份學習單」。錯誤用伺服器的話顯示在視窗裡；來源被取消分享或隱藏時可一鍵從組合籃拿掉。
  組合籃裡的版本不一致時視窗提醒一次。

### 來源、逐區來源與「配合新課文調整」（#243）

- **自己的學習單一律可挑**（不論有沒有分享、有沒有被主持人隱藏貼文）：`lock_sources` 分兩個查詢——
  (1) 自己的、沒刪的學習單（`FOR SHARE OF w`）；還沒產生內容的 400「這份學習單還沒有內容，不能挑大題。」
  (2) 其餘編號走原本的規則（在牆上、`allow_remix`；`FOR SHARE OF w, cp`）。不能寫成一個 `LEFT JOIN … FOR SHARE OF w, cp`：
  Postgres 不允許鎖外部連結可為空的那一側（`FOR SHARE cannot be applied to the nullable side of an outer join`，已在測試資料庫確認）。
  別人沒分享的學習單仍是 404，訊息不帶標題。自己的來源保留自己的教師備註，不算別人的改編數。
  網頁：「我的分享」每列多一個「挑大題」（有內容的學習單），區塊清單取自它的學生版（`GET /api/worksheets/{id}/sheet`）。
- **每個來源記 `origin`**（`worksheet_compose_sources.origin`）：`own`（自己的）、`saved`（在牆上且在她的收藏裡）、`wall`（在牆上）；
  合成之前的舊列是 `NULL`。
- **逐區來源**：合成時每個區塊寫一列 `worksheet_compose_blocks(worksheet_id, block_id, position, source_id, source_block_id, adapt, adapt_proposal_id)`。
  `WorksheetState.block_sources: [{block_id, id, title, owner_name?, is_mine}]`：只列最新版本裡還有的區塊；別人的來源只在仍在牆上
  且主開關開著時列出，名稱規則同「改編自」（匿名時查詢不選名字，顯示「一位老師」）；自己的來源 `is_mine: true`、沒有 `owner_name`，
  已刪除就不列；來源撤回、被隱藏或開關關閉，那一行就消失。編輯頁每區標題下一行「來源：「標題」（名稱）」／「來源：你的學習單「標題」」，
  不印在學生版、不放進分享預覽。
- **請求的 `mode`**：`as_is`（預設，照原樣搬過來）或 `adapt`（請 Manna 配合新課文調整）。`adapt` 必須給課文：`material_id`
  （教材庫的一篇，可用 `paragraph_ids` 只取幾段；規則同建立學習單）或 `material: {title?, text}`（貼上的課文，和建立學習單一樣放進教材庫），
  都沒有 400「請先選一篇課文，或貼上課文。」；`as_is` 帶課文欄位 400。`adapt` 時新學習單的教材就是那一篇（不複製來源的段落），
  連到教材庫（`material_links`），每區 `paragraph_ids = []`（整篇）、字詞列的 `paragraph_id` 清空，
  `worksheet_compose_blocks.adapt = 'pending'`，同一個交易呼叫 `adapt::begin`，提交後呼叫 `adapt::advance`（逐區調整與「自己套用」由它處理，
  見 worksheet/ai/adapt.rs）。回應 201 `{worksheet_id, adapting}`。限制：貼上的課文在檢查來源之前就放進教材庫，之後合成失敗它仍留在教材庫。
  網頁：組合籃視窗「內容要怎麼處理？」——照原樣搬過來／請 Manna 配合新課文調整（再選「從教材庫選」或「貼上課文」）。
  說明寫明：Manna 合成後一區一區調整並自己套用、沒成功的區塊維持原樣、合成當下的版本留在版本紀錄。底部快速「合成一份學習單」維持照原樣。

### 請 Manna 配合新課文調整（引擎）

合成時選「配合新課文調整」，Manna 會一區一區把挑來的區塊改成新課文，**結果由伺服器自己採用**，老師不用逐區按採用
（平台擁有者的決定：改錯了可以用版本紀錄回去）。每一區都是「改這一區」的 proposal（`origin = compose_adapt`），
一次一區；失敗的區塊維持原內容、不採用，結束時橫幅說明哪幾區沒有成功，可以按「改這一區」再試。進行中學習單唯讀，
老師自己的修改與重新產生回 409，可以按「停止調整」（沒輪到的區塊維持原樣，正在改的那一區照常完成）。
合成當下的版本就是「調整前」，在版本紀錄找得到。端點與規則見 API.md「學習單：請 Manna 配合新課文調整」。
研究紀錄只記編號與數量，不記指示、題目或教材的任何文字。伺服器自己採用的區塊（以及採用失敗而由伺服器關掉的建議）
不寫進 `teacher_decisions`：那不是老師的決定；`worksheet_block_revise_accepted` 以 `auto: true` 區分。
同一份學習單的調整步驟（選下一區、開始、記下建議）與「停止調整」以 advisory lock 一次一個，停止之後不會再有區塊開始；
伺服器只採用調整記在區塊上的那一筆建議，其他建議留給老師自己決定，也不會讓調整一直不結束。

## 名片（#313）

牆上用公開名稱分享的名字是連結，名字前有她的大頭貼，點進她的名片（`/community/teachers/{key}`），看這位老師**用公開名稱**分享、
目前在牆上的作品（學習單；第二個開關開著時還有資源），排序和篩選比照社群牆。匿名（「一位老師」）不能點，不帶大頭貼，也不會列在名片上。
名片頁的頁首（`TeacherCardHeader`）和個人設定頁首是同一個元件（#341）：淡紫色的封面色帶、大頭貼壓在色帶下緣，
下面由上而下是名字、學段 · 科目 · 年資一行、介紹、關鍵字；名片頁沒有相機、提示和「看看我的名片」。

- **一位老師一張名片**（`community_cards`，`teacher_id` 唯一；`0098` 之前是「一個名字一張」，代號名片已刪除，「王老師」名片的代碼沿用）。
  網址與 API 用隨機的 `key`（v4 uuid 去掉連字號，122 位元的亂數），不用 `teacher_id` 或研究代號，不能逐號列出；任何回應照樣沒有 `teacher_id`。
  名片在老師第一次用公開名稱分享時建立（`prepare_name`，所有分享路徑都經過它），打開「我的名片」或上傳大頭貼時也會建立。
- 名字依擁有者**現在**的公開名稱；清掉後名片 404，她用公開名稱分享的貼文顯示「一位老師」、連不到名片（`owner_key`、`owner_avatar` 為 `null`）。
- 回應裡每個名字旁邊的 `owner_key`（`Meta`、資源卡片、改編自、逐區來源）與 `owner_avatar`（卡片、預覽、資源）由 `owner_key!()`／`owner_avatar!()`
  在查詢裡選出，條件和 `owner_code!()` 相同：有名字才有。
- **公開名稱**（`teachers.public_name`，1–20 字，只能是文字，不能是「一位老師」）：老師在「個人設定」、註冊時或分享視窗裡填。
  原本的「{姓氏}老師」在 `0098` 轉成公開名稱；`teachers.surname` 退役（不再讀寫，部署空窗後再刪）。
- **大頭貼**：平台的 12 個預設圖案之一（`teachers.avatar_preset`，圖在 `web/src/components/avatar/presets.tsx`，代號清單在 `api/src/avatars.rs`），
  或老師上傳的圖（`teacher_avatars`：PNG／JPEG／WebP ≤ 5 MB，伺服器轉正、裁成 256×256 的 JPEG，EXIF 等資料不留）。一次只用一種：選圖案會刪掉上傳的圖，
  上傳會清掉圖案。Google 的大頭貼從不儲存。其他老師在她的名片和用公開名稱分享的作品旁看到；匿名作品不顯示。
- **個人資訊**：一句話介紹（≤ 60 字）、任教學段、科目（各 ≤ 20 字，自填）、「我的關鍵字」逐個勾選（`teacher_tags.on_card`）、
  年資區間（由開始任教學年度換算，0–3／4–7／8–15／16 年以上，和 AI 調整用的分段相同；不顯示學年度本身）。
  **預設全部不公開**，每一項都要老師選「其他老師」才會放上名片（`community_profiles.show_*`）。文字只能一行，不能有控制字元或看不見的字元。
- 老師自己打的文字（介紹、學段、科目、關鍵字）比照說明文字：主開關或「說明文字與資源」關閉時不顯示，已存的不刪；年資不是自由文字，照常顯示。
- **個人設定**（`/settings`）只放設定（#317），排成個人檔案（#339）：頁首是其他老師看到的她（名片頁的同一份資料與頁首，
  讀取帶 `preview=true` 不記成打開名片），名片上的每一項就在它那一列右邊選「只有我／其他老師」（介紹、學段、科目、年資在「個人檔案」，
  關鍵字在「我的關鍵字」的標籤上），整頁一個「儲存」，有修改才浮出（關鍵字的切換當下就存）。名片本身用「看看我的名片」打開，就是自己的名片頁。
  帳號選單上方是一張小名片（大頭貼、公開名稱、稱呼、研究代號）和「個人設定」。舊的 `/community/my-card` 轉到 `/settings#about`。
  詳見 [ONBOARDING.md](ONBOARDING.md) §2。
- 分享視窗「名稱要怎麼顯示？」選公開名稱時說明其他老師可以點名字看名片；選匿名時說明不會出現在名片上、不顯示大頭貼。
- **已經分享的作品直接出現在名片上**（#313 已決定 2）。`0096` 在通知鈴替用代號或王老師分享的老師寫了 `cards_launched`；
  `0098` 把用代號或姓氏分享的貼文改成公開名稱（她有的話）或匿名，並寫一則 `share_names_changed` 通知與每則貼文一筆研究紀錄。
- **主持人**：「後台管理」的「社群名片」列出有公開個人資訊、上傳了大頭貼、被隱藏過或有回報的名片（看得到名片主人的研究代號、大頭貼和全部原文），
  可以「隱藏個人資訊」（`community_profiles.hidden_at`：個人資訊和大頭貼都不顯示，作品照常顯示；老師自己改內容不會解除）或恢復。
- **回報**：老師可以回報別人名片上的個人資訊（只有補充說明，沒有原因選項），規則同貼文的回報：不自動隱藏、名片主人和其他老師都看不到、
  同一人對同一張只有一筆、每人 24 小時最多 10 筆（和貼文合計）。隱藏時同一交易把未處理的回報結案為 `hidden`。資料表 `community_card_reports`。
- 首頁「社群動態」整列是一個連結（連到社群或自己的學習單），名字不另外做成連結：連結裡不能再放連結。
- **回報**也涵蓋上傳的大頭貼：名片有個人資訊或上傳的圖時才能回報。

## 研究紀錄（`usage_logs`）

只記編號、布林值與固定標籤，不記任何自由文字。事件的 `teacher_id` 是做這個動作的老師。

採用別人的大題之後，有沒有原作者的說明可開、第一次什麼時候開啟、之後怎麼改，研究團隊在研究儀表板的「採用與說明」查（issue #713，
見 [api/worksheets.md](api/worksheets.md)「採用與說明」）：開啟率不計入沒有說明可開的採用；開啟只表示顯示過，理由有沒有沿用由研究者判讀。
匯出只含同意研究使用的接手教師，來源作者沒有同意時不含作者的代號、來源和說明文字。原作者看不到這些紀錄。

| 事件 | 時機 | payload |
|---|---|---|
| `setting_changed` | 主持人改開關 | `key` = `community_enabled` 或 `community_resources_enabled`、`from`、`to` |
| `community_share` | 分享，或分享中改選項 | `worksheet_id`、`post_id`、`name`（`name`／`anonymous`；`0098` 之前是 `code`／`anonymous`／`surname`）、`allow_remix`、`update`（是改選項）、`note`（有沒有說明）、`links`（個數）、`images`（儲存後上牆的張數，不含沒留下的上傳）、`process`（儲存後分享幾筆教師歷程；`0141` 之前沒有） |
| `community_unshare` | 取消分享（沒有分享時不記） | `worksheet_id`、`post_id` |
| `community_resource_shared` | 資源上牆，或分享中改內容 | `post_id`、`name`、`update`、`body`（有沒有內容）、`links`、`images`（儲存後上牆的張數）、`link`（`none`／`lesson`／`worksheet`）、`linked_lesson_id`、`linked_worksheet_id` |
| `community_resource_unshared` | 資源取消分享 | `post_id` |
| `community_resource_deleted` | 刪除資源 | `post_id`、`images`（上牆的張數） |
| `community_resource_view` | 打開資源詳情 | `post_id`、`own` |
| `community_resource_used` | 資源掛到自己的學習單（換區塊也記，沒變不記） | `post_id`、`worksheet_id`、`own`、`saved`、`block`（有沒有指定區）、`block_kind`（區塊類型或 `null`） |
| `community_resource_unused` | 從學習單拿掉資源（原本沒掛不記） | `post_id`、`worksheet_id` |
| `community_resource_save`／`community_resource_unsave` | 收藏／取消收藏資源 | `post_id` |
| `community_post_hidden` | 主持人隱藏或恢復貼文（狀態有變才記） | `post_id`、`kind`、`hidden` |
| `community_report` | 老師回報一則貼文（重複回報不記） | `post_id`、`kind`、`reason`（`broken_link`／`inappropriate`／`copyright`）、`has_note`（有沒有補充說明；說明的文字**不記**） |
| `community_report_resolved` | 主持人隱藏貼文或按「不處理」，且當時有未處理的回報 | `post_id`、`kind`、`action`（`hidden`／`dismissed`）、`reports`（結案的筆數） |
| `community_view` | 打開預覽（含擁有者看自己的） | `worksheet_id`、`own`、`level` |
| `community_save` | 收藏（已收藏不重記） | `worksheet_id`、`post_id` |
| `community_unsave` | 取消收藏（沒有收藏不記） | `worksheet_id`、`post_id` |
| `community_remix` | 做出副本 | `worksheet_id`（原件）、`copy_id` |
| `community_sticker_given`／`community_sticker_removed` | 送（或換）／收回貼紙 | `worksheet_id`、`post_id`、`sticker`（給的多 `changed_from`） |
| `community_compose` | 挑大題合成做出學習單 | `copy_id`、`sources`（來源編號，依序）、`blocks`（個數）、`picks`（`[{source_id, block_ids}]`，來源自己的區塊編號）、`origins`（與 `sources` 同序：`own`／`saved`／`wall`）、`mode`（`as_is`／`adapt`）、`material_id`、`paragraphs`（`adapt` 才有：教材編號與段落數，其他是 `null`） |
| `community_template_created` | 把收藏做成自己的版型 | `worksheet_id`（原件）、`template_id` |
| `community_card_view` | 打開一張名片（含自己的；主持人打開不記，和預覽一樣；個人設定的頁首帶 `preview=true` 讀自己的名片也不記） | `card_id`、`own`；不記名字（`0098` 之前多 `kind`） |
| `community_share_name_migrated` | `0098` 把用代號或姓氏分享的貼文改名（每則一筆，不是老師自己選的） | `post_id`、`kind`、`from`（`code`／`surname`）、`to`（`name`／`anonymous`）、`shared` |
| `public_name_changed` | 老師設定或清掉公開名稱 | `set`；不記名字 |
| `avatar_changed` | 選圖案、上傳或移除大頭貼 | `kind`（`preset`／`image`／`none`）、`preset`（圖案代號）或 `bytes`；不記圖 |
| `community_card_settings_changed` | 我的名片儲存後，其他老師看到的內容有變 | `intro`、`stage`、`subject`、`years`（有沒有顯示）、`tags`（顯示幾個）、`edited`（顯示中的文字改了）；不記文字 |
| `community_card_report` | 回報名片的個人資訊（重複回報不記） | `card_id`、`has_note` |
| `community_card_hidden` | 主持人隱藏或恢復名片的個人資訊（狀態有變才記） | `card_id`、`hidden` |
| `community_card_report_resolved` | 主持人隱藏名片或按「不處理」，且當時有未處理的回報 | `card_id`、`action`（`hidden`／`dismissed`）、`reports` |
| `worksheet_block_revise_accepted`（`origin: "compose_adapt"`） | Manna 配合新課文調整，伺服器自己採用一區 | 同「改這一區」，`auto: true`，沒有文字 |
| `community_compose_adapt_finished` | 配合新課文調整結束（做完或停止） | `worksheet_id`、`total`、`proposed`、`applied`、`failed`、`skipped`、`cancelled` |
| `community_explanation_opened` | 採用的老師第一次看到某個大題的原作者說明（之後再打開不記） | `worksheet_id`（副本）、`block_id`、`adoption_id`；不記文字 |

瀏覽探索清單與搜尋目前**不**記錄。副本另外不寫 `worksheet_created`。

## 貼紙

老師可以對別人分享的學習單送**一張預設貼紙**（#259）：在預覽裡按一張，或在「拿來改」做好副本之後的提示裡送
（可略過，只提示一次，不會再追）。**沒有自由文字**，所以沒有內容審核也沒有隱私問題；作者看得到**數量和是哪幾張**
（「收到貼紙 N 張」、每份「貼紙 N」，以及我的分享裡每份各種貼紙幾張；#346），看不到誰送的，和收藏、改編一樣。

- 預設的貼紙（代號 → 顯示文字）：`perfect_for_class`「Perfect for my class」、`thank_you`「謝謝分享」、
  `students_loved_it`「學生很喜歡」、`so_useful`「好用」、`clever_idea`「好有創意」。
  要調整這組字：代號與資料庫的 CHECK 在 `api/migrations/0082_community_stickers.sql`、`api/src/community/stickers.rs`（`STICKERS`），
  文字與顏色在 `web/src/lib/stickers.ts`（顏色在 `tokens.css` 的 `--sticker-*`）。換字不必動資料庫；增減代號要新增 migration 改 CHECK。
- 每人每份學習單**一張**（`UNIQUE(post_id, teacher_id)`）：再送另一張就是換，再按同一張就是收回。
- 不能送給自己的（400）；學習單要在牆上（分享中、沒被主持人隱藏、沒刪除，否則 404）；社群關閉 503。送出時在交易裡鎖住貼文那一列再檢查，
  進行中的取消分享或隱藏以取消為準。收回不需要學習單還在牆上（和取消收藏一樣）。
- 取消分享**保留**貼紙（貼文還在），再分享時數量回來。學習單刪除是軟刪除，貼紙列留著但不再算；只有資源貼文被真正刪除時貼紙列才跟著刪（`ON DELETE CASCADE`）。「收到貼紙」總數（`stickers_received`）只算目前在牆上的學習單（不含已取消分享、被隱藏或已刪除的），和改編次數的算法一致；送、收回時回傳的 `stickers` 也一樣，學習單不在牆上時是 0。
- 同時送兩次第一張（兩個分頁）只會有一次算「第一次」：先插入、插不進去才讀舊的那一張。
- 回應裡：`stickers`（數量）在探索／收藏卡片、預覽標頭與我的分享；`my_sticker` 是**呼叫者自己**送的那一張；我的分享（`GET /api/community/mine`）另外有 `sticker_kinds`（每種貼紙幾張，只給作者自己）。沒有任何回應帶送貼紙的人。
- 研究事件：`community_sticker_given`（`worksheet_id`、`post_id`、`sticker`、`changed_from`＝換貼紙時原本的那一張；同一張再送不記）、
  `community_sticker_removed`（`worksheet_id`、`post_id`、`sticker`）。和其他事件一樣只有操作者自己的 teacher id。
- 通知：`community::stickers::give_in_tx(tx, giver, worksheet_id, sticker)` 在交易裡寫入貼紙；這位老師對這份貼文原本沒有貼紙時，在**同一個交易**、commit 之前替作者寫一則 `sticker` 通知
  （內容是學習單編號、標題和貼紙代號 `sticker`，不帶送的人；見 API.md「通知」）。鈴鐺裡那一行直接畫出那張貼紙，點了到「我的分享」那份學習單的那一列（`/community?tab=mine&worksheet={id}`），列上看得到各種貼紙幾張（#346）。
  「原本沒有貼紙」只看目前這一刻：送、收回、再送也算，所以通知依（貼文, 送的人）去重（`sticker:{post_id}:{giver}`，只留在伺服器，不回傳），反覆按不會洗通知；換一張貼紙（或收回後改送另一張）不再通知，只把那一則的 `sticker` 改成現在的那一張。

## 資源

不是學習單的貼文（`kind = 'resource'`）：標題（1–80 字）、內容（≤ 2000 字）、連結、圖片。分享時和學習單一樣選名字（`name`／`anonymous`），
匿名時查詢裡不選名字。草稿可以只有標題；**上牆**（`shared: true`）時要有名字，而且內容、連結、已儲存的圖片至少一項
（帶圖片的貼文先建草稿、上傳圖片，再用一個更新同時帶 `images` 分享，因為圖片要貼文存在才能上傳）。
分享中的資源若沒有文字和連結，儲存時不能把圖片全部拿掉（400）。
擁有者可以編輯、取消分享、刪除（連同連結、圖片檔和收藏）。資源牆的搜尋用共用搜尋核心（`docs/SEARCH.md`）：標題、連結名稱、內容。

### 關聯（資源連到課例或學習單）

資源可以連到擁有者自己的一個課例或一份學習單（`community_posts.linked_lesson_id`／`linked_worksheet_id`，兩者最多一個，只有資源能連）。

- **課例**：其他老師看得到**課名（加上單元名稱）**，這是平台擁有者的決定：資源連到某一課時，視窗裡明說「其他老師會看到那一課的名稱」。
  仍然**不給**課例編號、課例內容、班級、備註或任何連結，只給名稱字串。匿名資源照樣顯示課名（課名不是身分），但不顯示作者的名字。
  課例刪除後關聯就不再顯示。（「看不到你的課例」的承諾只對分享學習單成立。）
- **學習單**：規則同「別人能看到什麼」，要同時：資源在牆上、那份學習單在牆上、兩者的顯示名稱模式相同（匿名資源配具名學習單會洩漏匿名者是誰，所以不顯示）、
  主開關開著。預覽反向列出連到它的資源標題與公開連結。YouTube、Vimeo 影片可在預覽內播放，並保留原始連結。
- 擁有者自己看得到關聯與 `shown_to_others`，以及名稱模式不同時的提醒。

### 著作權提醒

資源與分享視窗在連結和圖片欄位旁顯示一句提醒：「著作權提醒：圖片請只放你自己拍的、畫的或做的；別人的影片、文章、圖片或講義請貼連結，不要截圖或上傳。」
只有文字，沒有勾選框，也沒有 API 變動。#244 原本寫「只能分享連結」，平台擁有者決定保留自己的圖片功能；上傳本來就只收圖片，
別人的檔案（PDF 等）傳不上來。

### 搭配資源（用在學習單）

學習單沒有網址欄位；把別人的連結複製進教材庫或印到學生版，都等於留下一份撤回後仍在的副本。所以「使用」＝把資源**掛在自己的學習單上當教師端參考**
（`worksheet_resources`），可以選掛在某一區。它是活的參照：不複製、不印、不匯出，也不跟著分享預覽、拿來改、挑大題走；
資源取消分享或被主持人隱藏後，所有學習單上都看不到它（只在「已下架 n 則」計數），重新分享後又回來。每份學習單最多 10 則。
入口：資源詳情的「用在我的學習單」、學習單編輯頁教材欄下的「搭配資源」、備課對話學習單欄的「搭配資源」分頁（#345）。端點見 `docs/API.md`「資源的關聯、搭配學習單」。

## 圖片

上傳的 PNG／JPEG／WebP（≤ 5 MB）一律由伺服器解碼後重新編碼成 JPEG（長邊 ≤ 1568 px、轉正），所以手機照片的 EXIF／GPS
等中繼資料不會留下；存在 `community/` 底下。

**按下分享／儲存才上牆**：老師在視窗裡挑或貼上的圖片會馬上上傳（縮圖、錯誤看得到），但存成**未發佈**
（`community_post_images.published = false`），其他老師讀不到、任何清單（包括擁有者的「我的分享」）都不列。
「分享」／「儲存設定」（`PUT /api/worksheets/{id}/share`）或資源的「分享」／「儲存」（`PUT /api/community/resources/{id}`）
帶 `images`：要留下的圖片編號，依序。伺服器在**同一個交易**裡把它們設成已發佈（依序編位置）、刪掉這則貼文其他的圖片
（沒列的新上傳，和老師在視窗裡移除的舊圖），檢查最多 4 張；被刪的檔案在提交後盡力刪除。沒帶 `images`＝圖片不變。

- **取消**：網頁把這次上傳、還沒儲存的圖片逐一 `DELETE`（盡力而為），已在牆上的圖完全沒動，所以牆上和打開前一樣。
  在視窗裡移除一張已在牆上的圖只是從清單拿掉，要等儲存才真的刪；`DELETE /api/community/post-images/{id}`
  只刪未發佈的圖，已發佈的回 409。
- **清掃**：取消時沒刪掉的（網路斷了、直接關分頁），同一位老師下次上傳或儲存時，超過一天的未發佈圖片連檔案一起刪掉；
  另外同一則貼文下次儲存時本來就會刪掉沒列的。不需要排程工作。上傳時每則貼文最多 8 張未發佈的（一個視窗的 4 張加上清掃前的餘裕），超過 409。
- 讀圖（`GET /api/community/post-images/{id}`）：擁有者隨時可以（視窗縮圖要讀未發佈的）；
  其他人只有已發佈、而且貼文在牆上（沒取消分享、沒被隱藏，學習單貼文還要學習單沒被刪）時可以，其他一律 404。
  回應是 `Cache-Control: private, no-cache` 加 ETag：瀏覽器每次都要問，貼文一取消分享、被隱藏或圖被移除就讀不到，
  不會留著一小時的快取；問的成本低（304，不傳內容）。**先檢查權限再比對 ETag**，所以讀不到的人拿到 404，不會拿到 304。
- 刪除貼文時，儲存的檔案（已發佈與未發佈的）在交易提交後盡力刪除（失敗只記錄，不復原）。

## 主持人隱藏貼文

PI 可以列出牆上和被隱藏的貼文（學習單與資源，看得到擁有者的研究代號，**匿名貼文也是**：要下架、要聯絡老師都需要知道是誰）
並隱藏／恢復一則。所以兩個分享視窗在名稱選項下都寫「不論選哪一種，主持人（研究團隊）管理社群時都看得到是誰分享的。」
清單不列圖片。被隱藏的貼文對所有人下架（連圖片），擁有者在「我的分享」看到 `hidden: true`，編輯或重新分享都不會解除隱藏。
收藏和內容都保留，恢復後原樣回來。

## 回報

老師可以回報牆上別人的貼文（學習單：主開關；資源：兩個開關）。原因是三個固定的：連結打不開（`broken_link`）、
內容不適合（`inappropriate`）、可能侵犯著作權（`copyright`），另外可以寫最多 300 字的補充說明（選填）。

- **不會自動下架。**不論幾個人回報都一樣，一律由主持人決定，避免有人灌票把同事的作品擠下來。
- **作者與其他老師什麼都看不到**：任何給老師的回應（`Detail`、`Preview`、卡片、我的分享）都沒有回報的次數、有無或回報者。
  回報視窗也寫明「作者不會知道是誰回報的，其他老師也看不到；主持人（研究團隊）看得到你的代號和補充說明」。
- **補充說明只有主持人讀得到**（回報清單）。研究紀錄絕不記說明的文字，只記 `has_note`（布林）。
- 規則：貼文要在牆上（否則 404，訊息同其他端點）；不能回報自己的（400）；同一位老師對同一則只有一筆，再回報時回
  `already: true`，不寫列、不記事件，也不透露第一次後來怎麼處理；每位老師 24 小時最多 10 筆，超過回 409（專案沒有 429）。
- 主持人在「社群貼文」有「有回報」篩選（最近回報的在前），每則看得到各原因的數量、回報者代號和說明；「查看」用老師看到的同一個
  視窗（沒有收藏、拿來改、挑大題、回報）；「隱藏」在同一個交易把未處理的回報標成 `hidden`（恢復不會重開）；「不處理」標成 `dismissed`。
- 已知限制：主持人看不到已隱藏貼文的內容（隱藏的貼文對所有人下架，查看按鈕不出現）；作者自己撤回的貼文不在清單上，
  它未處理的回報會留著，貼文重新分享時又出現在「有回報」。
- 資料表 `community_reports`（`0076_community_reports.sql`）：`post_id`（刪貼文時跟著刪）、`reporter_id`、`reason`、`note`、`status`
  （`open`／`hidden`／`dismissed`）、`created_at`、`resolved_at`、`resolved_by`；`(post_id, reporter_id)` 唯一。

## 資料表

- `community_posts`（`0072_community_posts.sql`）：`teacher_id`、`kind`、`worksheet_id`（唯一，只有學習單貼文）、`title`、`body`、
  `share_name`、`allow_remix`、`shared_at`、`hidden_at`、`hidden_by`、`created_at`、`updated_at`。
- `community_post_links`：`post_id`（刪貼文時跟著刪）、`position`、`url`、`label`、`kind`（`video`／`article`／`other`）。
- `community_post_images`：`post_id`、`position`、`storage_key`、`content_type`、`bytes`、`width`、`height`、`sha256`、
  `published`（預設 false：上傳後、儲存前；見「圖片」）、`created_at`（清掃用）。
- `community_saves(teacher_id, post_id)`：收藏。
- `community_stickers(post_id, teacher_id, sticker)`（`0082`）：貼紙，`(post_id, teacher_id)` 唯一，`sticker` 限預設代號，貼文刪除時跟著刪。
- `community_posts.linked_lesson_id`／`linked_worksheet_id`（`0075`）：資源的關聯；`worksheet_resources(worksheet_id, post_id, block_id, teacher_id)`：
  掛在學習單上的資源（貼文刪除時跟著刪）。
- `teachers.public_name`、`teachers.avatar_preset`、`teacher_avatars(teacher_id, storage_key, content_type, bytes, sha256)`（`0098`）：公開名稱與大頭貼；`teachers.surname`（`0091`）已退役。
- `community_cards(id, key, teacher_id, name_kind)`（`0096`；`0098` 起 `name_kind` 只有 `name`，一位老師一張）：名片，`key` 唯一；
  `community_profiles(teacher_id, intro, show_intro, stage, show_stage, subject, show_subject, show_years, hidden_at, hidden_by)`：名片的個人資訊；
  `teacher_tags.on_card`；`community_card_reports(teacher_id, reporter_id, note, status, …)`：名片的回報，`(teacher_id, reporter_id)` 唯一。
- `worksheets.remixed_from`（`0052`）：副本指回原件，仍在使用。
- `worksheet_compose_sources`（`0073_worksheet_compose.sql`）：`worksheet_id`、`source_id`、`blocks`、`position`
  （來源 `ON DELETE CASCADE`）；`worksheets.entry` 多 `community_compose`。0073 只碰這兩樣，不讀已退役的欄位，
  在 0072 的搬移之後執行。
- `community_process_versions(worksheet_id, version_no)`、`community_process_items(process_id, position, ref, kind, group_label, label, own, parts)`、
  `community_adoptions(teacher_id, copy_id, block_id, source_id, source_version_no, source_block_id, process_id, item_ids, explained, created_at, first_opened_at)`
  （`0141_shared_process.sql`）：分享的教師歷程與採用紀錄。只能新增（保留歷史的 trigger），`first_opened_at` 例外；`0141` 之前的副本沒有採用紀錄。
- **已退役、不再讀寫**：`worksheets.shared_at`、`share_name`、`share_allow_remix`（與它們的限制和索引）和資料表 `worksheet_saves`。
  `0072` 把現有資料搬進貼文（每份分享中的學習單一筆；沒分享但有人收藏的學習單一筆已取消分享的貼文；收藏搬到 `community_saves`），
  但**沒有**刪除舊欄位和舊表：部署時舊版本的容器還會服務一小段時間。之後的 migration 才會刪掉它們。

## 部署與回復

`0072` 是**單向**的。它之後分享狀態只在 `community_posts`；更早的版本只讀已退役的 `worksheets.shared_at` 等欄位和
`worksheet_saves`，完全不看貼文。所以**不能退回 0072 之前的版本**：退回去，主持人隱藏的貼文和老師之後取消分享的學習單
（舊欄位還記著「分享中」）會重新出現在牆上，之後新分享的、說明、資源、圖片與收藏則全部看不到。出問題時往前修（roll forward）。

部署空窗：新容器跑完 `0072` 到舊容器停掉之間，舊版本寫的分享、取消分享、收藏還是寫進舊欄位與舊表，新版本看不到
（最要緊的是**取消分享**：老師以為撤回了，貼文其實還在牆上）。部署後用這個唯讀查詢找出這段時間舊版本寫的事件：
新版本的這四種事件一定帶 `post_id`，舊版本的沒有。

```sql
-- 0072 之後、沒有 post_id 的分享／取消分享／收藏事件＝部署空窗裡舊版本寫的（唯讀）
SELECT u.id, u.created_at, u.event, u.teacher_id, u.worksheet_id,
       p.id AS post_id, (p.shared_at IS NOT NULL) AS post_shared_now
  FROM usage_logs u
  LEFT JOIN community_posts p ON p.worksheet_id = u.worksheet_id
 WHERE u.event IN ('community_share', 'community_unshare', 'community_save', 'community_unsave')
   AND NOT (u.payload ? 'post_id')
   AND u.created_at >= (SELECT installed_on FROM _sqlx_migrations WHERE version = 72)
 ORDER BY u.created_at;
```

沒有任何一列＝空窗裡沒有舊版本的寫入。有的話逐筆比對：`community_unshare` 而 `post_shared_now` 為真的要優先處理
（請老師在「我的分享」再撤回一次，或由主持人先隱藏）；`community_share` 而貼文沒在牆上的，請老師再分享一次；
`community_save`／`community_unsave` 只影響那位老師的收藏清單。（`usage_logs.created_at` 是交易開始的時間，
跨過 migration 那一刻才提交的寫入可能早幾毫秒而漏列；空窗很短，必要時把時間往前放寬一點再看。）

## 還沒做

關係圖、課堂註記、追蹤老師、推薦、暱稱、收藏夾、縮圖圖片。
