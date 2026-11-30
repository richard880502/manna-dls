-- 初稿檢核：每一項「部分符合／未見」另外標出教師該動手的位置（fix_at），讓初稿的區塊上看得到建議。
--
-- * location 仍是初稿上已看到的證據；fix_at 是要改的區塊，或在某一塊前後新增一塊。兩者可以不同：
--   例如 1–2 的證據在後面的題目裡，但目標應該補在學習單開頭。
-- * 只給位置，不寫內容（#130）：輸出結構裡 fix_at 只能從這份初稿的區塊代號產生的選單選。
-- * 提示詞接在目前最新一版後面（研究團隊可能在後台改過），不覆寫原文。
-- * 鷹架 SC-SIOP-DRAFT-CHECK 新增第 2 版，記錄支持形式多了位置建議；新的呼叫會記到最新一版。
-- * 之前的檢核結果沒有 fix_at，照樣讀得出來（頁面上就不顯示位置建議）。

INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT v.prompt_key, v.version_no + 1, v.system_text || $p$

fix_at 是教師要動手的位置，只填位置，不寫內容。部分符合、未見一定要填；符合填空字串。
- 填區塊代號（例如 B）：要改的內容就在這一塊。
- 填 before: 或 after: 加區塊代號（例如 before:A、after:F）：初稿沒有適合放這項內容的區塊，建議在那一塊前面或後面新增一塊。
fix_at 和 location 不同：location 是已經看到的證據，fix_at 是教師該改或該補的地方。例如應該放在學習單開頭的內容，即使證據出現在後面的區塊，也填 before:A。$p$,
       v.user_template,
       '每項部分符合／未見另外標出教師該改或該補的位置（fix_at），只給位置不寫內容。'
  FROM prompt_versions v
 WHERE v.prompt_key = 'siop_draft_check'
   AND v.version_no = (SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = 'siop_draft_check');

INSERT INTO scaffolds (scaffold_code, version, name, category, process_stage,
                       professional_task, support_form, support_provider, use_level, adaptation_rule, evidence) VALUES
('SC-SIOP-DRAFT-CHECK', 2, '教師初稿的 SIOP 檢核', 'evidence_based_reflection',
 '教師附上課文與學習單初稿',
 '教師想依 SIOP 檢查自己寫的初稿',
 '逐項檢核，標註初稿上的證據位置；部分符合、未見的項目另外標出建議修改或新增的位置，顯示在初稿的區塊上（只給位置，不寫內容）',
 'AI', 'individual', '教師自己決定如何處理，修改後可以重新檢核',
 'draft_review_versions、draft_review_checks、draft_review_decisions、draft_review_conversions');
