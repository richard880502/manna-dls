-- Manna DLS: a block whose template section needs the teacher's own material can now be given that
-- material (issue #321 C).
--
-- A worksheet built from the teacher's template may have a section the teacher wants written from
-- material of their own (a handout, a text, a set of pictures) instead of from the new material.
-- Such a block now takes that material: POST /api/worksheets/:id/blocks/:block_id/supplied-material
-- stores it, and the call then carries it as `supplied_material`. When the user template has no
-- placeholder for it, the API appends it to the user message as 「教師為這一區提供的素材：…」.
--
-- This version appends a section telling the model to write that block's questions from the
-- supplied material: the questions and their reference answers must be grounded in it, and the
-- earlier 「留空位給教師素材」 rule no longer applies to that block.

-- ---------------------------------------------------------------- worksheet_template_section
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$


【教師已經交出這一區的素材】
- 訊息裡有「教師為這一區提供的素材」時，這一區的題目依那份素材出題：題目和參考答案都要能在那份素材裡找到根據，不要編造素材裡沒有的內容，也不要寫出素材以外的網址或影片名稱。
- 這時不適用前面「留空位給教師素材」的規則：直接寫出完整的題目。
- 新教材只是這份學習單的主題背景：不要把新教材當成這一區的題目來源，也不要要求學生同時對照兩份文本。
- 題數、作答方式、指示語寫法、鷹架仍然照目標區塊的設計。$p$,
       v.user_template,
       'issue #321 C：教師交出素材後，依素材為那一區出題'
  FROM prompt_versions v
 WHERE v.prompt_key = 'worksheet_template_section'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);
