-- Manna DLS: the share frames take turns through the PI's five frames, opinion questions give
-- both sides, no step repeats from one block to the next, and open questions carry their text
-- evidence for the teacher (issues #543 and #544).
--
-- The PI's rules (issue #543): every question keeps its oral-sharing frame; a worksheet never
-- repeats one; each frame has an opening, the answer, a reason or the text's evidence, and a
-- thank-you; the five frames take turns in order and no two end with the same thank-you. Issue
-- #544: the same step never appears in two blocks in a row; an opinion question's frame gives
-- both "I think … because …" and "I don't think … because …"; the teacher version gives an open
-- question the sentence of the text that supports it.
--
-- The code makes sure of the frames and steps after generation (`frames::rotate_share_frames`,
-- `assemble::drop_repeated_steps`); the scaffolds step is told which frame each question takes
-- (`share_frame_plan`). Each new version is the current latest text with one section appended.

-- ---------------------------------------------------------------- worksheet_scaffolds
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$

【口頭分享句型：五個句型輪流】（這一段取代前面關於 item_frames 開頭和結尾每題變化的規則；哪些題目要有句型框架的規則不變）
- 每一題的 frame_en 都用下面五個句型之一。區塊內容最後列有「口頭分享句型的輪流順序」時，每一題用它指定的句型；沒有列出時，同一區相鄰兩題不要用同一個句型。
  - 句型 1：Hello, everyone. My answer is ___ because ___. Thank you.
  - 句型 2：I'd like to share my answer. I think ___. The story says ___. Thanks for listening.
  - 句型 3：My idea is ___. One reason is ___. Thank you for listening.
  - 句型 4：I chose ___. In the text, ___, so ___. That's all. Thank you.
  - 句型 5：Let me tell you what I found. ___, because ___. Thanks, everyone.
- 每個句型有四個部分：開頭、答案、理由或課文證據、感謝。開頭（句型 1 到 5 依序是 Hello, everyone.／I'd like to share my answer.／My idea is／I chose／Let me tell you what I found.）和最後的感謝（依序是 Thank you.／Thanks for listening.／Thank you for listening.／That's all. Thank you.／Thanks, everyone.）一字不改；中間的答案和理由可以貼著這一題改寫，至少留一個 ___，例如句型 1 用在列舉題："Hello, everyone. The three risks are ___, ___, and ___ because ___. Thank you."。平台會核對，開頭或感謝不同的會換回原本的句型。
- 問看法、立場或選擇的題目（例如 Do you agree …? Which is better …? Should …?），答案部分同時給正反兩種說法，用 " / " 隔開，例如 "Hello, everyone. I think ___ because ___. / I don't think ___ because ___. Thank you."。
- 暖身（warm_up）的 item_frames 仍給空陣列。

【分步指示：相鄰兩區不重複】
- 程序鷹架的 steps_en 要貼著這一區的任務寫。前一區已經寫過的步驟，下一區不要再寫一次（例如 Circle "At first" and "By the end of the night" in the story. 不要連續好幾區都出現）；需要時換成這一區自己的做法。平台會把和前一區相同的步驟拿掉。
$p$,
       v.user_template,
       '#543 #544：五個分享句型輪流、看法題正反兩種、相鄰區步驟不重複'
  FROM prompt_versions v
 WHERE v.prompt_key = 'worksheet_scaffolds'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);

-- ---------------------------------------------------------------- worksheet_block_revise
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$

【口頭分享句型：五個句型】（這一段取代前面關於句型框架開頭和結尾每題變化的規則；哪些題目要有句型框架的規則不變）
- 新增或改寫題目的 frame 都用下面五個句型之一，同一區相鄰兩題不要用同一個句型：
  - 句型 1：Hello, everyone. My answer is ___ because ___. Thank you.
  - 句型 2：I'd like to share my answer. I think ___. The story says ___. Thanks for listening.
  - 句型 3：My idea is ___. One reason is ___. Thank you for listening.
  - 句型 4：I chose ___. In the text, ___, so ___. That's all. Thank you.
  - 句型 5：Let me tell you what I found. ___, because ___. Thanks, everyone.
- 開頭和最後的感謝一字不改；中間的答案和理由可以貼著這一題改寫，至少留一個 ___。
- 問看法、立場或選擇的題目，答案部分同時給正反兩種說法，用 " / " 隔開，例如 "My idea is ___. One reason is ___. / I don't think ___ because ___. Thank you for listening."。
- 分步指示要貼著這一區的任務寫，不要照抄其他區的步驟。
$p$,
       v.user_template,
       '#543 #544：五個分享句型、看法題正反兩種、步驟貼著這一區'
  FROM prompt_versions v
 WHERE v.prompt_key = 'worksheet_block_revise'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);

-- ---------------------------------------------------------------- worksheet_tasks
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$

【開放題的課文依據】（這一段取代前面「開放式、創造類或個人經驗題的 evidence 填 null」的規則）
- 開放式題目（說看法、推論、評論、比較）只要課文中有能支持答案的句子，evidence 也要附上最關鍵的一句，一樣從教材逐字複製，不可改寫。教師版會把它印在題目下方，方便老師帶討論。
- 只有完全靠學生個人經驗或創作、課文裡找不到支持的題目，evidence 才填 null。
$p$,
       v.user_template,
       '#544：開放題也附上課文中支持的一句（教師版印出）'
  FROM prompt_versions v
 WHERE v.prompt_key = 'worksheet_tasks'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);

-- ---------------------------------------------------------------- worksheet_bloom_level
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$

【看法題與作答步驟】
- 問看法、立場或選擇的題目，hint 同時給正反兩種句首，例如 "I think … because … / I don't think … because …"。
- steps 要貼著這一個層次的任務寫，不要照抄其他層次的步驟（例如每一區都寫一樣的 "Read the question."）。平台會把和前一區相同的步驟拿掉。
$p$,
       v.user_template,
       '#544：看法題的提示給正反兩種句首；步驟不照抄其他層次'
  FROM prompt_versions v
 WHERE v.prompt_key = 'worksheet_bloom_level'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);

-- ---------------------------------------------------------------- worksheet_tiered_level
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$

【看法題與作答步驟】
- 問看法、立場或選擇的題目，support_kind 是 sentence_frame 或 sentence_starter 時，support 同時給正反兩種，各一個陣列元素，例如 "I think ___ because ___." 和 "I don't think ___ because ___."。
- steps 要貼著這一個層次的任務寫，不要照抄其他層次的步驟（例如每一區都寫一樣的 "Read the question."）。平台會把和前一區相同的步驟拿掉。
$p$,
       v.user_template,
       '#544：看法題的句型給正反兩種；步驟不照抄其他層次'
  FROM prompt_versions v
 WHERE v.prompt_key = 'worksheet_tiered_level'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);
