-- Manna DLS: #702 — the 建議腳本 of a 課堂活動 sounds like a teacher and fits the worksheet.
--
-- * The script rule shows lines a teacher says in class instead of only naming the kind of English.
-- * A plan made from a worksheet uses the names printed on it, and asks about a sentence pattern
--   the way the worksheet's own rule does (the outline now carries that rule).
--
-- Paragraph numbers the students cannot count to are no longer in the message, and plurals like
-- 「Paragraphs 1 and 2」 are put right by the program (`prep::plan::script`), so neither is a rule
-- here. A prompt whose script rule was rewritten in the admin page keeps it and only gets the
-- worksheet lines.

INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       v.version_no + 1,
       replace(v.system_text,
$p$   - script：老師上課時可以直接說的英文課堂用語（classroom English），每行一句，最多 6 行。$p$,
$p$   - script：老師上課時真的會對學生說的英文，每行一句，最多 6 行。例如 "Look at Part A on your worksheet."、"Read the sentence aloud."、"Turn to Part C."（要翻頁時）、"What two things does this sentence compare?"。$p$)
       || $p$
- 腳本用學習單上印的名稱（例如 Part A）；學習單寫了句型規則時，腳本問句型的問題照那個規則問。
- 標記是 [段落] 的課文，學生的文章沒有編號：整份規劃都不要寫第幾段，改說它在學習單的哪一區，或那一段在講什麼。$p$,
       v.user_template,
       '#702：建議腳本用自然的英文、學習單上的名稱，句型問題照學習單的規則'
  FROM prompt_versions v
 WHERE v.prompt_key = 'prep_activity'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = 'prep_activity');

-- 「問 Manna」 about one part reads the same text.
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       v.version_no + 1,
       v.system_text,
       replace(v.user_template, '教材（每段有編號）', '教材（[段落] 是學生的文章沒有編號的段落，不要寫第幾段）'),
       '#702：學生數不到的段落沒有編號'
  FROM prompt_versions v
 WHERE v.prompt_key = 'prep_activity_part'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = 'prep_activity_part')
   AND strpos(v.user_template, '教材（每段有編號）') > 0;
