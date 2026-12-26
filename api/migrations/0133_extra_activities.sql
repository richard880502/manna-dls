-- Manna DLS: #687 — the extra activities (加選活動) of the 單字學習單.
--
-- * What was called 概念圖 is a mind map: 心智圖. Settings and sheets saved as `concept_map` are
--   read as the mind map; nothing stored is rewritten.
-- * The new 概念圖 joins pairs of words with a linking phrase.
-- * Sorting has clear group names, a reason for each word and any other group it fits.
-- * Words without a common topic get neither map.

DO $do$
DECLARE
    latest prompt_versions%ROWTYPE;
    old_sorting CONSTANT text := '- sorting（分類）：2 到 4 個有意義的英文類別名稱（依意思或主題，不要只依詞性），每個字剛好放進一類。';
    old_map CONSTANT text := '- concept_map（概念圖）：一個中心詞和 3 到 5 個分支，每個分支 1 到 3 個字或短語，用到要教的字，讓學生看出字和字、字和課文主題的關係。';
BEGIN
    SELECT * INTO latest FROM prompt_versions
     WHERE prompt_key = 'vocab_sheet_extras'
     ORDER BY version_no DESC LIMIT 1;
    IF strpos(latest.system_text, old_sorting) = 0 OR strpos(latest.system_text, old_map) = 0 THEN
        RAISE EXCEPTION 'vocab_sheet_extras version % lacks the rules of sorting or the map', latest.version_no;
    END IF;
    INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
    VALUES (
        'vocab_sheet_extras',
        latest.version_no + 1,
        replace(replace(latest.system_text, old_sorting,
            '- sorting（分類）：groups 是 2 到 4 個英文類別名稱；words 每個字剛好一筆，寫 word、group（照抄其中一個類別）、reason、other_group。
  - 類別名稱依意思或主題，讓學生一看就知道哪些字放得進去，例如「Ways to save money」「Health problems」。不要用 Things、Other、Words、Ideas 這種說不出內容的名稱，也不要用詞性（Nouns、Actions）。
  - 每個字只屬於一類，每一類至少一個字。
  - reason：12 個英文字以內，說這個字為什麼在這一類。
  - other_group：真的有另一類也說得通才寫那一類的名稱，否則給 null。大部分的字應該是 null；有很多字兩類都說得通，就換一組分得清楚的類別。'),
            old_map,
            '- shares_topic 和 topic（加選了心智圖或概念圖才寫）：先看這些字有沒有自然的共同主題。有的話 shares_topic 給 true，topic 用 8 個英文字以內寫出主題。這些字來自不相關的句子、沒有共同主題時，shares_topic 給 false，topic 給空字串，branches 和 relations 給空陣列；不要用 Life、English 這種太大的主題硬湊。
- mind_map（心智圖）：整理同一個主題的字。中心詞就是 topic；3 到 5 個分支（branches），每個分支 1 到 3 個字或短語，用到要教的字，讓學生看出每個字在這個主題裡的位置。
- concept_map（概念圖）：說明字和字之間的關係。3 到 6 條關係（relations），每條是 from、link、to，連起來是一句正確的英文短句，12 個字以內。例如 from「retirement」、link「needs」、to「financial planning」。
  - from 或 to 有一邊就是一個要教的字（可以變字形，前面可以有冠詞），另一邊是另一個字或簡短的想法。from 最多 4 個字，to 最多 6 個字，一個框裡最多一個要教的字。
  - link 是 1 到 3 個字的連接詞，例如 causes、leads to、needs、is part of、is an example of、helps、depends on；要和 from 的單複數一致，不可以用要教的字。
  - 同樣兩個字只寫一條關係；同一個字可以是好幾條關係的 from。'),
        latest.user_template,
        '#687：概念圖改名心智圖；新的概念圖寫字和字的關係；分類的類別要清楚；沒有共同主題就不做圖'
    );
END
$do$;

INSERT INTO scaffolds (scaffold_code, version, name, category, process_stage,
                       professional_task, support_form, support_provider, use_level, adaptation_rule, evidence) VALUES
('SC-VOCAB-EXTRAS', 2, '單字學習單：加選活動', 'content_design_support',
 '學習單產生器（單字學習單）；學習單做好後也可以再加',
 '依老師加選的活動寫同反義字、分類、心智圖或概念圖',
 '一次呼叫處理全部的字；程式檢查每個字都分到一類、類別名稱說得出內容、關係的句子夠短而且用到要教的字；字沒有共同主題時不做圖並告訴老師',
 'AI', 'individual',
 '教師決定加哪些活動，可以修改、重新產生或刪除任何一區',
 'ai_interactions（module = vocab_sheet_extras）、worksheet_versions');
