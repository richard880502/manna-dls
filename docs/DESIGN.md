# Design: Manna DLS

The visual system of the web app (`web/`). Every screen reads it; change it on purpose. The source of truth for values is `web/src/styles/tokens.css`; this file says what each token is for and how the parts are put together. The direction and the reasons are in [`DESIGN_OVERHAUL.md`](DESIGN_OVERHAUL.md); the approved mockups are in [`design/overhaul/`](design/overhaul/index.html), and before/after screenshots of what is built so far are in [`design/overhaul/implemented/`](design/overhaul/implemented/).

**Status:** overhaul steps 1 (shell and list pages) and 2 (the seven-step lesson workspace, direction A) are in the app; the CoRe editor, 課後補寫, preferences and admin keep their layout and take the new tokens, heads and frameless panels. The simplification of 2026-11 made the teacher's path 班級 → 單元 → 課例（七步）→ 學習單 the only one on screen: the lesson page is the seven steps, the unit page is its lessons, class traits live on the class page only, and materials have their own destination.

## System

- Genre: editorial, at app scope (screens someone works in, not pages someone reads once)
- Shape: a left column (the sidebar) and a quiet top bar; pages are a column of sections on a warm cream page
- Vibe: "a warm, plain product UI with one purple and a lupine meadow": the page is cream, cards are white, the left column is pale green; 主紫 means "you can act here", gold marks what the AI contributed, and the lupine blue, green and pink colour the four prep cards and small marks
- Axes: cream page, white cards / bold sans heads / one-purple accent. Posture: restrained and flat, plus one gold with one job (light only)
- Modes: light only (see "Not done")

## Principles (from the overhaul)

1. **One view, one thing.** One filled button per view; everything else is an outline button or a text link.
2. **Space, type size and hairlines part sections, not boxes.** Only three things are filled surfaces: what Manna suggests (a barely warm wash with a thin gold edge), source material and worksheets (the print sheet, from step 2).
3. **Three voices.** The teacher's own words and actions are the page ink, and the one purple (主紫, #5b3a9b) marks what she can act on (buttons, links, selected filters, focus). Whatever Manna (the AI) adds carries the gold, quietly (a thin edge or a small mark, not a big wash), and its sources. Source material is print: serif on the lightest sheet, paragraph numbers in the margin (step 2).
4. **Nothing blocks.** No required fields; every step can be skipped; what the AI produces is only written in when the teacher says so.
5. **The teacher's words.** No 「版本」「Phase」「RAG」「選用」 on controls; navigation and buttons are in Chinese. CoRe is called 「單元想法」, with CoRe in small print.
6. **The class is context, not a field.** The class is the one the teacher came from; it appears once, in the breadcrumb. It is asked for in exactly one place: starting a lesson from the library when several classes use its unit.

## Tokens

### Colour

| Token | Value | Job |
| --- | --- | --- |
| `--color-page` | `#f7f5ec` | the page behind everything (cream) |
| `--color-paper` | `#ffffff` | cards, dialogs, menus: whatever sits on the page |
| `--color-paper-2` / `-3` | `#f4f2e9` / `#e9e6da` | wells, quiet tags / hover on a well, progress tracks |
| `--color-field`, `--color-sheet` | `#ffffff` | inputs; the print sheet (material, worksheets: they stay white) |
| `--color-ink` | `#191919` | text and heads (17.6:1 on white) |
| `--color-ink-2` | `#3d3d3d` | secondary text, lead paragraphs |
| `--color-muted` | `#666666` | meta lines, hints, crumbs (5.4:1 on the page, 5.0:1 on the left column) |
| `--color-field-edge` | `#858585` | input, chip and outline-button edges (3:1 or better on white and on the page) |
| `--color-rule` / `-strong` | `#e6e2d5` / `#d3cfc0` | hairlines and a soft card border / the rule under a focal block or around an open form |
| `--color-side` (+ `-selected`, `-hover`, `-rule`) | `#eef2e3` (`#dde6c9`, `#e4ebd3`, `#d9e1c6`) | the left column; the current page's pill (ink on it 13:1); hover; its hairlines |
| `--color-accent` (+ `-hover`, `-press`, `-ink`, `-text`) | `#5b3a9b` (hover `#4d2f87`, press `#3f2672`; `-ink` white; `-text` `#5b3a9b`) | 主紫, "you can act here": the filled action, links, selected filters and tabs (white on it 8.3:1; text 7.1:1 or better on white, the page and the wash) |
| `--color-accent-wash` / `-wash-2` / `-rule` | `#f0ebf9` / `#e2d8f3` / `#c9b8e8` | selected tiles / pressed / link underline |
| `--color-focus` | `#5b3a9b` | the focus ring (7.6:1 on the page) |
| `--color-lupine-blue` / `-green` / `-pink` | `#6c7fd1` / `#6fa341` / `#e7a9c8` | the blue card's fill, and the base green and pink for ticks, the 回顧 tile and the lupine illustration; **dark ink on them** (4.7:1, 5.9:1, 9.1:1; white on the blue is 3.8:1, so no) |
| `--color-card-green` / `-pink` | `#a8ce7b` / `#f1c9da` | the softer fills of the 「我想逐步設計」 and 「幫我檢核初稿」 cards and their markers in the 新增備課 menu (dark ink on them); the base green and pink above stay for ticks and small marks |
| `--color-lupine-*-wash`, `--color-lupine-leaf` | `#e8ebf8` / `#e6f0d9` / `#f9e9f1`, `#4f8a3a` | quiet backgrounds for small marks; the done tick (a graphic, not text) |
| `--color-star` | `#d4a72c` | Manna's star |
| `--color-manna-wash` / `-wash-2` / `-rule` / `-ink` | `#fffaec` / `#fbf0cc` / `#dcc16f` / `#6b4a0c` | everything Manna produced, and the button that asks her: a faint wash, a thin gold edge, small gold marks (ink on wash 7.7:1 and 7.1:1) |
| `--color-success`, `--color-warn-ink`, `--color-error` (+ washes) | | 順利 and saved / 卡住 and the demo banner / errors (each 5.5:1 or better on its wash) |

Contrast pairs (checked): white on 主紫 8.3:1; 主紫 on white, the page and its wash 7.1:1 or better; ink on lupine blue 4.7:1, on green 5.9:1, on pink 9.1:1; muted on the page 5.4:1. **White text sits only on 主紫.** The lupine colours never carry body text.

Rules: no colour literal outside `tokens.css`; never pure black as a surface (white is the card surface, on the cream page); grey text never sits on a coloured surface; red and green never carry meaning alone (every state also has a word or an icon).

### Type

Self-hosted with `@fontsource-variable` (pinned, `font-display: swap`, sliced by Unicode range). No request leaves for a font CDN.

| Role | Face | Size / weight |
| --- | --- | --- |
| Heads (h1-h4, `--font-display` is the sans family), row titles, Q numbers, the lesson clock | Noto Sans TC, 700, letter-spacing `--tracking-display` (-0.025em) | 700 on h1-h4, 600 elsewhere |
| Everything else | Noto Sans TC, `--font-body` | 400, 600 for labels and buttons |
| Latin names beside CJK (CoRe), and from step 2 material and worksheets | Georgia, `--font-print` | 400 |
| Machine identifiers only (codes, SHA, prompt templates) | system mono, `--font-mono` | 400 |

Scale (fixed): `--text-xs` 13 (tags) · `--text-sm` 14 (meta, hints) · `--text-md` 16 · `--text-lg` 18 (row titles, the big button) · `--text-xl` 21 (section heads) · `--text-2xl` 25 (page title on a phone) · `--text-3xl` 30 (page title) · `--text-clock` 44.

Heads: `h1` is the page title (30px; 25px under 760px), one per page. `h2` is a section (21px). `h3` is a row title or a sub-block (18px). `h4` 16px.

CJK rules: body never under 16px; prose `line-height` 1.75, UI 1.55, heads 1.3; measure `--measure: 40em`; no tracking, no uppercase; `line-break: strict`, `text-autospace`; `text-wrap: balance` on heads.

### Space, shape, depth, motion

- **Space:** `--space-3xs` 2 … `--space-4xl` 96; sections of a page are `--space-section` apart (56, 40 on a phone). Gutters `--gutter` 40 / 16.
- **Radius:** `--radius-control` 8 (buttons, inputs, wells) · `--radius-card` 12 (dialogs) · `--radius-mark` 16 (the two in-class buttons) · `--radius-pill` (tags).
- **Depth:** space and hairlines. Shadows only on things that float: `--shadow-overlay` (the help sheet over a narrow screen) and `--shadow-dialog` (the choose-a-class dialog), over `--color-scrim`.
- **Motion:** state only. `--dur-micro` 120ms for colour, `--dur-short` 220ms for a chevron; only `transform`, `opacity` and colours move. Under `prefers-reduced-motion: reduce` everything ends at once.
- **Layers:** `--z-sticky` (top bar, bottom nav), `--z-sticky-nav` (demo banner), `--z-overlay` (dialogs, the leave confirm, the help sheet).

## Layout

- **Top bar** (`TopBar.tsx`, `.shell-top`): on a wide screen it is transparent and not sticky, so the page's top edge is unchanged. At the left the greeting (「早安，{稱呼}」, 「老師」 without one; on the home page only), at the right `NotificationSlot` (empty until the bell exists), the settings gear (link to `/preferences`, accessible name 「設定」: it replaces the old 備課偏好 link) and the account menu (`AccountMenu.tsx`: 稱呼 with 設定／修改, under a small 「管理」 label the links the role allows (知識庫, 教材與範本管理, 後台管理, 研究儀表板), and 登出). On a narrow screen it is sticky with ☰, the wordmark and the same tools, and the greeting moves into the home page.
- A page that takes over the bar renders into its slot (`TopBarSlot`): during a lesson the bar shows only 「上課中 · 已同步」 and 「結束本節課」, and the bottom bar is gone, so nothing invites a stray tap.
- **Frames** (`.workspace`): list pages 1040px; working pages with two columns (lesson, 單元想法, 課後補寫, admin) 1200px; the in-class console 880px; single-column text pages 800px; 我的作品 1280px (`--container-gallery`: a wall of cards, at least 240px each; its list view stays 800px wide).
- **Breakpoints:** 760px (shell, rows, single column), 1100px (the lesson page's side column goes under the main one), plus the older 75rem / 60rem / 40rem inside screens not rebuilt yet.

## Components

- **Sidebar (`Sidebar.tsx`, `shell.css`).** On the pale-green column: the lupine mark and the 「manna」 wordmark (the large lupine is the growth card's), `SearchSlot`, the 「＋新增備課」 menu (`NewPrepMenu.tsx`; its four entries are `PREP_ENTRIES` in `lib/create.ts`, shared with the home cards; each entry is a link to the home page with that entry opened in the chat window (`startLink`, the tool rides in the router state)), 首頁, the group 我的課例 (備課 `/prep` with its count, 課堂紀錄 `/record` with its count, 課程反思 `/record?show=reflection` with a purple badge of how many are waiting; a count of zero shows nothing), the group 社群 (社群分享, only while the research switch is on), `AboutMeSlot`, and at the bottom a folded 更多 (its toggle reads like the small group labels; 教材與範本: 我的教材, 平台教材, 學習單範本; then 班級與課例; it opens by itself when the page is inside it). There is no 最近 and no 通知 in the column. `/create/*` counts as 首頁, `/worksheets…` and `/prep/:id` as 備課. A hover tooltip with the name appears only when the column is folded to icons; it folds to a rail on a wide screen and is a drawer behind ☰ on a narrow one.
- **Home (`PrepHomePage.tsx`).** Top to bottom: `ActivityStrip` (a row of small tiles; today only 回顧, absent when empty), the main column `RecentUnit` (the unit touched last with five steps, the next one marked 「下一步・…」, and 「查看更多（另有 N 個單元進行中）」 only when N > 0), `GrowthCard` (「你多想到了這些」, with the large lupine; waiting state 「等待中」 until `GrowthContent` has something) and `HomeChat` (the chat window, below; last in the column, so what she was working on is read first and the composer sits at the bottom like a chat — it brings its current question into view, focused, when she arrives from ＋新增備課 or 回上一步, and without moving the focus when she comes back (Back, a reload) to a conversation she left half answered; a plain visit stays at the top. The shell scrolls every new page to its top in an effect that runs after the window's, so the window's scroll waits a frame, #335). With 社群 on, a right column: `Trending` (本週熱門: the three most borrowed shares of the last 7 days, or the newest; her own is marked 「你」) and `MyShares` (我的分享: the total of borrows and her five most borrowed shares). With 社群 off the right column and its requests are gone. `PrepCards` are the four options of the chat window's first question: 「Manna 幫我設計」 (purple, white text; subtitle 「邊讀邊做或讀完再做」), 「照我的範本設計」 (blue), 「我想逐步設計」 (soft green) and 「幫我檢核初稿」 (soft pink), dark ink on the three lupine ones. All four are buttons that ask their questions in the window. The page has one sr-only `h1` 「首頁」; 「今天想準備什麼？」 is an `h2`. Slots other work fills: `useActivityItems` (activity tiles), `GrowthContent`, `StickerTotal` and `ItemSticker` (`StickerSlot.tsx`), `NotificationSlot`, `SearchSlot`, `AboutMeSlot` (`shell/slots.tsx`); each renders nothing today.
- **Buttons.** `primary-button`: filled accent, **one per view** (`big-button` makes it 52px on teach-mode views: 「開始上課」). `secondary-button`: white with a light grey border, ink text, a 1px lift on hover and a pressed state (primary lifts the same way), for a form's own submit when the view's filled action is elsewhere. `text-link`: the default for everything else (bold; `is-plain` for utilities like 修改, 取消, 更多); on touch screens it gets a 44px box. `manna-button`: gold outline, only for asking Manna. `ghost-button`, `small-button`, `decision-button` remain inside screens not rebuilt yet. Disabled is three channels: opacity or muted colour, `not-allowed`, the native attribute.
- **Ruled rows** (`.rows` > `.row`): the replacement for cards. A row is a title (sans 18px, a link), one quiet meta line (14px muted), and at the right a short fact with at most one or two text actions (`.side`). What a row opens in place (a note, the classes to assign) spans the row beneath it (`.row-more`). Ordered lists number their titles (`.num`). Under 760px the side drops under the title.
- **Focal block** (`.next`): on the home and class pages, the next lesson: a quiet kicker (「接下來 · 高一 3 班」), the title as the page's `h1`, one sentence, and the filled 「開始上課」 with 「繼續備課」 as a text link. Closed by a strong rule.
- **Page head** (`.page-head`, `.crumbs`, `.lead`, `.head-row`): crumbs in 14px muted, the `h1`, a lead paragraph; a `head-row` puts a section's one action at the right of its heading.
- **Forms opened in place** (`.inline-form-block`): between two strong rules, no frame. Not for add / upload / new actions: those use the Dialog below.
- **單元想法 on the unit page** (`.unit-ideas`, `.ledger`): one summary line under the lessons, 「單元想法：寫了 2/8 題」 with CoRe in small print, that opens on click to the eight questions as a ledger (written ones in ink with an accent Q number, empty ones muted with 「寫一點」) and a link to the 單元想法 page. It never gates anything. Its line, shared with the home section (`IDEAS_HINT`), says Manna reads what is written when it designs worksheets. Units, lessons and the list of every unit (備課庫, `/units`, reached from 班級) all count as 班級 in the top bar.
- **Chat window on the home page (`HomeChat.tsx`, `GuidedStart.tsx`, `StartCard.tsx`, `start.css`; #321).** The questions before a conversation are asked in one bordered panel on the home page, the way an assistant asks them in its own chat: Manna asks one question, the teacher answers by pressing an option, the answer stays above as her own bubble (right-aligned, `--color-accent-wash`) with 「改」, and a composer sits at the bottom the whole time. Nothing changes page until generation starts; then the conversation page opens (`/prep/:id`, worksheet left, chat right). `/start/:tool` only redirects to `/` with the tool in the router state. The first question is 「今天想準備什麼？」 with `PrepCards` as its options; words typed into the composer and sent (Enter, or the round 「送出」 button) open 「Manna 幫我設計」 with those words as the request. A question is a `section` with a step line (「第 1 題，共 2 題」, 「Manna 讀完發現」 for one Manna raises, 「最後確認」), the question as a focusable `h2` (focus moves there when the question changes; a plain visit to the home page never moves focus) and its options as full-width buttons (title + one-line hint) in a `group` named by the question; it has no border, only a rule in Manna's gold on its left. Steps: `worksheet` = 文章 → (這份看起來是一份學習單, only when the material looks like one; 「把它當範本」 switches to `mimic` in the same window) → (段落, only above 40 paragraphs) → 學生什麼時候做？ (〔邊讀邊做〕 / 〔讀完再做〕; the one chosen last time carries the tag 「上次用這個」, kept in the browser) → 可以開始了; `mimic` = 範本 → 課文 → (段落) → 可以開始了; `stepwise` = 課文 (or 「之後再放」) → the lesson form (`StepwiseForm`), whose cancel is 「重新選」; `review` (幫我檢核初稿, `ReviewStart.tsx`, its words and its kept draft in `lib/reviewStart.ts`) = 初稿 (〔貼上初稿〕 opens a dialog with 初稿標題 and 初稿文字; 〔上傳 Word／PDF〕 picks a file; a file that cannot be read keeps the question open and says why) → 課文 (required) → 可以開始檢核了 (對照單元 when she has units, the wait while Manna reads a PDF's layout, and 「開始檢核」, which opens `/draft-reviews/:id`). `/draft-reviews` itself is only the list 「我的初稿檢核」 with the link 「檢核新的初稿」 back into the window; the first question links to it (「看以前檢核過的初稿」). Answers are the list 「已經決定的」; its first row is 「要做什麼」 (the tool), and 「改」 there goes back to the first question with the typed words and the article kept. A reopened question offers 「不改了」, and the article question says which article is in use. The composer of `worksheet` and `mimic` is the optional request 「還有要交代 Manna 的嗎？（可以不寫）」, there on every step; 「開始產生」 appears beside it on the last step only (`stepwise` and `review` have no request and no composer). The last question 「可以開始了」 holds no fields and no link out of the chat (#328): it lists 「這次的設定」, one row per setting with its value now and 「改」 — 班級／程度 (不指定, or one of her classes), 題數 (自動 with what that means for the chosen 學生什麼時候做, 5/8/10/12/15, or 自己填 3–30 with 好了), 思考層次（Bloom） (自動 or a preset of `BLOOM_PRESETS`, each option showing its shares of the total; with 題數 自動 the total is the tool's default, as the card says), 題型 (自動, or several of `formatChoices` ticked and 好了) and 單元 (不選, or her units, the one worked on last first). 照我的範本設計 lists only 班級／程度 and 單元 (its sample decides the rest); a teacher without classes or units has no row for them. 「改」 asks that one question in a card of its own in the chat (step line 最後確認, 「不改了」 to leave it), and its answer goes back to the last card with the focus on its heading. Nothing changed sends what the home page always sent; a changed one sends `class_id` (also to the objective drafts), `options.bloom_counts` with `question_count`, or `options.answer_formats`. Bloom's 自訂 per level stays on the full form `/create/:tool`, which is kept for the links that open it with a material or a sample but is no longer linked from here. 「開始產生」 shows the objective drafts in place of the question, then makes the session; it cannot be reached with a slot empty, so no 「先附上…」 message exists here. None of the words says 評量, 出題 or 考題: teachers read those as a test paper. A draft is kept per history entry, so a reload, Back and the conversation's 「回上一步」 find every answer again, while a fresh visit to the home page starts with nothing chosen; a dialog closed without a choice gives the focus back to the option that opened it. On a narrow screen the four options stack and the window takes the full width.
- **Decision card in the prep conversation (`DecisionCard.tsx`, words in `lib/prepDecisions.ts`; #321 C).** After a worksheet is generated, what still waits for the teacher is asked in the conversation column of `/prep/:id`, one card at a time, in the worksheet's order: a block that needs her own material (「E 區需要你提供素材，要怎麼處理？」) or a block whose step failed (「…沒有產生成功，要怎麼處理？」). The card is the home window's card without its page-sized heading: a small line (「Manna 想請你決定」, with 「（還有 n 件）」 when more wait), the question as an `h3`, the block's own notice, and full-width options with a one-line hint each. For a block that needs material: 〔把素材交給 Manna〕 asks 「素材在哪裡？」 (上傳檔案／從教材挑選／貼上文字, with 「回上一步」) and then has the block rewritten from that material; 〔我自己寫〕 shows that block on the worksheet (on a narrow screen it switches to the 學習單 tab); 〔先不處理〕 puts the question away. For a failed block the first option is 〔重新產生〕. 我自己寫 and 先不處理 are remembered for the worksheet in the browser; the notes on the worksheet stay as they are, and a block written from her material says so there (「這一區依你提供的素材《…》出題。」). Nothing is asked while the worksheet or a chat turn is running, and a card that appears by itself never takes the focus. When her own answer puts a card away the focus is not lost: after 先不處理 the next card's question takes it, and when none follows (or after a hand-over that started) it goes to the composer; 我自己寫 moves it to the block. A material that could not be handed over, or a 重新產生 that could not start, keeps the question open and says why. The note 「這一區依你提供的素材《…》出題。」 shows only on a block without a notice of its own.
- **Unit choice at the start of a conversation** (`UnitPick.tsx`): where a 備課對話 starts (on the last question of the home page's chat window, and in 設定 on `/create/:tool`) an optional 「這是哪個單元的？（可以不選）」 names the unit whose 單元想法 the worksheets made there read; it is not shown to a teacher without units, for 逐步設計 (which asks in its lesson form) or for 課堂活動 (no worksheet).
- **Dialog** (`web/src/components/Dialog.tsx`, `.scrim` > `.dialog`): every add / upload / create-new action (上傳檔案, 貼上文字, 加入網址, 上傳我的學習單, 新增班級, 新增單元, 新增一節課例) opens this one modal instead of unrolling a form on the page; no second modal system. It is `role="dialog"` (or `alertdialog`), `aria-modal`, labelled by its heading. Focus starts on the first field, Tab stays inside, Escape, × and 取消 close it, and focus returns to the button that opened it. A form inside reports `useDialogGuard({ busy, dirty })`: while `busy` (saving, uploading) it cannot be closed; while `dirty` closing first asks 「要放棄剛才輸入的內容嗎？」 inside the dialog (繼續編輯 / 放棄並關閉); a click on the backdrop is the same as Escape. Errors show inside the dialog. On success the dialog closes and the page says what happened. Forms opened in place (`.inline-form-block`) remain only for onboarding invitations and edit-in-place fields, not for adding things.
- **Fields.** Label above (14px, 600), helper below in muted 14px, a 1px `--color-field-edge` border that never changes width. Selects keep native behaviour with a drawn chevron. Focus is one mark: the edge turns 主紫 and an inset 2px outline thickens it, with no second ring outside; the big search field (`.lib-search`) and the ⌘K box (`.search-palette-box`, where the box carries the edge and the input inside draws nothing) look the same. Fields do not float, so no shadow.
- **Chips** (`.chip`): a pill with the 1px `--color-field-edge` edge, white unless a view sets its own fill (`.way-button` is clear); chosen, the edge turns 主紫 and doubles inward to 2px (no ring outside) over the wash with 主紫 text, so it reads by width as well as colour. A row of filter chips (「只看：」, 「標籤：」) starts with its label as plain text and has no frame around it; a row that scrolls sideways keeps room for the focus rings.
- **Manna content** (`help-entry`, `ai-suggestion`, `candidate-card`, `ai-status`, `manna-label`): a gold well, no border; it opens with the star and 「Manna」; its sources sit under a gold hairline; secondary text inside it is `--color-ink-2`. On the lesson page her panel sits in the side column, a step quieter than the plan.
- **Lesson workspace** (`.guided` > `.rail` + `.stage`, `sop.css`): the whole lesson page. The progress rail (232px, sticky; under 760px one line, 「第 3 步，共 7 步　看全部步驟」) lists the seven steps, each with what it already holds, and ends below a hairline with 「產生學習單」 (`.rail-end`); a tick means "has something", never "required". The page opens on the step of the last visit, else step 1. The stage shows one step: its title (30px) with 「對照教材」 at the right, a lead sentence, blocks parted by space, and at the bottom 上一步 / 先略過這一步 / the view's one filled button, 「下一步：…」; on step 7 that button is the big 「產生學習單」. 「開始上課」 is a secondary button in the page head on every step.
- **Teacher's writing** (`.mine`): ink on a ruled line with quiet tools (修改, 刪除) at the right. A form opened in place (`.stage-form`) sits between two strong rules.
- **Manna in a step** (`.manna-well`, `.decide`): a gold well directly under the paragraph or objective type it is about: star, 「Manna 建議 · 第 3 段」, the suggestion, 為什麼建議, sources under a gold hairline, then 採用 (accent edge) / 修改後採用 / 不用. While she works the same well says what she is doing and for how long (`.manna-progress`). 「尚未完成課綱連結」 is the one amber tag (`.warn-tag`).
- **Print** (`.material-sheet`, `.sop-quote`, `.material-viewer`): the source text is serif on the lightest sheet with `¶n` in the margin; a paragraph quoted above its tasks uses the same face without the sheet. 「對照教材」 slides the sheet in from the left: beside the step from 1100px up (the rail gives way), over the page below that.
- **Collapsible sections** (`plan-section`): **retired** with 本節概要 (the lesson page's old first view). Its CSS is still in `app.css`.
- **Saved state** (`.saved`): plain words at the right of a working page's head: 「會自動儲存」, 「尚未儲存」, 「儲存中…」, 「已自動儲存 14:32」, or 「沒有存到：…　再試一次」. There is no save button on the lesson page.
- **Panels** (`panel-card`): **retired.** Screens not rebuilt yet still carry the class; it is now only a block parted from the one before it by space and one hairline. Do not use it in new code. A page has at most one layer of filled surface.
- **Tags** (`soft-tag`, `status-pill`, `record-pill`): 13px, only where they carry a fact (a mark's kind, a selection count). No 「選用」「可略過」 labels: what can be skipped is said once, in a sentence.
- **Notices:** a tinted well (`info`, `success`, `warn`), ink text, no side stripe.
- **左側色條：** 提示、警告、確認、刪除提示一律用 `Notice`（淺底、無色條；CSS-only 的同類方塊同樣只用淺底加圓角），不再用色條表示狀態。只留兩種線：①「Manna 改了這一區」用 `--color-manna-mark`，這是區塊裡唯一的判讀線索，所以要夠深（對白底 3:1 以上）；② Manna 內容旁的細線（`.material-excerpt`、`.prep-goal-relation`、`.ws-revise-form`，用 `--color-manna-rule`）與列印學習單的縮排線（`.ws-procedure`、`.ws-support`、`.prep-script`），旁邊已有文字說明或屬版面結構，只是裝飾。
- **Leave confirm** (`leave-confirm`): when a page with unsaved work is left, a dialog over the scrim asks 儲存後離開 / 留在這頁 (focused first, also Escape) / 不儲存，直接離開. Never `window.confirm`.
- **In-class console:** the lesson title with the clock (44px sans, tabular figures) at its right; two big marks (順利 green, 卡住 amber; 2px outline, an icon, the word and a short caption; 200px tall, a quarter of the screen each on a phone); then what was marked, newest first, as ruled rows with quiet corrections.

## Do and don't

Do:
- Put every new colour, size and face into `tokens.css` first, then use the token.
- Give each view exactly one `primary-button`; check it with the page's other actions demoted to `text-link`.
- Mark anything the AI produced with the Manna gold, and show its sources next to it.
- Give every control `:focus-visible`, `:hover` (behind `@media (hover: hover)`), and a disabled state.
- Check new screens from 320px to 1920px: no sideways scroll, controls 44px on touch.

Don't:
- Put a border around a section, or a card inside a card. Use space, a heading and hairlines.
- Ask for the class on a page. It is context (principle 6).
- Use system words on controls (版本, Phase, RAG, 選用), tracked capitals, or a label above a head that only names it.
- Use emoji as icons, gradients, glows, or shadows on anything that does not float.
- Use colour as the only signal, or grey text on a tinted surface.
- Load fonts or anything else from a third-party CDN.
- Animate `width`, `height`, `top`, `left` or `all`.

## Not done (yet)

- **Lesson workspace, later:** Manna inside steps 4 to 7 (they are manual editors now), automatic procedural scaffolds, the version history behind the saved line, annotations on the material, and the 「問資深教師」 button (step 4).
- **學習單 (step 3)** and **AI 資深教師 (step 4):** the destination exists as an honest placeholder; the senior-teacher button is not in the app yet.
- **Screens not rebuilt:** the 單元想法 (CoRe) editor, 課後補寫, 備課偏好, the first-use survey and admin still use their earlier layout (wells for steps and choices, `ghost-button` utilities, more than one filled button on the CoRe editor and admin).
- **Dark mode.** Left out on purpose: the gold-on-wash Manna role and the two record tones need their own pairs and a contrast pass in both modes.

## Exports

`web/src/styles/tokens.css` (tokens) · `base.css` (elements, focus, motion policy) · `components.css` (controls, fields, tags, notices) · `shell.css` (demo banner, top bar, frames, sign-in) · `app.css` (unit page, 單元想法, lesson planning, preferences, admin) · `record.css` (the console's parts, 課後補寫, the phone remote) · `views.css` (rows, the focal block, page heads, text links, the dialog, the console layout) · `sop.css` (the lesson workspace: rail, steps, Manna wells in a step, the print sheet and the material viewer; loaded last).

## Lupine restyle (colour logic and form)

- **Colour logic (issue #259).** A cream page (`#f7f5ec`) with white cards and a pale-green left column. One purple (主紫, `#5b3a9b`) means "you can act here". The lupine blue, green and pink colour the four prep cards and small marks, never body text. Any other colour comes from content (worksheets, materials, images). Gold stays only as the AI marker, quieter than before. State colours (success, warn, error) stay functional and calm. Worksheets and material sheets stay white.
- **Form.** Headings are the sans family at 700 with tight tracking; the serif (`--font-print`) is kept only on worksheet and material sheets. Radii are soft (controls 10px, cards and dialogs 16px, pills for tags and chips). Flat: hairlines and space do the work; shadows only on floating things (popovers, dialogs, sticky bars). The selected sidebar item is a pill in `--color-side-selected` with ink text.
- **Light only.** The page does not follow a dark colour scheme.
