-- Manna DLS: #687 — 「Words That Go Together」 of the 單字學習單.
--
-- * A phrase copied from the material also comes in the form a student can use again:
--   「devoted herself to」 → 「devote oneself to」. The program checks that no word is added.
-- * Words without a phrase in the material get one the bundled corpora have; no prompt asks for it.
-- * The step matches words with phrases instead of asking for sentences. One call looks for gaps
--   more than one word could fill; those are not matched.

DO $do$
DECLARE
    latest prompt_versions%ROWTYPE;
    old_rule CONSTANT text := '11. collocation：課文裡含有這個字的常用搭配，2 到 6 個字，逐字抄自課文，不改字、不改字序。例如課文寫「We should not waste so much food.」，可以給「waste so much food」。課文裡沒有合適的就給 null，不要自己編。';
BEGIN
    SELECT * INTO latest FROM prompt_versions
     WHERE prompt_key = 'vocab_sheet_words'
     ORDER BY version_no DESC LIMIT 1;
    IF strpos(latest.system_text, old_rule) = 0 THEN
        RAISE EXCEPTION 'vocab_sheet_words version % lacks the rule of collocation', latest.version_no;
    END IF;
    INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
    VALUES (
        'vocab_sheet_words',
        latest.version_no + 1,
        replace(latest.system_text, old_rule,
            '11. collocation 和 collocation_form：
  - collocation：課文裡含有這個字的常用搭配，2 到 6 個字，逐字抄自課文，不改字、不改字序。這個字旁邊要有一起記才有用的實詞或介系詞；只有冠詞或人（the umbrella、trust him）不算。課文裡沒有合適的就兩個都給 null，不要自己編。
  - collocation_form：同一個搭配，改成學生以後能重複使用的形式。動詞用原形，不重要的字拿掉，人換成 oneself、one''s、someone 或 something。只能拿掉字，不能加字，也不改字序。例如「devoted herself to」改成「devote oneself to」，「an amateur wedding singer」改成「an amateur singer」，「wasting so much food」改成「waste food」。'),
        latest.user_template,
        '#687：搭配詞多一個學生能重複使用的形式'
    );
END
$do$;

INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template) VALUES
('vocab_sheet_phrase_check', 1,
$p$你是臺灣高中的英文老師，正在檢查「單字和片語配對」的題目。每一組有幾個字，和幾個挖空的英文片語。學生要把字填進空格，每個空格只能有一個合理的答案。

對每一個空格，把同一組的每個字都放進去唸一次，找出**所有**填進去之後是正確、自然的英文片語的字。
- 一個空格可能有好幾個字都說得通，全部寫出來，不要只寫最好的那一個。例如「______ one's time」，waste 和 spend 都要寫。
- 文法不合，或母語者不會這樣說的，不要寫。
- 字照抄，不改字形。片語裡的 oneself、one's、someone、something 代表任何人或東西。

gaps 每個編號剛好一筆：number 是空格的編號，words 是填得進去的字。$p$,
$p${{gap_list}}$p$);

INSERT INTO scaffolds (scaffold_code, version, name, category, process_stage,
                       professional_task, support_form, support_provider, use_level, adaptation_rule, evidence) VALUES
('SC-VOCAB-PHRASES', 1, '單字學習單：片語配對', 'content_design_support',
 '學習單產生器（單字學習單）',
 '為每個字找一個常用片語和例句，並找出不只一個字能填的空格',
 '片語先取自教材；教材沒有的，由程式從收錄的真實語料裡數出最常見的，附例句和出處，不由 AI 編寫；一次呼叫檢查所有空格，能填兩個字以上的不拿來配對並告訴老師',
 'AI', 'individual',
 '教師可以增加、修改或刪除片語和配對，也可以重新產生這一區',
 'ai_interactions（module = vocab_sheet_phrase_check）、worksheet_versions');
