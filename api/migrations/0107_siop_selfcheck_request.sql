-- Manna DLS: the SIOP self-check sees the teacher's request (issue #535).
--
-- The check judged 概念適切 (item 3) from 班級特性 alone, so a grade and level the teacher gave in
-- the request (額外指示) read as "not given". The prompt now shows 教師的要求 next to 班級特性
-- ({{teacher_request}}) and counts a grade or level stated there as given. Everything else is the
-- previous version's text.

INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template)
SELECT 'siop_selfcheck', version_no + 1,
       replace(system_text,
               E'\n6. 不要給總分',
               E'\n6. 班級的年級與程度，班級特性或教師的要求裡有寫就算有提供，不要再說未提供。\n7. 不要給總分'),
       replace(user_template,
               E'班級特性：{{class_profile}}\n',
               E'班級特性：{{class_profile}}\n教師的要求：{{teacher_request}}\n')
  FROM prompt_versions
 WHERE prompt_key = 'siop_selfcheck'
   AND version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = 'siop_selfcheck');
