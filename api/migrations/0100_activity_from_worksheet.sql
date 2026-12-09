-- Manna DLS: a 課堂活動 planned from the worksheet beside the conversation (issue #351).
--
-- The conversation's 「接下來可以」 offers 「依這份學習單做課堂活動」 once a worksheet is done. That
-- turn (`kind = 'activity'` with `worksheet_id`) reads the worksheet's material instead of asking
-- for one again, and the call carries the worksheet as `worksheet_outline` (its title, 學習目標
-- and each block by its printed letter: kind, title, 作答指示, questions without answers,
-- scaffolds and Key Vocabulary). When the user template has no placeholder for it, the API appends
-- it to the user message as 「這節課要搭配的學習單：…」.
--
-- This version appends a section telling the model to plan the lesson around that worksheet: its
-- blocks by letter in the steps, its goals and Key Vocabulary, and no other worksheet invented in
-- 教材與教具. Without the section in the message (a plan made from the material alone) nothing
-- changes.

INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$


【這節課要搭配教師已經做好的學習單】
訊息裡有「這節課要搭配的學習單」時，這節課就是帶學生完成那份學習單，規劃要和它對得起來：
- 教學流程把學習單的每一區都安排進適合的步驟，並用學習單印出的字母稱呼（例如「學生兩人一組完成 B 區」），寫清楚哪一步做哪幾區、教師怎麼帶、怎麼檢查。沒有字母的區塊用它的標題稱呼。學習單的暖身區放在引起動機，Exit ticket 放在統整與評量。
- 學習目標以學習單的學習目標為準：學習單寫了目標時，內容目標和語言目標要和它一致，不要另外訂一套；教師另外給的目標仍然照前面的規則標成教師提供。
- 關鍵字彙從學習單的 Key Vocabulary 挑；鷹架、句型和提示要和學習單上已經有的一致，可以說明教師怎麼用它們。
- 「教材與教具」寫這份學習單的標題（例如「學習單《…》」）和真的需要的其他東西；不要描述一份學習單上沒有的表格、題目、小卡或作業。
- 學習單以外可以安排口頭活動、討論或示範，但不要另外要求學生寫學習單上沒有的紙本作業。$p$,
       v.user_template,
       'issue #351：依學習單規劃課堂活動，步驟對到學習單各區'
  FROM prompt_versions v
 WHERE v.prompt_key = 'prep_activity'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);
