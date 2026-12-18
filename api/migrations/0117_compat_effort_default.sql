-- #626: an NCHC (openai_compatible) model now sends its thinking level. Before, the stored effort
-- ("medium", copied from AI_EFFORT) was never sent, so every stored NCHC setting becomes the model's
-- default ("default", nothing sent): no model changes how it answers.
UPDATE app_settings SET value = jsonb_set(value, '{effort}', '"default"')
 WHERE key = 'ai_text_model' AND value->>'provider' = 'openai_compatible';
UPDATE blind_model_tests SET settings = jsonb_set(settings, '{effort}', '"default"')
 WHERE settings->>'provider' = 'openai_compatible';
-- A started round's models cannot change (manna_blind_model_keep); this rewrite keeps what they do.
ALTER TABLE blind_round_models DISABLE TRIGGER blind_round_models_keep;
UPDATE blind_round_models SET settings = jsonb_set(settings, '{effort}', '"default"')
 WHERE settings->>'provider' = 'openai_compatible';
ALTER TABLE blind_round_models ENABLE TRIGGER blind_round_models_keep;
UPDATE ai_jobs SET ai_settings = jsonb_set(ai_settings, '{effort}', '"default"')
 WHERE status IN ('queued', 'running') AND ai_settings->>'provider' = 'openai_compatible';
