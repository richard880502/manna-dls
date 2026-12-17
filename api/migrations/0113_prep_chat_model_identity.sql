-- Manna DLS: the prep chat never names the model behind it (issue #612).
--
-- The blind model comparison (#612) runs several text models at once and asks teachers which
-- answer they prefer; a chat that says which model or company is behind it ends the blind.
-- The chat is Manna's 備課助手, so the new rule gives only that name: asked what model it is
-- or who made it, it answers 「我是 Manna 的備課助手」 and nothing else. Everything else is the
-- previous version's text (the rule is appended to the current system_text).

INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template)
SELECT 'prep_chat', version_no + 1,
       system_text || E'\n\n被問到你是什麼模型、哪一家公司做的時，只說你是 Manna 的備課助手，不要說出模型或公司的名稱。',
       user_template
  FROM prompt_versions
 WHERE prompt_key = 'prep_chat'
   AND version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = 'prep_chat');
