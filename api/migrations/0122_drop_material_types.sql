-- Manna DLS: the worksheet setting 素材類型 is gone (issue #642), so the two prompts that sent it
-- get a new version without that line. Older versions are kept as they were.
INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key,
       (SELECT COALESCE(MAX(version_no), 0) + 1 FROM prompt_versions WHERE prompt_key = v.prompt_key),
       v.system_text,
       replace(v.user_template, E'素材類型：{{material_types}}\n', ''),
       '#642：拿掉用不到的素材類型'
  FROM prompt_versions v
 WHERE v.prompt_key IN ('worksheet_tasks', 'sop_paragraph_tasks')
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = v.prompt_key)
   AND strpos(v.user_template, E'素材類型：{{material_types}}\n') > 0;
