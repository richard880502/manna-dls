-- #687 Drafted with meta-models/Muse-Glimmer-1.5-30B
-- vocab_sheet_extras：只更新 synonyms 規則與「全部用英文」的例外，保留其他內容不動。若最新版本已被客製化而找不到舊文字，只提示不中斷。

DO $do$
DECLARE
    latest prompt_versions%ROWTYPE;
    old_synonyms CONSTANT text := '- synonyms（同反義）：每個字一筆。similar 最多 2 個意思相近的常用字，opposite 最多 1 個相反的字；沒有合適的就給空陣列，不要硬湊。不可以用任何要教的字或它的詞族。';
    old_all_english CONSTANT text := '全部用英文';
    new_all_english CONSTANT text := '全部用英文，唯獨 meaning_zh 欄位要用臺灣繁體中文';
    new_synonyms CONSTANT text := '- synonyms（同反義）：每個要教的字剛好一筆，一筆是一個物件，寫 word、meaning_zh、similar、opposite。
  - word：照抄要教的字。
  - meaning_zh：該字在所給課文中的意思，用臺灣繁體中文，20 個字以內。依課文語境判斷。課文上下文不足時，取該字最常見的意思，不要猜生僻義。
  - similar 和 opposite：各是一個陣列，最多 2 個建議，每個元素是一個物件 {word: string, meaning_zh: string}。similar 只放意思相同或非常接近的同義字，opposite 只放意思相反的反義字。
  - 陣列裡每個 word 最多 4 個英文字、40 個英文字元以內。每個 meaning_zh 用臺灣繁體中文、20 個字以內，寫符合課文語境的簡短字義，不要寫例句或長解釋。
  - 詞性要和要教的字在課文中出現的詞性相同，意思要符合課文語境。課文上下文不足時，用最常見的意思。
  - 只選真正同義或反義的字，避開相關詞、上下位詞和常一起出現的字。例如 retirement（工作退休）不能拿 pension（退休金）當同義字，因為只是相關。commit 只有在課文裡是「投入」的意思時，才可以拿 devote 當同義字。
  - 優先選難度不超過目標字的常用字，並依常用程度由易到難排列。不要選生僻、文言、俚語或不合年級的字。
  - similar 和 opposite 裡的 word，不可以用任何要教的字或它的任何形式與詞族，包括變形、複合字和加字首、字尾的字。
  - 不要捏造 OEWN 或其他辭典的收錄、出處、詞義編號或保證，也不要宣稱經過辭典查證。只依課文和一般常用意思選。
  - 沒有合適的同義字或反義字就給空陣列，不要硬湊，也不要選意思不合、詞性不合或不適當的字。';
BEGIN
    SELECT * INTO latest FROM prompt_versions
     WHERE prompt_key = 'vocab_sheet_extras'
     ORDER BY version_no DESC LIMIT 1;
    IF NOT FOUND THEN
        RAISE NOTICE 'vocab_sheet_extras has no version yet; skipping synonyms update';
        RETURN;
    END IF;
    IF strpos(latest.system_text, old_synonyms) = 0 OR strpos(latest.system_text, old_all_english) = 0 THEN
        RAISE NOTICE 'vocab_sheet_extras version % lacks the old synonyms rule or the all-English phrase; skipping synonyms update', latest.version_no;
        RETURN;
    END IF;
    INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
    VALUES (
        'vocab_sheet_extras',
        latest.version_no + 1,
        replace(replace(latest.system_text, old_synonyms, new_synonyms), old_all_english, new_all_english),
        latest.user_template,
        '#687 依課文用法推薦同反義字，附中文意思供老師挑選'
    );
END
$do$;
