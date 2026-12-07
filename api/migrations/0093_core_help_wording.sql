-- Manna DLS: CoRe help layers 1–2 neither name nor guess a text or topic (review of #304, #286).
--
-- 0092 told layers 1 and 2 not to mention any text, person, event, issue or topic. Layer 2 also
-- gets the teacher's P3 emphasis, which may ask it to cover the choice of text or topic
-- knowledge; this makes clear that even then it only says where to think from. Each prompt's
-- latest version gets the new sentence as a new version (a prompt edited in the back office since
-- keeps its edits; one that no longer has the old sentence is left alone).

INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT latest.prompt_key,
       latest.version_no + 1,
       replace(latest.system_text, w.old_text, w.new_text),
       latest.user_template,
       '#286 review: neither name nor guess a text or topic, also when asked to stress them'
FROM (VALUES
('core_assist_l1',
 '只幫老師理解這一題在問什麼，不提供這一課的具體內容：不提任何課文、人物、事件、議題或主題，也不猜這個單元在教什麼。',
 '只幫老師理解這一題在問什麼，不提供這一課的具體內容：不說出、也不猜任何課文、人物、事件、議題或主題，連這個單元在教什麼也不猜。'),
('core_assist_l2',
 '只談這一題可以從哪些方向想，不提供這一課的具體內容：不提任何課文、人物、事件、議題或主題，也不猜這個單元在教什麼。平台刻意沒有給你單元名稱、教材和老師寫的內容。',
 '只談這一題可以從哪些方向想，不提供這一課的具體內容：不說出、也不猜任何課文、人物、事件、議題或主題，連這個單元在教什麼也不猜。平台刻意沒有給你單元名稱、教材和老師寫的內容。下面如果請你優先涵蓋某些角度（例如選文理由、主題知識），也只說明老師可以從哪裡想，不舉出具體的課文或主題。')
) AS w(prompt_key, old_text, new_text)
JOIN LATERAL (
    SELECT prompt_key, version_no, system_text, user_template
    FROM prompt_versions
    WHERE prompt_key = w.prompt_key
    ORDER BY version_no DESC
    LIMIT 1
) AS latest ON true
WHERE strpos(latest.system_text, w.old_text) > 0;
