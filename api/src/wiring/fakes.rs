//! Feature responses used by the fake AI provider.

use crate::ai::fake::Script;
use serde_json::{json, Value};

pub(crate) const SCRIPT: Script = Script {
    reply,
    chat: crate::prep::fake::chat,
};

fn reply(ctx: &Value, attempt: i32, has: &dyn Fn(&str) -> bool, invalid: bool) -> Option<Value> {
    Some(match ctx["task"].as_str() {
        Some("teacher_memory_extract") => crate::memory::fake_extract(ctx),
        Some("worksheet_choice_suggestions") => {
            let options: Vec<_> = [
                "To show time",
                "To tell a story",
                "To give a reason",
                "To ask for help",
            ]
            .iter()
            .enumerate()
            .map(|(i, s)| ctx["fixed"][i].as_str().unwrap_or(s))
            .collect();
            json!({"options":options,"answer":options[0]})
        }
        Some("worksheet_text_polish") => json!({
            "text": ctx["original"].as_str().unwrap_or_default().replace("Kindly ", "Please "),
        }),
        Some("prep_activity_part") => crate::prep::fake::part_ask(ctx, has("FAKE_NO_CHANGE")),
        Some("core_assist") => crate::unit_core::assist::core_assist(ctx, invalid),
        // The lesson SOP stages have their own markers (see `sop::fake`).
        Some("sop_passage_analysis") => crate::sop::fake::analysis(ctx, attempt, has),
        Some("sop_objectives") => crate::sop::fake::objectives(ctx, attempt, has),
        Some("sop_paragraph_goals") => crate::sop::fake::goals(ctx, attempt, has),
        Some("sop_objective_english") => crate::sop::fake::english(ctx, attempt, has),
        // The worksheet steps (see `worksheet::fake`).
        Some("worksheet_tasks") => crate::worksheet::fake::tasks(ctx, attempt, has),
        Some("worksheet_class_design") => crate::worksheet::fake::class_design(ctx, attempt, has),
        Some("worksheet_warmup") => crate::worksheet::fake::warmup(ctx, attempt, has),
        Some("worksheet_scaffolds") => crate::worksheet::fake::scaffolds(ctx, attempt, has),
        Some("worksheet_exit_ticket") => crate::worksheet::fake::exit_ticket(ctx, attempt, has),
        // Worksheet templates (see `worksheet::fake`).
        Some("worksheet_template_outline") => {
            crate::worksheet::fake::template_outline(ctx, attempt, has)
        }
        Some("worksheet_template_details") => {
            crate::worksheet::fake::template_details(ctx, attempt, has)
        }
        Some("worksheet_template_section") => {
            crate::worksheet::fake::template_section(ctx, attempt, has)
        }
        // 閱讀理解題／分層練習 (see `worksheet::fake`).
        Some("worksheet_bloom_level") => crate::worksheet::fake::bloom_level(ctx, attempt, has),
        // 差異化學習單: the 基礎版 and 進階版 (see `worksheet::fake::differentiate`).
        Some("worksheet_differentiate") => crate::worksheet::fake::differentiate(ctx, has),
        Some("worksheet_bloom_check") => crate::worksheet::fake::bloom_check(ctx, attempt, has),
        // 詞彙級別檢查：字義與換字 (see `worksheet::fake::vocab`).
        Some("worksheet_vocab_gloss") => crate::worksheet::fake::vocab::gloss(ctx, attempt, has),
        Some("worksheet_vocab_replace") => {
            crate::worksheet::fake::vocab::replace(ctx, attempt, has)
        }
        // 單字學習單 (see `worksheet::fake::vocab_sheet`).
        Some("vocab_sheet_words") => crate::worksheet::fake::vocab_sheet::words(ctx, has),
        Some("vocab_sheet_extras") => crate::worksheet::fake::vocab_sheet::extras(ctx, has),
        Some("vocab_sheet_phrase_check") => {
            crate::worksheet::fake::vocab_sheet::phrase_check(ctx, has)
        }
        Some("word_suggestions") => crate::worksheet::fake::vocab_sheet::suggestions(ctx),
        Some("exam_word_answers") => crate::worksheet::fake::vocab_sheet::exam_answers(ctx, has),
        // 句型學習單 (see `worksheet::fake::pattern_sheet`).
        Some("pattern_sheet") => crate::worksheet::fake::pattern_sheet::sheet(ctx, has),
        Some("pattern_suggestions") => crate::worksheet::fake::pattern_sheet::suggestions(ctx),
        Some("pattern_rule") => crate::worksheet::fake::pattern_sheet::rule(ctx),
        // 逐區修改 (see `worksheet::fake`).
        Some("worksheet_block_revise") => crate::worksheet::fake::block_revise(ctx, attempt, has),
        // 備課對話 (see `prep::fake`).
        Some("prep_activity") => crate::prep::fake::activity(ctx, attempt, has),
        Some("prep_ask") => crate::prep::fake::ask(ctx, attempt, has),
        // 內容目標與語言目標的草擬與審查 (see `objectives::fake`).
        Some("objective_draft") => crate::objectives::fake::draft(ctx, attempt, has),
        Some("objective_check") => crate::objectives::fake::check(ctx, attempt, has),
        // SIOP 自我檢核 (see `prep::fake`).
        Some("siop_selfcheck") => crate::prep::fake::selfcheck(ctx, attempt, has),
        Some("siop_draft_check") => crate::prep::draft_review::check::fake(
            ctx,
            has("[[draft-rewrite-always]]") || (attempt == 1 && has("[[draft-rewrite-once]]")),
        ),
        _ => return None,
    })
}
