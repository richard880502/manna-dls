-- Manna DLS: #690 — 句型學習單: the rule in full sentences, and a wrong sentence made from an
-- example.
--
-- * `pattern_rule` writes form, meaning and function as full sentences; `function` begins with
--   「We use this pattern」 and does not repeat `meaning`.
-- * `pattern_sheet` writes the contrast as one of the examples with only the key part of the
--   pattern taken out (new field `contrast_from`), and one guiding question asks what is missing.

DO $do$
DECLARE
    latest prompt_versions%ROWTYPE;
    new_text text;
    old_rule CONSTANT text := '全部用學生看得懂的簡單英文，每一欄 200 個字元以內。

1. form：句型的形式（字怎麼排、各位置放什麼）。
2. meaning：它表達什麼意思。
3. function：什麼時候用它，寫成接在「I can use this pattern to」後面的動詞片語，例如「say what happens because something is very big or strong」。';
    old_contrast CONSTANT text := '3. contrast 和 contrast_point：一句很像例句但「沒有」用這個句型、意思因此不同的句子，以及用簡單英文說明差在哪裡、為什麼。';
    old_questions CONSTANT text := '最後看字放在句子哪裡。問題裡不可以寫出句型';
BEGIN
    SELECT * INTO latest FROM prompt_versions
     WHERE prompt_key = 'pattern_rule'
     ORDER BY version_no DESC LIMIT 1;
    IF strpos(latest.system_text, old_rule) = 0 THEN
        RAISE EXCEPTION 'pattern_rule version % lacks the rule''s fields', latest.version_no;
    END IF;
    INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
    VALUES (
        'pattern_rule',
        latest.version_no + 1,
        replace(latest.system_text, old_rule,
            '全部用學生看得懂的簡單英文。form、meaning、function 每一欄都寫一句或兩句完整的英文句子：開頭大寫，句尾有句號，200 個字元以內。

1. form：句型的形式：字怎麼排、各位置放什麼。例如「Put "so" before an adjective, then add "that" and a full sentence.」。
2. meaning：這個句型表達什麼意思。例如「One thing is so strong that another thing happens.」。
3. function：人們在什麼時候、為了說什麼而用它。用「We use this pattern to …」或「We use this pattern when …」開頭，例如「We use this pattern to explain what happens because something is very big or strong.」。
meaning 和 function 不可以說同一件事：meaning 說句子的意思，function 說什麼時候用。'),
        latest.user_template,
        '#690：形式、意思、用法都寫成完整的句子'
    );

    SELECT * INTO latest FROM prompt_versions
     WHERE prompt_key = 'pattern_sheet'
     ORDER BY version_no DESC LIMIT 1;
    IF strpos(latest.system_text, old_contrast) = 0 OR strpos(latest.system_text, old_questions) = 0 THEN
        RAISE EXCEPTION 'pattern_sheet version % lacks the contrast or the questions', latest.version_no;
    END IF;
    new_text := replace(latest.system_text, old_contrast,
        '3. contrast_from、contrast 和 contrast_point：一句錯的句子，讓學生看出少了什麼。
   - contrast_from：選一句例句逐字抄。先選老師貼的課本例句或 examples 裡課文的句子；都沒有，才選自己寫的第一句。
   - contrast：把 contrast_from 拿掉句型的關鍵部分（1 到 5 個字，有固定字時至少拿掉一個固定字；固定字不只一個時，至少留下一個）。其他的字照抄：不加字、不改字、不換順序。拿掉以後一定要明顯不對或不合邏輯，不可以變成另一句正確的句子（例如 so … that 只拿掉 that，句子還是對的，就要改拿掉 so）。例如 contrast_from 是「The price of this phone is similar to that of a bike.」，contrast 是「The price of this phone is similar to a bike.」。
   - contrast_point：一句或兩句簡短的英文，一共 25 個字以內，說哪裡不對、怎麼改。例如「This sentence compares a price with a bike. Compare a price with a price.」。學生看不到「例句」「對照句」這些名稱，不要寫 the example 或 the contrast。');
    new_text := replace(new_text, old_questions,
        '最後看字放在句子哪裡。其中一題問最後一句（就是 contrast）少了什麼，例如「What is missing in the last sentence?」，答案寫出少了哪些字。問題裡不可以寫出句型');
    INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
    VALUES (
        'pattern_sheet',
        latest.version_no + 1,
        new_text,
        latest.user_template,
        '#690：對照句是拿掉關鍵部分的錯句'
    );
END
$do$;
