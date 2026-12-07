-- Issue #313 B: 首頁「完成設定」 follows the account, not the device. What is done is worked out
-- from the teacher's own data each time (稱呼 and 開始任教學年度, 我的關鍵字, 我的名片, 備課偏好
-- P2–P5, 學習單設計習慣); only her 「不用了」 is stored. It replaces the start-year reminder that
-- was remembered on one device only.
ALTER TABLE teachers ADD COLUMN setup_dismissed_at TIMESTAMPTZ;
