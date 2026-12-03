-- 初稿檢核：上傳的 PDF 初稿一律先用 OCR 讀版面，再拿檔案的文字層核對（docs/API.md「初稿檢核」）。
--
-- * read_note 記下要給教師看的說明（只存代號，文字在程式裡）：
--   ocr_partial＝文字層有一成以上沒有在 OCR 結果裡找到，可能漏了字；
--   text_fallback＝找到的不到六成，這次改用檔案的文字層分區塊。
-- * 沒有說明時是 NULL（Word、貼上的初稿、核對沒有問題的 PDF，以及這個欄位之前的初稿）。

ALTER TABLE draft_reviews ADD COLUMN read_note TEXT
    CHECK (read_note IN ('ocr_partial', 'text_fallback'));
