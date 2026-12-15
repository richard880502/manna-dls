-- Manna DLS: #584 — tell the model that a step or hint may only ask students to do what
-- the block's questions actually ask, and may only use details those questions contain.
-- Two worksheets showed the two ways this breaks: an eclipse worksheet whose steps asked
-- students to join the two eclipses with `whereas` although the block's question never
-- asked for a comparison, and a rooftop-garden worksheet whose warm-up steps asked for the
-- names of the birds even though the warm-up questions never mention birds. The generator
-- already checks both rules after each model call: `steps_match_questions` drops a step or
-- hint that asks for a comparison the questions do not ask for and asks the model once to
-- rewrite it, and `steps_grounded` asks once for a step built on a detail its questions
-- lack and, when the rewrite still misses, keeps the step and lists it in the scaffold's
-- `review` so the editor asks the teacher to confirm it. These prompts state the rule up
-- front so the model does not need the repair round.

-- ---------------------------------------------------------------- worksheet_bloom_level
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$

【作答步驟要對應這一區的題目】
- steps 只寫學生做這一區題目真的要做的事。題目沒有要求比較時，不要寫比較的步驟或提示（例如不要要學生用 whereas、unlike、on the other hand 把兩件事接起來，也不要寫 compare、contrast、find the differences）；題目本身要求比較時才可以。
- steps 只用這一區題目、答案和原文依據裡有的細節，不要加入題目沒有問的人物、事物或細節（例如題目問屋頂花園種什麼，步驟就不要要學生找鳥的名字）。
- 平台會核對：要學生比較但題目沒有要求的步驟或提示會被拿掉並請你重寫；用到題目裡沒有的細節的步驟會請你重寫，仍然對不上的會標給老師確認。
$p$,
       v.user_template,
       '#584：步驟和提示只做這一區題目要求的事、只用題目裡的細節'
  FROM prompt_versions v
 WHERE v.prompt_key = 'worksheet_bloom_level'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);

-- ---------------------------------------------------------------- worksheet_tiered_level
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$

【作答步驟要對應這一區的題目】
- steps 只寫學生做這一區題目真的要做的事。題目沒有要求比較時，不要寫比較的步驟或提示（例如不要要學生用 whereas、unlike、on the other hand 把兩件事接起來，也不要寫 compare、contrast、find the differences）；題目本身要求比較時才可以。
- steps 只用這一區題目、答案和原文依據裡有的細節，不要加入題目沒有問的人物、事物或細節（例如題目問屋頂花園種什麼，步驟就不要要學生找鳥的名字）。
- 平台會核對：要學生比較但題目沒有要求的步驟或提示會被拿掉並請你重寫；用到題目裡沒有的細節的步驟會請你重寫，仍然對不上的會標給老師確認。
$p$,
       v.user_template,
       '#584：步驟和提示只做這一區題目要求的事、只用題目裡的細節'
  FROM prompt_versions v
 WHERE v.prompt_key = 'worksheet_tiered_level'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);

-- ---------------------------------------------------------------- worksheet_scaffolds
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$

【程序鷹架要對應這一區的題目】
- 每一區的 steps_en 和 item_hints 只寫學生做這一區題目真的要做的事。這一區的題目沒有要求比較時，不要寫比較的步驟或提示（例如不要要學生用 whereas、unlike、on the other hand 把兩件事接起來，也不要寫 compare、contrast、find the differences）。
- 步驟只用這一區題目和答案裡有的細節；暖身（warm_up）的步驟只用暖身題目和關鍵字裡有的細節，不要加入題目沒有問的人物、事物或細節（例如暖身問屋頂花園種什麼，步驟就不要要學生找鳥的名字）。
- 平台會核對：要學生比較但題目沒有要求的步驟或提示會被拿掉並請你重寫；用到題目裡沒有的細節的步驟會請你重寫，仍然對不上的會標給老師確認。
$p$,
       v.user_template,
       '#584：程序鷹架和每題提示只做這一區題目要求的事、只用題目裡的細節'
  FROM prompt_versions v
 WHERE v.prompt_key = 'worksheet_scaffolds'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);

-- ---------------------------------------------------------------- worksheet_block_revise
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$

【分步指示要對應這一區的題目】
- 分步指示和每題提示只寫學生做這一區題目真的要做的事：題目沒有要求比較時不要寫比較的步驟（whereas、unlike、compare、contrast 等），也不要加入題目沒有問的人物、事物或細節。
$p$,
       v.user_template,
       '#584：分步指示只做這一區題目要求的事'
  FROM prompt_versions v
 WHERE v.prompt_key = 'worksheet_block_revise'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);
