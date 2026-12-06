-- Manna DLS: every version of a worksheet has the same questions, and a table has no heading for
-- its label column (issue #289).
--
-- Feedback on a worksheet with two versions (A／B): version B had 23 questions and A 22. B's
-- extra True/False question re-checked question 3's idea: a 「support」 item the tasks step may
-- write for 基礎版 only (rule 8 of worksheet_tasks, since 0010), which shifted every later
-- question number, so a class using both versions could not check answers or share together.
-- Versions differ only in the support attached to the same questions:
--  1. worksheet_tasks writes every question as core (the schema now allows only 「core」; a
--     「support」 or 「challenge」 item from an older output is dropped by the check). What a
--     stepping stone would have checked becomes a hint on its question (worksheet_scaffolds v5,
--     0088_frames_every_question.sql).
--  2. A 表格整理 table with row labels lists only the columns students fill in: a heading for the
--     label column (「Study Detail」 over 「Researcher」, …) printed an extra, empty column.
--     The check drops such a heading too (`table::check`).
--
-- Each new version is the current latest text with one section appended.

-- ---------------------------------------------------------------- worksheet_tasks
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$

【每個版本的題目都相同】（這一段取代前面關於 tier 的規則）
- 每一題的 tier 一律寫 core。各版本（基礎版、一般版、進階版）的題數、順序、題幹和作答要求都要相同，版本之間只差下一步加上的鷹架（提示、句型框架、字詞表…）。
- 不要寫只給基礎版的「墊腳石」題目（例如重新檢查前一題概念的是非題），也不要寫只給進階版的延伸題。想幫程度較弱的學生確認概念的地方，由下一步的鷹架寫成那一題的提示。$p$,
       v.user_template,
       'issue #289：每個版本的題目都相同（tier 一律 core）'
  FROM prompt_versions v
 WHERE v.prompt_key = 'worksheet_tasks'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);

-- ---------------------------------------------------------------- the prompts that write tables
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text || $p$

【表格的欄名】
- table.columns 只列要學生填寫的欄位標題。有 row_labels 時，平台會自己在最左邊加一欄印列標籤，所以不要把列標籤那一欄的標題（例如 "Study Detail"、"Category"、"Item"）放進 columns：列標籤本身已經說明每一列是什麼，多寫一個欄名會多印出一整欄空白。$p$,
       v.user_template,
       'issue #289：表格的欄名不含列標籤那一欄'
  FROM prompt_versions v
 WHERE v.prompt_key IN ('worksheet_tasks', 'sop_paragraph_tasks', 'worksheet_bloom_level',
                        'worksheet_tiered_level', 'worksheet_template_section')
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key);
