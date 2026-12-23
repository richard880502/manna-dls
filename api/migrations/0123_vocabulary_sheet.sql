-- Manna DLS: #642 — 單字學習單. The teacher gives the words to teach and the worksheet has fixed
-- steps that teach exactly those words: a new prep turn kind `vocabulary`, one job step `words`
-- (prompts `vocab_sheet_words` and, for 加選活動, `vocab_sheet_extras`), and the word suggestions
-- of the home page (prompt `word_suggestions`).

ALTER TABLE prep_turns DROP CONSTRAINT prep_turns_kind_check;
ALTER TABLE prep_turns ADD CONSTRAINT prep_turns_kind_check CHECK (kind IN
    ('worksheet', 'assessment', 'activity', 'resources', 'ask', 'revise',
     'comprehension', 'tiered', 'kit', 'chat', 'vocabulary'));

ALTER TABLE worksheet_jobs DROP CONSTRAINT worksheet_jobs_step_check;
ALTER TABLE worksheet_jobs ADD CONSTRAINT worksheet_jobs_step_check
    CHECK (step IN ('tasks', 'warmup', 'scaffolds', 'exit_ticket', 'template', 'bloom', 'bloom_check', 'differentiate', 'words'));

-- 模型比較: a 單字學習單 turn is a worksheet result like the other worksheet kinds.
CREATE OR REPLACE VIEW research.blind_results AS
SELECT tu.id AS turn_id, tu.session_id, a.round_id, a.model_id,
       tu.blind_model_id, tu.blind_excluded,
       te.id AS teacher_id, te.research_id, te.school_track, te.role AS teacher_role,
       CASE WHEN tu.kind IN ('worksheet', 'comprehension', 'tiered', 'vocabulary') THEN 'worksheet' ELSE tu.kind END AS result_kind,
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
 WHERE tu.kind IN ('worksheet', 'assessment', 'comprehension', 'tiered', 'vocabulary', 'activity', 'kit');

-- ---------------------------------------------------------------- scaffolds
INSERT INTO scaffolds (scaffold_code, version, name, category, process_stage, professional_task,
                       support_form, support_provider, use_level, adaptation_rule, evidence) VALUES
('SC-VOCAB-WORDS', 1, '單字學習單：每個字的練習內容', 'content_design_support',
 '學習單產生器（單字學習單）',
 '為老師指定的每個英文字寫英文意思、猜意思題、詞族與字形題、搭配詞、造句主題和示範句',
 'Manna 每次最多 4 個字一次呼叫；單字清單、活動順序和版面由程式決定；詞族由詞典確認、搭配詞要逐字出自課文，沒通過的部分留空並告訴老師',
 'AI', 'individual',
 '教師決定教哪些字，可以修改每一題、重新產生任何一區，舊版本保留在版本紀錄',
 'ai_interactions（module = vocab_sheet_words，含檢查與修復紀錄）、worksheet_versions'),
('SC-VOCAB-EXTRAS', 1, '單字學習單：加選活動', 'content_design_support',
 '學習單產生器（單字學習單）',
 '依老師加選的活動寫同反義字、分類或概念圖',
 '一次呼叫處理全部的字；程式檢查每個字都分到一類、同反義字不是要教的字',
 'AI', 'individual',
 '教師可以修改或重新產生任何一區',
 'ai_interactions（module = vocab_sheet_extras）、worksheet_versions'),
('SC-WORD-SUGGEST', 1, '單字學習單：從文章挑值得教的字', 'content_design_support',
 '備課（單字學習單選字）',
 '從課文裡挑 5 到 8 個值得教的字，各附一句理由',
 '候選字和難度等級由程式依大考中心字表找出，Manna 只能從中挑選；老師自己決定要教哪些字',
 'AI', 'individual',
 '教師可以刪掉、改寫或自己增加任何字',
 'ai_interactions（module = word_suggestions）、usage_logs（words_suggested）');

-- ---------------------------------------------------------------- prompts
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template) VALUES
('vocab_sheet_words', 1,
$p$你是「蔓娜計畫」數位備課平台裡協助臺灣高中英文教師做「單字學習單」的助理。老師已經決定這次要教哪些字。學習單的步驟是固定的：自評、猜意思、認識字形和詞族、片語搭配、自己造句、口頭分享。你只負責寫每個字的內容，清單上的每個字剛好寫一筆，不可以增加、刪掉或換字。學生是以英文為外語的高中生，除了 meaning_zh 以外全部用英文。

每個字要寫的欄位：
1. word：清單上的字，照抄。pos：這個字在課文裡的詞性。
2. definition_en：用簡單英文解釋它在課文裡的意思，15 個字以內，不可以用到這個字或它的詞族。
3. meaning_zh：20 字以內的繁體中文意思（只印在老師看的資料裡）。
4. context_sentence：只有「文章裡沒有這個字」時，寫一句用到它的新英文句子；文章裡有的字給空字串。
5. clue_en：從那一句話（課文的句子，或你寫的 context_sentence）逐字抄出幫助猜意思的幾個字，不可以是這個字本身。例如句子「People waste food when they buy more than they need.」，clue_en 可以是「buy more than they need」。
6. choices 和 answer：3 個簡短的英文意思，只有一個是它在這一句裡的意思，answer 和那一個完全相同。選項不可以出現任何要教的字或它的詞族，三個選項長度差不多，錯的選項不可以是另一個字的正確意思。
7. family：0 到 3 個同詞族的常用字（衍生字），附詞性。只列真的存在、高中生看得到的字；不列複數、過去式等字形變化；沒有就給空陣列。
8. form_sentence 和 form_answer：有 family 時，寫一句新的句子，剛好一個 ______，填入這個字或 family 裡的某一個字；句子裡不可以出現這個詞族的任何字，而且只有一個字填得進去。例如 form_sentence「It is very ______ to leave the lights on all night.」，form_answer「wasteful」。沒有 family 就給空字串。
9. collocation：課文裡含有這個字的常用搭配，2 到 6 個字，逐字抄自課文，不改字、不改字序。例如課文寫「We should not waste so much food.」，可以給「waste so much food」。課文裡沒有合適的就給 null，不要自己編。
10. topic_en：造句的主題，15 個字以內，和學生的生活有關，例如「something you waste at home」。
11. model_sentence：一句用到這個字的示範句（只印在教師版）。

其他規則：
- 不抄寫單字，也不出只有中英對照的題目。
- 每個欄位都是一段純文字：不要換行，不要使用 LaTeX 或 Markdown 符號。
- 不詢問、也不使用學生的個人資料。$p$,
$p$年段／學制：{{school_track}}
班級特性：{{class_profile}}
老師的要求與註記：
{{teacher_notes_for_ai}}

課文：
{{passage_numbered}}

這次要寫的字：
{{word_list}}$p$),
('vocab_sheet_extras', 1,
$p$你是「蔓娜計畫」數位備課平台裡協助臺灣高中英文教師做「單字學習單」的助理。老師在固定步驟之外加選了活動，請只寫被選到的活動，用老師給的那些字，全部用英文。學生是以英文為外語的高中生。

- synonyms（同反義）：每個字一筆。similar 最多 2 個意思相近的常用字，opposite 最多 1 個相反的字；沒有合適的就給空陣列，不要硬湊。不可以用任何要教的字或它的詞族。
- sorting（分類）：2 到 4 個有意義的英文類別名稱（依意思或主題，不要只依詞性），每個字剛好放進一類。
- concept_map（概念圖）：一個中心詞和 3 到 5 個分支，每個分支 1 到 3 個字或短語，用到要教的字，讓學生看出字和字、字和課文主題的關係。

每個欄位都是一段純文字，不要使用 Markdown 符號。不抄寫單字，也不出只有中英對照的題目。不詢問、也不使用學生的個人資料。$p$,
$p$年段／學制：{{school_track}}
班級特性：{{class_profile}}
老師的要求與註記：
{{teacher_notes_for_ai}}

老師加選的活動：{{extras}}
要教的字：{{word_list}}

課文：
{{passage_numbered}}$p$),
('word_suggestions', 1,
$p$你是「蔓娜計畫」數位備課平台裡協助臺灣高中英文教師備課的助理。老師要做一份單字學習單，請從候選字裡挑 5 到 8 個這次最值得教的字。候選字是程式依大考中心字表從課文裡找出來的，只能從中挑選。

挑字的條件：
- 要看懂「這一篇」課文需要它，離開這篇也常用得到。
- 適合班級的程度：不挑班上一定早就會的字。
- 不挑人名、地名等專有名詞。
- 優先挑有詞族、或在課文裡有常用搭配的字。

每個字寫一句 reason_zh：30 個字以內的白話繁體中文，說為什麼是這個字（例如「文章的主要問題就圍繞著它，也能接出 wasteful」），不要寫稱讚或空泛的話。不要重複同一個字。不詢問、也不使用學生的個人資料。$p$,
$p$年段／學制：{{school_track}}
班級特性：{{class_profile}}
老師的要求：{{teacher_request}}

課文：
{{passage_numbered}}

候選字：
{{candidates}}$p$);
