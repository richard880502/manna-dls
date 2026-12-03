# 社群

老師可以選擇把自己的學習單分享出來，其他老師可以瀏覽、收藏，或「拿來改」成自己的副本。
分享時可以附說明文字、連結和圖片，也可以分享不是學習單的「資源」（影片、文章、圖片，加上自己的話）。
牆上的每一則東西都是一筆「貼文」（`community_posts`），之後的留言、讚、追蹤都指向它。
這是研究平台：老師只用研究代號識別，過去老師看不到彼此的任何資料，所以隱私與研究紀錄比功能完整更重要。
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
- 分享時老師選：名稱怎麼顯示（`code` 顯示研究代號，`anonymous` 顯示「一位老師」；沒有預設，必須選）、
  是否允許改編（預設允許）。網頁在打開開關前會先跳出說明視窗（別人看得到什麼、看不到什麼、可隨時撤回）。
- 分享的是這份學習單的**目前版本**：老師之後修改，別人看到的也跟著變。取消分享立即生效（每一次讀取都檢查貼文）。
- 分享時還可以附 說明文字（≤ 2000 字）、連結（≤ 5 個，只收 `http`／`https`）和圖片（≤ 4 張）；需要第二個開關。
  這些**所有老師都看得到**，網頁會提醒不要放學生的姓名、照片或成績。說明文字、連結名稱都不進研究紀錄。
- 已經做出的副本留在各自的老師那裡；取消分享不會收回。

## 別人能看到什麼

探索、收藏、預覽只回這些：編號、標題、顯示名稱（依 `share_name`）、分享時間、收藏數與改編數、
`is_mine`、`saved`、`allow_remix`、學習單類型（`output`）與版本（`levels`）、封面或預覽的**學生版學習單**（印在學習單上的內容）。

- 預覽是學生版的投影：沒有參考答案、依據、教師備註、評分說明；教材只出現在「該版本自己會印的原文」。
  不回教材庫的資料、`material`、段落、教師的要求、備課對話、記憶、AI 呼叫紀錄，也不回任何擁有者的內部編號
  （`teacher_id`、`lesson_id`、`class_id`、`prep_session_id`、`interaction_id`、`material_id`…）。
- 匿名分享時，研究代號在查詢裡就不會被選出來（`CASE WHEN share_name = 'code'`），不只是回應時遮掉。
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

`POST /api/community/worksheets/{id}/remix`：只有 `share_allow_remix` 為真、不是自己的、仍在分享中時，
替呼叫者做一份**私人副本**（不公開，`remixed_from` 指回原件）。

副本帶走：標題、教材文字（段落，沒有它副本無法重新產生或改寫）、學習單設定、最新版本的內容與圖片
（圖片檔共用同一個儲存物件，各自有自己的資料列）。

副本**不帶**：課例、班級、備課對話、版型、課例 SOP 版本、教材庫來源（`material_id`、教材來源備註）、
教師的要求、教師寫的備課想法（brief）、註記／建議／修改歷程，以及內容裡指向原作者 SOP 與版型的編號。
檔名重新依教材產生。副本的版本紀錄從 1 開始。

副本的學習單頁顯示「改編自「標題」（顯示名稱）」，只在原件還在分享、開關也開著時顯示；之後原件取消分享，副本就不再提它。
原件只累計「被改編幾次」（含副本之後被刪除的），沒有名單。

> 取捨：允許改編就代表改編的老師會拿到教材文字與參考答案；分享說明視窗有明講。不想給就把「允許改編」關掉。

## 研究紀錄（`usage_logs`）

只記編號、布林值與固定標籤，不記任何自由文字。事件的 `teacher_id` 是做這個動作的老師。

| 事件 | 時機 | payload |
|---|---|---|
| `setting_changed` | 主持人改開關 | `key` = `community_enabled`、`from`、`to` |
| `community_share` | 分享，或分享中改選項 | `worksheet_id`、`post_id`、`name`（`code`／`anonymous`）、`allow_remix`、`update`（是改選項）、`note`（有沒有說明）、`links`（個數）、`images`（張數） |
| `community_unshare` | 取消分享（沒有分享時不記） | `worksheet_id`、`post_id` |
| `community_resource_shared` | 資源上牆，或分享中改內容 | `post_id`、`name`、`update`、`body`（有沒有內容）、`links`、`images` |
| `community_resource_unshared` | 資源取消分享 | `post_id` |
| `community_resource_deleted` | 刪除資源 | `post_id`、`images` |
| `community_resource_view` | 打開資源詳情 | `post_id`、`own` |
| `community_resource_save`／`community_resource_unsave` | 收藏／取消收藏資源 | `post_id` |
| `community_post_hidden` | 主持人隱藏或恢復貼文（狀態有變才記） | `post_id`、`kind`、`hidden` |
| `community_view` | 打開預覽（含擁有者看自己的） | `worksheet_id`、`own`、`level` |
| `community_save` | 收藏（已收藏不重記） | `worksheet_id` |
| `community_unsave` | 取消收藏（沒有收藏不記） | `worksheet_id` |
| `community_remix` | 做出副本 | `worksheet_id`（原件）、`copy_id` |
| `community_template_created` | 把收藏做成自己的版型 | `worksheet_id`（原件）、`template_id` |

瀏覽探索清單與搜尋目前**不**記錄。副本另外不寫 `worksheet_created`。

## 資源

不是學習單的貼文（`kind = 'resource'`）：標題（1–80 字）、內容（≤ 2000 字）、連結、圖片。分享時和學習單一樣選名字（`code`／`anonymous`），
匿名時查詢裡不選研究代號。草稿可以只有標題；**上牆**（`shared: true`）時要有名字，而且內容、連結、圖片至少一項
（帶圖片的貼文先建草稿再分享，因為圖片要貼文存在才能上傳）。分享中的資源若沒有文字和連結，最後一張圖不能刪。
擁有者可以編輯、取消分享、刪除（連同連結、圖片檔和收藏）。資源牆的搜尋用共用搜尋核心（`docs/SEARCH.md`）：標題、連結名稱、內容。

## 圖片

上傳的 PNG／JPEG／WebP（≤ 5 MB）一律由伺服器解碼後重新編碼成 JPEG（長邊 ≤ 1568 px、轉正），所以手機照片的 EXIF／GPS
等中繼資料不會留下；存在 `community/` 底下。讀圖（`GET /api/community/post-images/{id}`）：擁有者隨時可以；
其他人只有在貼文在牆上（沒取消分享、沒被隱藏，學習單貼文還要學習單沒被刪）時可以，其他一律 404。
刪除圖片或貼文時，儲存的檔案在交易提交後盡力刪除（失敗只記錄，不復原）。

## 主持人隱藏貼文

PI 可以列出牆上和被隱藏的貼文（學習單與資源，看得到擁有者的研究代號）並隱藏／恢復一則。被隱藏的貼文對所有人下架
（連圖片），擁有者在「我的分享」看到 `hidden: true`，編輯或重新分享都不會解除隱藏。收藏和內容都保留，恢復後原樣回來。

## 資料表

- `community_posts`（`0071_community_posts.sql`）：`teacher_id`、`kind`、`worksheet_id`（唯一，只有學習單貼文）、`title`、`body`、
  `share_name`、`allow_remix`、`shared_at`、`hidden_at`、`hidden_by`、`created_at`、`updated_at`。
- `community_post_links`：`post_id`（刪貼文時跟著刪）、`position`、`url`、`label`、`kind`（`video`／`article`／`other`）。
- `community_post_images`：`post_id`、`position`、`storage_key`、`content_type`、`bytes`、`width`、`height`、`sha256`。
- `community_saves(teacher_id, post_id)`：收藏。
- `worksheets.remixed_from`（`0052`）：副本指回原件，仍在使用。
- **已退役、不再讀寫**：`worksheets.shared_at`、`share_name`、`share_allow_remix`（與它們的限制和索引）和資料表 `worksheet_saves`。
  `0071` 把現有資料搬進貼文（每份分享中的學習單一筆；沒分享但有人收藏的學習單一筆已取消分享的貼文；收藏搬到 `community_saves`），
  但**沒有**刪除舊欄位和舊表：部署時舊版本的容器還會服務一小段時間。之後的 migration 才會刪掉它們。

## 還沒做

關係圖、課堂註記、追蹤老師、老師頁面、推薦、暱稱、收藏夾、縮圖圖片。
