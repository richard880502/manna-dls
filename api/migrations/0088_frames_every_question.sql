-- Manna DLS: every question gets a sentence frame to share aloud, and hints give clues only
-- (issue #272).
--
-- Feedback on a generated worksheet: the frame was written into the question's 提示 ("Use the
-- frame: The three risks are ___, ___, and ___.") and the 句型框架 was empty. Every question is
-- shared on stage, so:
--  1. A hint only gives clues (where to look, what to notice), never a frame.
--  2. Every question, whatever its format, gets a frame: an opening, the answer pattern for that
--     question, and a closing, which the student can read out as it stands.
--  3. The opening and closing change from question to question (not Hello / Thank you every
--     time), in words people really say when they share, at the students' level.
--
-- The checks follow (`checks::evaluate_scaffolds`): a hint with a blank or a 「Use the frame」
-- goes back to the model, so does a question left without a frame (when frames are wanted),
-- and so do frames that nearly all open or close alike. Frames are no longer limited to
-- 簡答題 and 段落寫作 anywhere (generation, block revision, the 備課對話 tool).
--
-- Each new version is the current latest text with one section appended, which replaces the
-- earlier rules on frames and hints (the version number is the next free one).

-- ---------------------------------------------------------------- worksheet_scaffolds
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$

【每一題都要上台分享：句型框架與提示】（這一段取代前面關於 item_frames、item_hints 的規則）
- 句型框架（item_frames）：教師勾選的鷹架種類有句型框架、或沒有勾選任何種類時，區塊裡的每一題都要各給一個，不論題型（簡答題、段落寫作、選擇題、是非題、配對題、填空題、表格整理、圖像組織都要）。item_no 是這一題在區塊裡的題號。
- frame_en 是學生拿著就能上台唸的一小段話：開頭＋這一題的作答句型＋結尾。
  - 作答句型要貼著這一題的內容和題型，用 ___ 留空（至少一個），例如 "The three risks are ___, ___, and ___."、選擇題 "I chose ___ because ___."、是非題 "I think the sentence is ___ because ___."。
  - 開頭和結尾每一題都要換一種，不要每一題都是 Hello, everyone. 和 Thank you.。只用上台分享時真的會說的自然說法，符合學生的程度。例如：
    - "Hi, everyone. The three risks are ___, ___, and ___. Thanks for listening."
    - "Good morning, everyone. I think investors felt ___ because ___. That's all from me."
    - "Let me share my answer. The main reason is ___. Any questions?"
    - "Here's what we found: ___ and ___. Thank you."
  - 不可寫出參考答案，不可寫步驟或指示，只用英文。
- 提示（item_hints）只放線索：去哪裡找、注意什麼，例如 "Look at paragraph 4. Find the words risk, concern, or challenge."。提示裡不可以有 ___ 空格，不可以寫「Use the frame: …」或任何要學生照著填的句型（句型一律放在 item_frames）；不可編號、不可是另一道題目、不可給答案。
- 提示可以縮小範圍（在哪一段）或提醒策略，推理要留給學生：不可直接指出答案在哪個字的前後（例如 "Read the word immediately before professor."），不可透露答案有幾個字（例如 "a two-word phrase"）或詞性（例如 "Check the adjective that describes ability."），也不可寫出答案裡的字。
- 想幫程度較弱的學生確認某個概念時，寫成那一題的提示（例如自我檢查："Check yourself: is the percentage you chose more than half? Look again at paragraphs 1–2."），不要另外出一題。
- 教師勾選了鷹架種類、但沒有勾句型框架時，item_frames 給空陣列；教師勾選了鷹架種類、但沒有勾引導問題時，item_hints 給空陣列。教師沒有勾任何鷹架種類時，每一題都給句型框架和提示。
- 暖身（warm_up）的 item_frames 與 item_hints 給空陣列。$p$,
       v.user_template,
       'issue #272：每一題都有句型框架（開頭結尾每題變化），提示只放線索'
  FROM prompt_versions v
 WHERE v.prompt_key = 'worksheet_scaffolds'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);

-- ---------------------------------------------------------------- worksheet_block_revise
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$

【每一題都要上台分享：逐題的句型框架】（這一段取代前面「選擇題、是非題、配對題等不需要句型框架」的規則，frame 欄位的用法不變）
- 任何題型都可以有句型框架。這一區原本就有句型框架、或教師要求加句型框架時，新增的題目和改過的題目都替那一題寫一個：開頭＋這一題的作答句型（用 ___ 留空，至少一個）＋結尾，學生拿著就能上台唸。這一區原本沒有句型框架、教師也沒有要求時，不要加句型框架。
- 開頭和結尾每一題都要換一種，不要每一題都是 Hello, everyone. 和 Thank you.。只用上台分享時真的會說的自然說法，符合學生的程度，例如 "Hi, everyone. The three risks are ___, ___, and ___. Thanks for listening."、"Let me share my answer. The main reason is ___. Any questions?"、"Here's what we found: ___ and ___. Thank you."。
- 不可寫出參考答案，只用英文。$p$,
       v.user_template,
       'issue #272：任何題型都可以有句型框架；原本沒有、教師也沒要求時不加'
  FROM prompt_versions v
 WHERE v.prompt_key = 'worksheet_block_revise'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);

UPDATE scaffolds
   SET support_form = support_form || '；每一題都要上台分享：每一題（不論題型）各有一個句型框架（開頭＋這一題的作答句型＋結尾，開頭結尾每題變化），提示只放線索（去哪裡找、注意什麼），不寫句型'
 WHERE scaffold_code IN ('SC-WS-SCAFFOLDS') AND version = 1;
