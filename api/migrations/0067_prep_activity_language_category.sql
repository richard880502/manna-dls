-- Keep the classroom activity prompt and response schema on the same SIOP category label.
-- Read the latest prompt so any other changes made by the PI are preserved.
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT prompt_key, version_no + 1,
       replace(system_text, '句型文法', '語言結構或文法'),
       replace(user_template, '句型文法', '語言結構或文法'),
       '統一語言目標的分類名稱'
  FROM (
      SELECT *
        FROM prompt_versions
       WHERE prompt_key = 'prep_activity'
       ORDER BY version_no DESC LIMIT 1
  ) AS latest
 WHERE strpos(system_text, '句型文法') > 0 OR strpos(user_template, '句型文法') > 0;
