-- Manna DLS: #687 — a vocabulary worksheet made from an exam paper teaches the words the paper
-- tests, and 猜意思 asks for the word that gives the meaning away.
--
-- * `word_suggestions` takes the number of words from the teacher instead of a fixed 5 to 8,
--   prefers candidates marked as exam vocabulary answers, and counts English words outside
--   the 30-character limit for reason_zh.
-- * `vocab_sheet_words` drops the copied clue phrase and the multiple-choice options: it first
--   judges whether the sentence itself has a clue, writes a new clued sentence only when it
--   does not, and names one clue word, why it helps, and two other words from the same sentence.
-- * New prompt `exam_word_answers` (scaffold SC-EXAM-ANSWERS) answers the paper's vocabulary
--   questions. It names no teacher or class: the same questions make the same request.

-- ---------------------------------------------------------------- word_suggestions
DO $do$
DECLARE
    latest prompt_versions%ROWTYPE;
    new_system text;
    new_user text;
BEGIN
    SELECT * INTO latest FROM prompt_versions
     WHERE prompt_key = 'word_suggestions'
     ORDER BY version_no DESC LIMIT 1;
    IF strpos(latest.system_text, '請從候選字裡挑 5 到 8 個這次最值得教的字') = 0 THEN
        RAISE EXCEPTION 'word_suggestions version % lacks the fixed word count rule', latest.version_no;
    END IF;
    IF strpos(latest.system_text, '候選字是程式依大考中心字表從課文裡找出來的，只能從中挑選。') = 0 THEN
        RAISE EXCEPTION 'word_suggestions version % lacks the candidate source rule', latest.version_no;
    END IF;
    IF strpos(latest.system_text, '每個字寫一句 reason_zh：30 個字以內的白話繁體中文，說為什麼是這個字') = 0 THEN
        RAISE EXCEPTION 'word_suggestions version % lacks the reason_zh rule', latest.version_no;
    END IF;
    IF strpos(latest.user_template, '候選字：') = 0 THEN
        RAISE EXCEPTION 'word_suggestions version % lacks the candidates line', latest.version_no;
    END IF;

    new_system := replace(latest.system_text, '請從候選字裡挑 5 到 8 個這次最值得教的字', '請從候選字裡剛好挑出老師要的字數，挑這次最值得教的字');
    new_system := replace(new_system, '候選字是程式依大考中心字表從課文裡找出來的，只能從中挑選。', '候選字是程式依大考中心字表從課文裡找出來的，只能從中挑選。標了（詞彙題正解）的候選字優先挑，挑完還不夠才挑其他字。');
    new_system := replace(new_system, '每個字寫一句 reason_zh：30 個字以內的白話繁體中文，說為什麼是這個字', '每個字寫一句 reason_zh：30 個字以內的白話繁體中文（英文字不算），寫完整一句，不要截斷，說為什麼是這個字');
    new_user := replace(latest.user_template, '候選字：', E'要挑的字數：{{count}}\n候選字：');

    INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
    VALUES (
        'word_suggestions',
        latest.version_no + 1,
        new_system,
        new_user,
        '#687：字數由老師決定；詞彙題正解優先；reason_zh 英文字不算、寫完整一句'
    );
END
$do$;

UPDATE scaffolds
   SET professional_task = '從課文裡挑老師要的字數，考卷詞彙題的正解優先，各附一句理由'
 WHERE scaffold_code = 'SC-WORD-SUGGEST' AND version = 1;

-- ---------------------------------------------------------------- vocab_sheet_words
DO $do$
DECLARE
    latest prompt_versions%ROWTYPE;
    new_system text;
BEGIN
    SELECT * INTO latest FROM prompt_versions
     WHERE prompt_key = 'vocab_sheet_words'
     ORDER BY version_no DESC LIMIT 1;
    IF strpos(latest.system_text, '4. context_sentence：只有「文章裡沒有這個字」時，寫一句用到它的新英文句子；文章裡有的字給空字串。') = 0 THEN
        RAISE EXCEPTION 'vocab_sheet_words version % lacks the context_sentence rule', latest.version_no;
    END IF;
    IF strpos(latest.system_text, '5. clue_en：從那一句話（課文的句子，或你寫的 context_sentence）逐字抄出幫助猜意思的幾個字，不可以是這個字本身。例如句子「People waste food when they buy more than they need.」，clue_en 可以是「buy more than they need」。') = 0 THEN
        RAISE EXCEPTION 'vocab_sheet_words version % lacks the clue_en rule', latest.version_no;
    END IF;
    IF strpos(latest.system_text, '6. choices 和 answer：3 個簡短的英文意思，只有一個是它在這一句裡的意思，answer 和那一個完全相同。選項不可以出現任何要教的字或它的詞族，三個選項長度差不多，錯的選項不可以是另一個字的正確意思。') = 0 THEN
        RAISE EXCEPTION 'vocab_sheet_words version % lacks the choices rule', latest.version_no;
    END IF;
    IF strpos(latest.system_text, '7. family：') = 0 THEN
        RAISE EXCEPTION 'vocab_sheet_words version % lacks the family field', latest.version_no;
    END IF;
    IF strpos(latest.system_text, '8. form_sentence 和 form_answer：') = 0 THEN
        RAISE EXCEPTION 'vocab_sheet_words version % lacks the form_sentence field', latest.version_no;
    END IF;
    IF strpos(latest.system_text, '9. collocation：') = 0 THEN
        RAISE EXCEPTION 'vocab_sheet_words version % lacks the collocation field', latest.version_no;
    END IF;
    IF strpos(latest.system_text, '10. topic_en：') = 0 THEN
        RAISE EXCEPTION 'vocab_sheet_words version % lacks the topic_en field', latest.version_no;
    END IF;
    IF strpos(latest.system_text, '11. model_sentence：') = 0 THEN
        RAISE EXCEPTION 'vocab_sheet_words version % lacks the model_sentence field', latest.version_no;
    END IF;
    IF strpos(latest.system_text, '- 不抄寫單字，也不出只有中英對照的題目。') = 0 THEN
        RAISE EXCEPTION 'vocab_sheet_words version % lacks the no-copy rule', latest.version_no;
    END IF;

    new_system := replace(latest.system_text, '4. context_sentence：只有「文章裡沒有這個字」時，寫一句用到它的新英文句子；文章裡有的字給空字串。', '4. context_sentence：先看課文裡用到這個字的那一句；文章裡沒有這個字時，視為沒有線索。如果那一句本身有線索（見第 5 欄），給空字串；如果沒有線索，寫一句新的完整英文句子，12 到 25 個字，用到這個字，而且句子裡有清楚的線索可以猜出意思。不要抄考題的選項，也不要寫半句話。');
    new_system := replace(new_system, '5. clue_en：從那一句話（課文的句子，或你寫的 context_sentence）逐字抄出幫助猜意思的幾個字，不可以是這個字本身。例如句子「People waste food when they buy more than they need.」，clue_en 可以是「buy more than they need」。', '5. sentence_has_clue：true 或 false，課文裡用到這個字的那一句本身有沒有線索可以猜出意思。對比（but、however）、原因或結果、解釋、舉例，都算有線索；句子只是用到這個字、看不出意思，就算沒有。文章裡沒有這個字時，給 false。');
    new_system := replace(new_system, '6. choices 和 answer：3 個簡短的英文意思，只有一個是它在這一句裡的意思，answer 和那一個完全相同。選項不可以出現任何要教的字或它的詞族，三個選項長度差不多，錯的選項不可以是另一個字的正確意思。', E'6. clue_word：從實際用到的那一句（課文的句子，或你寫的 context_sentence）逐字抄出一個最能幫忙猜意思的實詞，只寫一個字。不要抄這個字本身、它的詞族、其他要教的字，也不要抄虛詞（the、but、now、she 等）。\n7. clue_why_en：給老師看的一句簡短英文，20 個字以內，說明 clue_word 為什麼能幫忙猜意思。例如「"Shares" shows he gives food to others instead of keeping it.」。\n8. other_words：從同一句再逐字抄出兩個其他的實詞，每個只寫一個字，意思上沒有 clue_word 那麼直接幫忙猜出這個字的意義。\n例如要教的字是 frugal，課文裡沒有用到它時，可以寫：sentence_has_clue 給 false；context_sentence 給「Although she earns a good salary, she is frugal and saves most of her pay for a house.」；clue_word 給「saves」；clue_why_en 給「Saves shows that she keeps money instead of spending it.」；other_words 給「salary」和「house」。');
    new_system := replace(new_system, '7. family：', '9. family：');
    new_system := replace(new_system, '8. form_sentence 和 form_answer：', '10. form_sentence 和 form_answer：');
    new_system := replace(new_system, '9. collocation：', '11. collocation：');
    new_system := replace(new_system, '10. topic_en：', '12. topic_en：');
    new_system := replace(new_system, '11. model_sentence：', '13. model_sentence：');
    new_system := replace(new_system, '- 不抄寫單字，也不出只有中英對照的題目。', '- 不抄寫單字，也不出只有中英對照的題目。不要抄考題的選項，也不要寫半句話；每個句子都要完整。');

    INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
    VALUES (
        'vocab_sheet_words',
        latest.version_no + 1,
        new_system,
        latest.user_template,
        '#687：以線索改寫猜意思題；沒有線索時寫 context_sentence；clue_word、clue_why_en、other_words 取代 clue_en 與 choices'
    );
END
$do$;

-- ---------------------------------------------------------------- exam_word_answers
INSERT INTO scaffolds (scaffold_code, version, name, category, process_stage, professional_task,
                       support_form, support_provider, use_level, adaptation_rule, evidence) VALUES
('SC-EXAM-ANSWERS', 1, '考卷詞彙題：逐題作答', 'content_design_support',
 '備課（考卷詞彙題作答）',
 '讀考卷的詞彙選擇題，每題選一個意思、文法和搭配都合適的選項',
 'Manna 一次處理老師給的全部詞彙題，只回 index 和 answer，不寫解釋；程式依 index 對回原題，題數不對就重做',
 'AI', 'individual',
 '教師核對答案後再用，答案只供備課參考',
 'ai_interactions（module = exam_word_answers）');

INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template) VALUES
('exam_word_answers', 1,
$p$你是「蔓娜計畫」數位備課平台裡協助臺灣高中英文教師備課的助理。老師給了考卷上的詞彙選擇題，請逐題作答。

規則：
- 讀每一題的題幹，選一個意思、文法和搭配都合適的選項。
- 每題剛好回一筆：index 是題目清單裡的編號，answer 是選項的字母。
- 每題都要有，剛好一次，不要漏題，也不要重複。
- 不要寫解釋，只回 index 和 answer。不詢問、也不使用學生的個人資料。$p$,
$p$詞彙題：
{{questions}}$p$);
