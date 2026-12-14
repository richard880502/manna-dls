-- Manna DLS: the prep chat can change every block of a sheet in one turn (issue #536).
--
-- Asked to 「add clear instructions for each section」 of a six-block sheet, the chat read each
-- block before changing it (rule 2) and ran out of its 8 tool calls after blocks A and B. A
-- question it rewrote as a short answer also kept the hint written for the old question.
-- The server now allows 16 tool calls a turn, shows a block's empty instruction in the sheet,
-- and drops a question's hint and sentence frame when its stem or answer format changes. The
-- prompt follows (everything else is the previous version's text):
--  * rule 2: read a block before changing its questions, scaffolds, word list or pictures; a
--    title or an instruction can be changed without reading (the sheet above shows them);
--  * rule 4: a rewritten question loses its old hint and frame, so write new ones with
--    edit_scaffolds when it needs them;
--  * rule 8: 16 calls a turn; finish every block the teacher asked for.

INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template)
SELECT 'prep_chat', version_no + 1,
       replace(replace(replace(system_text,
               '先用 read_block 看完整內容（答案、鷹架全文、字詞表、圖）再改；',
               '要改題目、鷹架、字詞表或圖之前，先用 read_block 看完整內容（答案、鷹架全文、字詞表、圖）；只改標題或作答指示不用先讀，學習單內容裡已經有。'),
               '不是只寫有改的題目。',
               '不是只寫有改的題目。題幹或作答方式改了的題目，原本的提示與句型框架會被拿掉；新題目需要時，用 edit_scaffolds 寫配合新題目的提示或句型框架。'),
               '工具次數有上限（一輪最多 8 次）。用最少的呼叫完成老師的要求。',
               '工具次數有上限（一輪最多 16 次）。用最少的呼叫完成老師的要求；老師要求改每一區時，每一區都要改完，不要只改前幾區。'),
       user_template
  FROM prompt_versions
 WHERE prompt_key = 'prep_chat'
   AND version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = 'prep_chat');
