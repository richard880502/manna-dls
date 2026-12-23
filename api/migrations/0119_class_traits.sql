-- Manna DLS: #635 — 班級特性 is where the students start, not a reason to ask less of them.
--
-- * A worksheet generation for a class with a profile first asks `worksheet_class_design` how
--   the steps, the groups and the sharing should run, and why (one sentence for the teacher).
-- * `prep_activity` gets the principle in place of 「活動要配合班級特性」, ends with students
--   sharing aloud and writes `design_reason`.
-- The worksheet prompts themselves are unchanged: the principle reaches them inside
-- `{{class_profile}}` (`class_start::for_prompt`).

INSERT INTO scaffolds (scaffold_code, version, name, category, process_stage, professional_task,
                       support_form, support_provider, use_level, adaptation_rule, evidence) VALUES
('SC-WS-CLASS', 1, '學習單：依班級特性安排作答步驟', 'content_design_support',
 '學習單產生器（班級有寫班級特性時）',
 '依班級特性（學生的起點）安排作答步驟、分組與口頭分享，目標與思考層次不降低',
 'Manna 在產生前呼叫一次，寫出作答步驟、分組、分享方式與給老師的一句設計理由；拿掉口說的安排會退回重做一次，仍不行就照一般班級產生',
 'AI', 'individual',
 '老師在班級頁修改班級特性後重新產生；設計理由只出現在教師版',
 'ai_interactions（module = worksheet_class_design）、worksheet_versions 的 content.class_design');

INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note) VALUES
('worksheet_class_design', 1,
$p$你是「蔓娜計畫」數位備課平台裡協助臺灣高中英文教師備課的助手。老師寫了這個班的班級特性。請在出題之前，決定這份學習單在這個班要怎麼進行。

規則：
1. 班級特性是學生的起點。依起點安排支持，幫學生往語言目標前進：可以調整步驟、分組和語言支持；不可以降低目標、減少思考，或拿掉聽、說、讀、寫任何一項練習。
2. 每個學生最後都要開口分享。不可以改成手勢、無聲投票或免發表。
3. 只根據老師寫的特性，不猜測老師沒寫的事。
4. 四個欄位都用繁體中文（要學生用的英文字詞或句型照寫英文）：
   - steps_zh（160 字內）：作答步驟怎麼走，從學生做得到的地方開始。
   - grouping_zh（120 字內）：怎麼分組、誰做什麼。
   - share_zh（120 字內）：怎麼口頭分享。
   - reason_zh（80 字內，只寫一句）：給老師看，說出是哪個特性、怎麼安排、語言目標是什麼。例如「這個班不愛開口，所以先寫再說，目標是能用 because 說出理由。」
5. 每個欄位都是一段純文字：不要換行，不要使用 Markdown 符號。不要寫出任何人名或學生個人資料。$p$,
$p$班級特性：{{class_profile}}
學習目標：
{{objectives}}
要做的是：{{output_kind}}$p$,
 '#635：依班級特性安排作答步驟、分組與分享');

DO $do$
DECLARE
    latest prompt_versions%ROWTYPE;
    old_rule CONSTANT text := '活動要配合班級特性；沒有提供班級特性時，以一般高中班級設計。';
BEGIN
    SELECT * INTO latest FROM prompt_versions
     WHERE prompt_key = 'prep_activity'
     ORDER BY version_no DESC LIMIT 1;
    IF strpos(latest.system_text, old_rule) = 0 THEN
        RAISE EXCEPTION 'prep_activity version % lacks the class profile rule', latest.version_no;
    END IF;
    INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
    VALUES (
        'prep_activity',
        latest.version_no + 1,
        replace(latest.system_text, old_rule,
            '班級特性是學生的起點：從起點安排步驟、分組和語言支持，幫學生往語言目標前進。可以調整步驟、分組和語言支持；不可以降低目標、減少思考，或拿掉聽、說、讀、寫任何一項練習。例如不愛開口的班，讓學生自己想、寫下來、用句型念給夥伴聽、兩人向另一組分享、再向全班分享，不要改用手勢或免發表；很吵的班，分配角色、限定時間、每人用到目標句型、最後寫下結論，不要全部改成安靜寫作；程度落差大的班，問同一件事，調整用字、怎麼開始、怎麼分享，不要給程度弱的學生簡單的題目。沒有提供班級特性時，以一般高中班級設計，不要自行猜測。
   最後的步驟一定要讓學生口頭分享（skills 有「說」）。
   design_reason：有班級特性時，用一句繁體中文（80 字內）寫給老師：是哪個特性、怎麼安排、語言目標是什麼（例如「這個班不愛開口，所以先寫再說，目標是能用 because 說出理由。」）；沒有班級特性時給空字串。'),
        latest.user_template,
        '#635：班級特性是起點；最後口頭分享；寫 design_reason'
    );
END
$do$;
