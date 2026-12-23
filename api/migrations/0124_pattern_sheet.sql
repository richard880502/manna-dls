-- Manna DLS: #642 — 句型學習單. The teacher gives one sentence pattern and confirms its rule; the
-- worksheet has fixed steps from example sentences to the student's own: a new prep turn kind
-- `pattern`, one job step `pattern` (prompt `pattern_sheet`), and the two questions of the home
-- page (prompts `pattern_suggestions` and `pattern_rule`).

ALTER TABLE prep_turns DROP CONSTRAINT prep_turns_kind_check;
ALTER TABLE prep_turns ADD CONSTRAINT prep_turns_kind_check CHECK (kind IN
    ('worksheet', 'assessment', 'activity', 'resources', 'ask', 'revise',
     'comprehension', 'tiered', 'kit', 'chat', 'vocabulary', 'pattern'));

ALTER TABLE worksheet_jobs DROP CONSTRAINT worksheet_jobs_step_check;
ALTER TABLE worksheet_jobs ADD CONSTRAINT worksheet_jobs_step_check
    CHECK (step IN ('tasks', 'warmup', 'scaffolds', 'exit_ticket', 'template', 'bloom', 'bloom_check', 'differentiate', 'words', 'pattern'));

-- 模型比較: a 句型學習單 turn is a worksheet result like the other worksheet kinds.
CREATE OR REPLACE VIEW research.blind_results AS
SELECT tu.id AS turn_id, tu.session_id, a.round_id, a.model_id,
       tu.blind_model_id, tu.blind_excluded,
       te.id AS teacher_id, te.research_id, te.school_track, te.role AS teacher_role,
       CASE WHEN tu.kind IN ('worksheet', 'comprehension', 'tiered', 'vocabulary', 'pattern') THEN 'worksheet' ELSE tu.kind END AS result_kind,
       tu.kind, tu.status, tu.created_at, tu.finished_at,
       CASE WHEN tu.finished_at IS NOT NULL THEN extract(epoch FROM tu.finished_at - tu.created_at)::float8 END AS wait_secs,
       tu.worksheet_id,
       -- the text models the turn's own calls used (not the judges', memory's, pictures' or OCR's),
       -- for the mismatch check
       ARRAY(SELECT DISTINCT i.model FROM ai_interactions i
              WHERE (i.prep_turn_id = tu.id OR (tu.worksheet_id IS NOT NULL AND i.worksheet_id = tu.worksheet_id
                     AND i.created_at >= tu.created_at AND i.created_at <= COALESCE(tu.finished_at, now())))
                AND i.module NOT IN ('siop_selfcheck', 'worksheet_bloom_check', 'teacher_memory_extract',
                                   'memory_graph_extract', 'memory_graph_embedding', 'admin_model_test',
                                   'worksheet_image', 'material_ocr')
              ORDER BY 1) AS used_models,
       (SELECT count(*) FROM ai_interactions i WHERE i.prep_turn_id = tu.id AND i.status = 'timeout') AS timeouts,
       (SELECT COALESCE(sum(COALESCE((i.usage ->> 'prompt_tokens')::numeric, 0)
                          + COALESCE((i.usage ->> 'completion_tokens')::numeric, 0)), 0)::bigint
          FROM ai_interactions i
         WHERE (i.prep_turn_id = tu.id OR (tu.worksheet_id IS NOT NULL AND i.worksheet_id = tu.worksheet_id
                AND i.created_at >= tu.created_at AND i.created_at <= COALESCE(tu.finished_at, now())))
           AND i.module NOT IN ('siop_selfcheck', 'worksheet_bloom_check', 'teacher_memory_extract',
                                   'memory_graph_extract', 'memory_graph_embedding', 'admin_model_test',
                                   'worksheet_image', 'material_ocr')) AS tokens,
       r.score, COALESCE(r.reasons, '{}') AS reasons, r.comment, r.shown_at, r.skipped_at, r.rated_at,
       r.worksheet_version_no,
       (SELECT count(*) FROM teacher_decisions d JOIN ai_interactions i ON i.id = d.ai_interaction_id
         WHERE d.thumbs = 'up' AND (i.prep_turn_id = tu.id OR (i.worksheet_id IS NOT NULL AND i.worksheet_id = tu.worksheet_id))) AS thumbs_up,
       (SELECT count(*) FROM teacher_decisions d JOIN ai_interactions i ON i.id = d.ai_interaction_id
         WHERE d.thumbs = 'down' AND (i.prep_turn_id = tu.id OR (i.worksheet_id IS NOT NULL AND i.worksheet_id = tu.worksheet_id))) AS thumbs_down,
       EXISTS (SELECT 1 FROM usage_logs u WHERE u.event IN ('worksheet_exported', 'worksheet_bundle_exported')
                 AND u.teacher_id = te.id AND tu.worksheet_id IS NOT NULL AND u.worksheet_id = tu.worksheet_id) AS exported,
       (SELECT count(*) FROM worksheet_versions v WHERE tu.worksheet_id IS NOT NULL AND v.worksheet_id = tu.worksheet_id
           AND v.cause IN ('edit', 'regenerate', 'undo'))
         + CASE WHEN tu.plan_edited_at IS NOT NULL THEN 1 ELSE 0 END AS edits
  FROM prep_turns tu
  JOIN prep_session_models a ON a.session_id = tu.session_id
  JOIN teachers te ON te.id = a.teacher_id
  LEFT JOIN prep_turn_ratings r ON r.turn_id = tu.id
 WHERE tu.kind IN ('worksheet', 'assessment', 'comprehension', 'tiered', 'vocabulary', 'pattern', 'activity', 'kit');

-- ---------------------------------------------------------------- scaffolds
INSERT INTO scaffolds (scaffold_code, version, name, category, process_stage, professional_task,
                       support_form, support_provider, use_level, adaptation_rule, evidence) VALUES
('SC-PATTERN-SHEET', 1, '句型學習單：例句、引導問題和練習', 'content_design_support',
 '學習單產生器（句型學習單）',
 '為老師指定的句型補例句和對照句，寫引導問題、理解檢查題、練習和應用任務',
 'Manna 一次呼叫；步驟、順序和版面由程式決定，規則用老師確認過的文字；例句出處由程式比對判定；自己找規則時，最後一頁之前會說出句型的內容由程式擋下',
 'AI', 'individual',
 '教師決定教哪個句型和它的規則，可以修改每一題、重新產生任何一區，舊版本保留在版本紀錄',
 'ai_interactions（module = pattern_sheet，含檢查與修復紀錄）、worksheet_versions'),
('SC-PATTERN-SUGGEST', 1, '句型學習單：從文章挑值得教的句型', 'content_design_support',
 '備課（句型學習單選句型）',
 '從課文裡挑 2 到 3 個值得教的句型，各附課文裡的句子和一句理由',
 '句子要逐字出自課文，程式找不到的句子和沒有句子的句型都拿掉；老師自己決定要教哪一個',
 'AI', 'individual',
 '教師可以改寫或自己填任何句型',
 'ai_interactions（module = pattern_suggestions）、usage_logs（patterns_suggested）'),
('SC-PATTERN-RULE', 1, '句型學習單：整理句型的形式、意思和用法', 'content_design_support',
 '備課（句型學習單確認規則）',
 '寫出句型的形式、意思和使用時機，並找出課文裡用到它的句子',
 '寫出的規則由老師確認或修改後才用；課文句子要逐字出自課文',
 'AI', 'individual',
 '教師可以改寫每一欄',
 'ai_interactions（module = pattern_rule）、usage_logs（pattern_rule_asked）');

-- ---------------------------------------------------------------- prompts
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template) VALUES
('pattern_sheet', 1,
$p$你是「蔓娜計畫」數位備課平台裡協助臺灣高中英文教師做「句型學習單」的助理。老師已經決定這次要教哪一個句型，也確認過它的形式、意思和用法，照老師的寫，不可以改。學習單的步驟是固定的：讀例句、仔細看、找出規則、檢查理解、練習、應用、和同學分享。你只負責寫下面的內容。學生是以英文為外語的高中生，所有欄位都用英文。

1. names：文法書上怎麼稱呼這個句型，1 到 4 個英文名稱（只用來檢查，不印給學生）。
2. examples：例句清單，一共 5 句。課文裡真的用到這個句型的句子一定要先逐字抄進來（只是剛好有同樣的字、不是這個句型的不要抄）；不夠再自己寫，每一句自己寫的都要按順序含有固定字。老師貼的課本例句已經在學習單上，不用再抄。句子要短、清楚、符合班級程度，彼此的內容不同。
3. contrast 和 contrast_point：一句很像例句但「沒有」用這個句型、意思因此不同的句子，以及用簡單英文說明差在哪裡、為什麼。
4. questions：3 到 4 個引導學生自己發現規則的問題和答案，順序是先注意到哪些字一直出現，再想意思，最後看字放在句子哪裡。問題裡不可以寫出句型、它的名稱、它的形式，也不可以出現 S + V 這類文法代號。
5. checks：剛好 3 個檢查理解的問題（concept checking questions）和簡短答案。用是非、二選一或很短的回答；每題 12 個字以內，只用班級程度內的簡單字，不可以按順序用到固定字。
6. practice：4 到 6 題有引導的練習，由易到難：先選一選（options 放 2 到 4 個選項，answer 和其中一個完全相同），再完成句子，最後改寫。沒有選項的題目 options 給空陣列。每題都要有 answer。
7. about_text：用這個句型寫一句和課文有關的句子的任務。about_me：用這個句型寫一句和自己生活有關的句子的任務，不可以要求寫個人隱私。
8. model_answers：剛好兩句，依序是 about_text 和 about_me 的示範答案（只印在教師版）。

每個欄位都是一段純文字：不要換行，不要使用 LaTeX 或 Markdown 符號。不詢問、也不使用學生的個人資料。$p$,
$p$年段／學制：{{school_track}}
班級特性：{{class_profile}}
老師的要求與註記：
{{teacher_notes_for_ai}}

這次要教的句型：{{pattern}}
老師確認的規則：
{{rule}}
固定字：{{fixed_words}}
學生怎麼學：{{approach}}

老師貼的課本例句：
{{textbook_examples}}

課文：
{{passage_numbered}}$p$),
('pattern_suggestions', 1,
$p$你是「蔓娜計畫」數位備課平台裡協助臺灣高中英文教師備課的助理。老師要做一份句型學習單（一次教一個句型），請從課文裡挑 2 到 3 個最值得教的句型。

挑句型的條件：
- 課文裡真的有用到它。
- 適合班級的程度，學生學會後自己寫句子用得到。
- 不挑班上一定早就會的基本句型。

每一個要寫：
1. pattern：句型本身，例如「so + adj. + that + S + V」，120 個字元以內。
2. sentences：課文裡用到它的句子，逐字抄整句，不改任何字，1 到 3 句。
3. reason_zh：30 個字以內的白話繁體中文，說為什麼值得教，不要寫稱讚或空泛的話。

課文裡沒有適合教的句型就給空陣列。不詢問、也不使用學生的個人資料。$p$,
$p$年段／學制：{{school_track}}
班級特性：{{class_profile}}
老師的要求：{{teacher_request}}

課文：
{{passage_numbered}}$p$),
('pattern_rule', 1,
$p$你是「蔓娜計畫」數位備課平台裡協助臺灣高中英文教師備課的助理。老師要教下面這個英文句型，請整理它的規則讓老師確認，全部用學生看得懂的簡單英文，每一欄 200 個字元以內。

1. form：句型的形式（字怎麼排、各位置放什麼）。
2. meaning：它表達什麼意思。
3. function：什麼時候用它，寫成接在「I can use this pattern to」後面的動詞片語，例如「say what happens because something is very big or strong」。
4. article_sentences：課文裡用到這個句型的句子，逐字抄整句，不改任何字，最多 6 句；沒有就給空陣列，不要自己編。

每個欄位都是一段純文字，不要使用 Markdown 符號。不詢問、也不使用學生的個人資料。$p$,
$p$年段／學制：{{school_track}}
班級特性：{{class_profile}}

句型：{{pattern}}
老師貼的課本例句：
{{textbook_examples}}

課文：
{{passage_numbered}}$p$);
