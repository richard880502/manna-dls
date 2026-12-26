-- Manna DLS: #689 — 差異化學習單 of a vocabulary worksheet and of a sentence pattern worksheet.
--
-- * A question that asks for the student's own sentence: the program writes its share frame (the
--   model's wrote the sentence, with the target word in it); the 基礎版 helps with guiding
--   questions about what to write.
-- * Choices come back without the letters the sheet prints.
-- * Steps name no number of questions unless it is the block's: a call may have only some of them.
-- * A block's steps are written by the first call that has it.
-- * Neither version may bring the sentence closer to the answer or use the pattern the student
--   has to write.
-- * A Chinese gloss stands apart from the words around it (「badges(徽章)are」 lost its space),
--   and not on the pattern's own words.

DO $do$
DECLARE
    latest prompt_versions%ROWTYPE;
    body text;
    change text[];
    changes CONSTANT text[] := ARRAY[
        ARRAY[
            '在那個字後面用全形括號附中文，例如 loud（吵的）；一題最多三個。',
            '在那個字後面用半形括號附中文，括號前後各空一格，例如 a loud (吵的) room；一題最多三個。題目要學生練習的句型，它的字不要附中文。'
        ],
        ARRAY[
            '用比較學術的用字重寫同一個問題；不可以變難，不可以多問任何東西。',
            '用比較學術的用字重寫同一個問題：字可以比較難，問題不可以變難，不可以多問任何東西。只換用字，不可以把句子改成更接近參考答案的樣子，也不可以用學生要自己寫出來的句型（basic.prompt 也一樣）。例如題目給兩個句子，要學生用 more … than 合併，改寫後還是兩個句子，不可以先寫成比較句。'
        ],
        ARRAY[
            'Your school library is too loud（吵的）. Students cannot study there. What can you count（計算）?',
            'Your school library is too loud (吵的). Students cannot study there. What can you count (計算)?'
        ],
        ARRAY[
            '數量和順序跟原本完全相同，意思相同，正確答案仍是同一個。',
            '數量和順序跟原本完全相同，意思相同，正確答案仍是同一個。選項前面的 (A)、(B) 是平台印的，只寫選項的字，不要寫代號。'
        ],
        ARRAY[
            '不可以透露答案，不可以說答案在哪一段或哪一行，不可以有空格。',
            '不可以透露答案，不可以說答案在哪一段或哪一行，不可以有空格。標「學生自己造句」的題目，寫幫學生想內容的問題：寫誰、在哪裡、發生什麼事、有什麼感覺，例如 Who is in your sentence? / What happened? / How did you feel?'
        ],
        ARRAY[
            '句型不可以透露答案。
',
            '句型不可以透露答案，也不可以寫好大部分的答案、只讓學生填一兩個字；單字題引號裡的字不要寫進句型。標「學生自己造句」的題目，三版的 share_middle 都由平台寫，給空字串。
'
        ],
        ARRAY[
            '不寫思考提示，不用問句。思考提示放在 start。',
            '不寫思考提示，不用問句。思考提示放在 start。不要寫有幾題（例如 all three questions）；要寫就只能寫「題數」那個數字，因為這一次給你的可能只是這一區的一部分題目。寫了「steps 已經寫好」的區塊不用再寫。'
        ]
    ];
BEGIN
    SELECT * INTO latest FROM prompt_versions
     WHERE prompt_key = 'worksheet_differentiate'
     ORDER BY version_no DESC LIMIT 1;
    body := latest.system_text;
    FOREACH change SLICE 1 IN ARRAY changes LOOP
        IF strpos(body, change[1]) = 0 THEN
            RAISE EXCEPTION 'worksheet_differentiate version % lacks: %', latest.version_no, change[1];
        END IF;
        body := replace(body, change[1], change[2]);
    END LOOP;
    INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
    VALUES (
        'worksheet_differentiate',
        latest.version_no + 1,
        body,
        latest.user_template,
        '#689：造句題的分享句型由平台寫；選項不寫代號；步驟不寫錯的題數；改寫不可以更接近答案'
    );
END
$do$;
