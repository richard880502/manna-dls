//! HTTP routes (contract: docs/API.md).

pub mod admin;
pub mod admin_ai_traffic;
mod ai_queue;
mod announcements;
pub mod browse;
pub mod class_memory;
pub mod classes;
pub mod community;
pub mod community_reports;
pub mod core;
pub mod core_follow_ups;
mod draft_reviews;
pub mod embeddings;
pub mod example_sentences;
pub mod feedback;
mod google_login;
mod home;
mod home_stats;
pub mod http;
pub mod knowledge;
pub mod lessons;
pub mod library;
pub mod library_admin;
mod me_tags;
mod memory;
mod notifications;
pub mod objectives;
pub mod pattern_suggestions;
pub mod preferences;
pub mod prep;
pub mod remote;
mod research_consent;
pub mod runs;
mod session;
pub mod sop;
pub mod templates;
pub mod units;
pub mod upload;
pub mod word_suggestions;
pub mod worksheet_adapt;
pub mod worksheet_history;
pub mod worksheet_resources;
pub mod worksheet_revise;
pub mod worksheet_snapshots;
mod worksheet_state;
pub mod worksheet_vocab;
pub mod worksheets;

use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use serde_json::json;

use crate::error::{AppError, AppResult};
use crate::AppState;

/// Largest body of a knowledge, vocabulary or teacher-case import.
const IMPORT_BODY_LIMIT: usize = 20 * 1024 * 1024;

pub fn api_router() -> Router<AppState> {
    Router::new()
        .nest("/research", crate::research::router())
        // public
        .route("/health", get(health))
        .route("/config", get(public_config))
        .route("/auth/logout", post(session::logout))
        .route("/auth/config", get(google_login::config))
        .route("/auth/google/start", get(google_login::start))
        .route("/auth/google/callback", get(google_login::callback))
        .route("/auth/google/finish", post(google_login::finish))
        .route("/auth/google/register", post(google_login::register))
        .route("/research-statement", get(research_consent::statement))
        // teacher
        .route("/home-stats", get(home_stats::get))
        .route(
            "/home-stats/worksheet-activity",
            post(home_stats::record_activity),
        )
        .route(
            "/draft-reviews",
            get(draft_reviews::list).post(draft_reviews::create),
        )
        .route("/announcements", get(announcements::list))
        .route("/announcements/seen", post(announcements::seen))
        .route("/notifications", get(notifications::list))
        .route("/notifications/read", post(notifications::read))
        .route("/draft-reviews/{id}", get(draft_reviews::get))
        .route("/draft-reviews/{id}/versions", post(draft_reviews::save))
        .route(
            "/draft-reviews/{id}/checks",
            post(draft_reviews::start_check),
        )
        .route(
            "/draft-reviews/{id}/checks/{check_id}/decisions/{item_id}",
            put(draft_reviews::decide),
        )
        .route(
            "/draft-reviews/{id}/checks/{check_id}/revision-help/{item_id}",
            post(draft_reviews::revision_help),
        )
        .route("/draft-reviews/{id}/convert", post(draft_reviews::convert))
        .route(
            "/admin/memory-settings",
            get(memory::settings_get).put(memory::settings_put),
        )
        .route(
            "/admin/community-settings",
            get(community::settings_get).put(community::settings_put),
        )
        // 社群 (docs/COMMUNITY.md)
        .route("/community/worksheets", get(community::explore))
        .route("/community/mine", get(community::mine))
        .route("/community/mine/summary", get(community::mine_summary))
        .route("/community/saves", get(community::saved))
        .route("/community/worksheets/{id}", get(community::preview))
        .route(
            "/community/worksheets/{id}/images/{image_id}",
            get(community::picture),
        )
        .route(
            "/community/worksheets/{id}/save",
            post(community::save).delete(community::unsave),
        )
        .route("/community/worksheets/{id}/remix", post(community::remix))
        .route(
            "/community/worksheets/{id}/sticker",
            put(community::sticker_give).delete(community::sticker_take_back),
        )
        .route("/community/compose", post(community::compose))
        .route("/community/teachers/{key}", get(community::teacher_card))
        .route(
            "/community/teachers/{key}/avatar",
            get(community::teacher_avatar),
        )
        .route(
            "/community/teachers/{key}/worksheets",
            get(community::teacher_worksheets),
        )
        .route(
            "/community/teachers/{key}/resources",
            get(community::teacher_resources),
        )
        .route(
            "/community/teachers/{key}/report",
            post(community_reports::report_card),
        )
        .route(
            "/community/my-card",
            get(community::my_card).put(community::my_card_put),
        )
        .route(
            "/community/compose/availability",
            post(community::compose_availability),
        )
        .route(
            "/community/worksheets/{id}/template",
            post(community::use_as_template),
        )
        .route(
            "/worksheets/{id}/share",
            get(community::share_state).put(community::share),
        )
        .route(
            "/worksheets/{id}/share/process",
            get(community::share_process),
        )
        .route(
            "/worksheets/{id}/blocks/{block_id}/explanation",
            get(community::explanation),
        )
        .route(
            "/worksheets/{id}/blocks/{block_id}/explanation/opened",
            post(community::explanation_opened),
        )
        .route(
            "/worksheets/{id}/share/images",
            post(community::share_image_upload).layer(DefaultBodyLimit::max(
                (crate::materials::photo::MAX_BYTES + 1024 * 1024) as usize,
            )),
        )
        // 資源 and the pictures of every post (both switches)
        .route(
            "/community/resources",
            get(community::resources_explore).post(community::resource_create),
        )
        .route(
            "/community/resources/saves",
            get(community::resources_saved),
        )
        .route("/community/resources/mine", get(community::resources_mine))
        .route(
            "/community/resources/{id}",
            get(community::resource_detail)
                .put(community::resource_update)
                .delete(community::resource_delete),
        )
        .route(
            "/community/resources/{id}/save",
            post(community::resource_save).delete(community::resource_unsave),
        )
        .route(
            "/worksheets/{id}/resources",
            get(worksheet_resources::list).post(worksheet_resources::add),
        )
        .route(
            "/worksheets/{id}/resources/{post_id}",
            delete(worksheet_resources::remove),
        )
        .route(
            "/community/resources/{id}/images",
            post(community::resource_image_upload).layer(DefaultBodyLimit::max(
                (crate::materials::photo::MAX_BYTES + 1024 * 1024) as usize,
            )),
        )
        .route(
            "/community/post-images/{image_id}",
            get(community::post_image).delete(community::post_image_delete),
        )
        .route("/admin/community/posts", get(community::admin_posts))
        .route("/admin/community/cards", get(community::admin_cards))
        .route(
            "/admin/community/cards/{key}/hidden",
            put(community::admin_card_hidden),
        )
        .route(
            "/admin/community/cards/{key}/reports",
            put(community_reports::admin_card_reports_resolve),
        )
        .route(
            "/admin/community/posts/{post_id}/hidden",
            put(community::admin_post_hidden),
        )
        .route(
            "/community/worksheets/{id}/report",
            post(community_reports::report_worksheet),
        )
        .route(
            "/community/resources/{id}/report",
            post(community_reports::report_resource),
        )
        .route(
            "/admin/community/posts/{post_id}/reports",
            get(community_reports::admin_reports).put(community_reports::admin_reports_resolve),
        )
        .route("/me", get(session::me))
        .route("/me/display-name", put(home::put_display_name))
        .route("/me/public-name", put(home::put_public_name))
        .route(
            "/me/avatar",
            get(home::get_avatar)
                .put(home::put_avatar)
                .post(home::post_avatar)
                .layer(DefaultBodyLimit::max(
                    (crate::materials::photo::MAX_BYTES + 1024 * 1024) as usize,
                )),
        )
        .route("/me/setup", get(home::get_setup).put(home::put_setup))
        .route("/home", get(home::get))
        .route("/me/memories", get(memory::get).post(memory::confirm))
        .route("/me/memories/preview", post(memory::preview))
        .route("/me/memories/candidates", get(memory::candidates_list))
        .route(
            "/me/memories/candidates/{id}/shown",
            post(memory::candidate_shown),
        )
        .route("/me/memories/{id}", delete(memory::remove))
        .route("/admin/memory-index", get(memory::index_status))
        .route("/admin/memory-index/rebuild", post(memory::rebuild))
        // The model forwarder of the memory index is NOT here: it is served only on the
        // internal listener (`INTERNAL_PORT`, `crate::build_internal_app`).
        .route("/preferences/questions", get(preferences::questions))
        .route(
            "/me/preferences",
            get(preferences::get_mine).put(preferences::put_mine),
        )
        .route("/me/tags", get(me_tags::get_tags).put(me_tags::put_tags))
        .route(
            "/me/research-consent",
            get(research_consent::mine).put(research_consent::decide),
        )
        .route("/search", get(me_tags::search))
        .route("/units", get(units::list).post(units::create))
        .route(
            "/units/{id}",
            get(units::get_one).put(units::update).delete(units::delete),
        )
        .route("/units/{id}/delete-preview", get(units::delete_preview))
        // classes and the design library (Phase 1.4)
        .route("/classes", get(classes::list).post(classes::create))
        .route(
            "/classes/{id}/memory",
            get(class_memory::list).post(class_memory::change),
        )
        .route(
            "/classes/{id}/memory/{target}",
            get(class_memory::sources).post(class_memory::skip),
        )
        .route("/classes/order", put(classes::reorder))
        .route("/classes/{id}", get(classes::get_one).put(classes::update))
        .route("/classes/{id}/archive", post(classes::archive))
        .route("/classes/{id}/unarchive", post(classes::unarchive))
        .route("/classes/{id}/units", post(classes::add_unit))
        .route("/classes/{id}/units/order", put(classes::reorder_units))
        .route(
            "/classes/{id}/units/{unit_id}",
            put(classes::update_unit).delete(classes::remove_unit),
        )
        .route("/core/questions", get(core::questions))
        .route("/units/{id}/core", get(core::get_core))
        .route("/units/{id}/core/draft", put(core::save_draft))
        .route("/units/{id}/core/complete", post(core::complete))
        .route(
            "/units/{id}/core/revision",
            get(core::get_revision).post(core::start_revision),
        )
        .route(
            "/units/{id}/core/revision/draft",
            put(core::save_revision_draft),
        )
        .route(
            "/units/{id}/core/revision/complete",
            post(core::complete_revision),
        )
        .route("/units/{id}/core/changes", get(core::revision_changes))
        .route("/units/{id}/core/example", get(core::example))
        .route("/core/assist", post(core::assist))
        .route("/units/{id}/core/follow-ups", post(core_follow_ups::offer))
        .route("/core/follow-ups/{id}/open", post(core_follow_ups::open))
        .route("/core/follow-ups/{id}", put(core_follow_ups::answer))
        .route(
            "/core/follow-ups/{id}/dismiss",
            post(core_follow_ups::dismiss),
        )
        .route(
            "/units/{id}/lessons",
            get(lessons::list).post(lessons::create),
        )
        .route("/units/{id}/worksheets", post(lessons::add_worksheet))
        .route("/stepwise-lessons", get(lessons::list_stepwise))
        .route(
            "/lessons/{id}",
            get(lessons::detail)
                .put(lessons::update)
                .delete(lessons::delete),
        )
        .route("/lessons/{id}/delete-preview", get(lessons::delete_preview))
        .route("/lessons/{id}/versions", post(lessons::create_version))
        .route("/lessons/{id}/core-links", put(lessons::set_core_links))
        .route("/siop", get(lessons::list_siop))
        .route("/lessons/{id}/siop", put(lessons::set_siop))
        .route("/lessons/{id}/sop", get(sop::get).put(sop::put))
        .route("/lessons/{id}/sop/material", put(sop::put_material))
        .route("/lessons/{id}/sop/versions", get(sop::versions))
        .route("/lessons/{id}/sop/versions/{version_no}", get(sop::version))
        .route("/lessons/{id}/sop/{step}", post(sop::start_job))
        .route(
            "/lessons/{id}/sop/objective-english",
            post(sop::objective_english),
        )
        .route("/lessons/{id}/sop/text-english", post(sop::text_english))
        .route(
            "/lessons/{id}/sop/procedural-steps",
            post(sop::procedural_steps),
        )
        .route("/sop-jobs/{id}", get(sop::job))
        // 學習單產生器 (Phase 2.3)
        .route(
            "/worksheets",
            get(worksheets::list).post(worksheets::create),
        )
        .route(
            "/worksheets/{id}",
            get(worksheets::get)
                .put(worksheets::save)
                .delete(worksheets::delete),
        )
        .route("/worksheets/{id}/material", put(worksheets::put_material))
        .route(
            "/worksheets/{id}/material-selection",
            put(worksheets::put_material_selection),
        )
        .route("/worksheets/{id}/generate", post(worksheets::generate))
        .route(
            "/worksheets/{id}/differentiate",
            post(worksheets::differentiate),
        )
        .route(
            "/worksheets/{id}/word-extras",
            post(worksheets::add_word_extras),
        )
        .route("/worksheets/{id}/jobs", get(worksheets::jobs))
        .route(
            "/worksheets/{id}/blocks/{block_id}/regenerate",
            post(worksheets::regenerate_block),
        )
        .route(
            "/worksheets/{id}/blocks/{block_id}/supplied-material",
            post(worksheets::supply_block_material),
        )
        .route(
            "/worksheets/{id}/blocks/{block_id}/undo",
            post(worksheets::undo_block),
        )
        .route(
            "/worksheets/{id}/blocks/{block_id}/restore-word-table",
            post(worksheets::restore_word_table),
        )
        .route(
            "/worksheets/{id}/vocabulary-meanings",
            post(worksheets::fill_vocabulary_meanings),
        )
        // 修改歷程
        .route(
            "/worksheets/{id}/blocks/{block_id}/history",
            get(worksheet_history::block_history),
        )
        .route(
            "/worksheets/{id}/blocks/{block_id}/adopt",
            post(worksheet_history::adopt_version),
        )
        // 逐區修改與註記
        .route(
            "/worksheets/{id}/blocks/{block_id}/revise",
            post(worksheet_revise::revise_block),
        )
        .route(
            "/worksheets/{id}/choice-suggestions",
            post(worksheet_revise::suggest_choices),
        )
        .route(
            "/worksheets/{id}/text-polish",
            post(worksheet_revise::polish_text),
        )
        .route(
            "/worksheets/{id}/text-polish/{proposal_id}/decision",
            post(worksheet_revise::decide_polish),
        )
        .route(
            "/worksheets/{id}/comments",
            get(worksheet_revise::list_comments).post(worksheet_revise::create_comment),
        )
        .route(
            "/worksheets/{id}/comments/{comment_id}",
            patch(worksheet_revise::update_comment).delete(worksheet_revise::delete_comment),
        )
        .route(
            "/worksheets/{id}/proposals",
            get(worksheet_revise::list_proposals),
        )
        .route(
            "/worksheets/{id}/proposals/{proposal_id}",
            get(worksheet_revise::get_proposal),
        )
        .route(
            "/worksheets/{id}/proposals/{proposal_id}/accept",
            post(worksheet_revise::accept_proposal),
        )
        .route(
            "/worksheets/{id}/proposals/{proposal_id}/reject",
            post(worksheet_revise::reject_proposal),
        )
        // 請 Manna 配合新課文調整
        .route(
            "/worksheets/{id}/compose-adaptation",
            get(worksheet_adapt::get),
        )
        .route(
            "/worksheets/{id}/compose-adaptation/cancel",
            post(worksheet_adapt::cancel),
        )
        .route("/worksheets/{id}/sheet", get(worksheets::sheet))
        .route("/worksheets/{id}/versions", get(worksheets::versions))
        .route(
            "/worksheets/{id}/versions/{version_no}/sheet",
            get(worksheet_history::version_sheet),
        )
        .route(
            "/worksheets/{id}/versions/{version_no}/restore",
            post(worksheet_history::restore_version),
        )
        .route(
            "/worksheets/{id}/snapshots",
            post(worksheet_snapshots::create),
        )
        .route(
            "/worksheets/{id}/snapshots/{snapshot_id}",
            patch(worksheet_snapshots::rename).delete(worksheet_snapshots::remove),
        )
        .route(
            "/worksheets/{id}/sop-sync",
            get(worksheets::sync_preview).post(worksheets::sync_apply),
        )
        .route("/worksheets/{id}/link", put(worksheets::link))
        .route(
            "/worksheets/{id}/save-as-lesson",
            post(worksheets::save_as_lesson),
        )
        .route(
            "/worksheets/{id}/checks/vocabulary",
            post(worksheets::check_vocabulary),
        )
        .route("/worksheets/{id}/checks", get(worksheets::checks))
        // 詞彙級別檢查：處理超出級別的字
        .route(
            "/worksheets/{id}/checks/{check_id}/suggest",
            post(worksheet_vocab::suggest),
        )
        .route(
            "/worksheets/{id}/checks/{check_id}/apply",
            post(worksheet_vocab::apply),
        )
        .route("/worksheets/{id}/export", get(worksheets::export))
        .route(
            "/worksheets/{id}/export-options",
            get(worksheets::export_options),
        )
        .route(
            "/worksheets/{id}/export-bundle",
            get(worksheets::export_bundle),
        )
        .route("/worksheets/{id}/thumbnail", get(worksheets::thumbnail))
        // 學習單的圖片
        .route("/worksheets/{id}/images", get(worksheets::images_state))
        .route(
            "/worksheets/{id}/images/{image_id}",
            get(worksheets::image_file),
        )
        .route(
            "/worksheets/{id}/image-slots/{slot_id}/regenerate",
            post(worksheets::regenerate_image),
        )
        .route(
            "/worksheets/{id}/image-slots/{slot_id}/upload",
            post(worksheets::upload_image).layer(DefaultBodyLimit::max(
                (crate::materials::MAX_IMAGE_BYTES + 1024 * 1024) as usize,
            )),
        )
        .route(
            "/worksheets/{id}/image-slots/{slot_id}",
            delete(worksheets::remove_image),
        )
        .route(
            "/worksheets/{id}/blocks/{block_id}/pictures",
            post(worksheets::add_drawn_picture),
        )
        .route(
            "/worksheets/{id}/blocks/{block_id}/pictures/upload",
            post(worksheets::add_uploaded_picture).layer(DefaultBodyLimit::max(
                (crate::materials::MAX_IMAGE_BYTES + 1024 * 1024) as usize,
            )),
        )
        // 我的學習單版型 (Phase 2.5)
        .route(
            "/worksheet-templates",
            get(templates::list).post(templates::create),
        )
        .route(
            "/worksheet-templates/{id}",
            get(templates::get)
                .put(templates::save)
                .patch(templates::save)
                .delete(templates::delete),
        )
        .route("/worksheet-templates/{id}/retry", post(templates::retry))
        .route("/worksheet-templates/{id}/copy", post(templates::copy))
        // 教材參考、我的教材、學習單範本 (Phase 2.9)
        .route("/browse/materials", get(browse::materials))
        .route("/browse/templates", get(browse::templates))
        // 備課對話 (Phase 2.6)
        .route("/prep-sessions", get(prep::list).post(prep::create))
        .route(
            "/prep-sessions/{id}",
            get(prep::get).patch(prep::patch).delete(prep::delete),
        )
        .route("/prep-sessions/{id}/turns", post(prep::create_turn))
        .route(
            "/worksheets/{id}/prep-session",
            post(prep::open_for_worksheet),
        )
        .route(
            "/prep-sessions/{id}/material-selection",
            put(prep::put_material_selection),
        )
        .route(
            "/prep-sessions/{id}/images",
            post(prep::upload_image).layer(DefaultBodyLimit::max(
                (crate::materials::photo::MAX_BYTES + 1024 * 1024) as usize,
            )),
        )
        .route(
            "/prep-sessions/{id}/images/{image_id}",
            get(prep::image_file).delete(prep::delete_image),
        )
        .route("/prep-sessions/{id}/turns/{turn_id}/kit", get(prep::kit))
        .route(
            "/prep-sessions/{id}/turns/{turn_id}/activity",
            get(prep::activity),
        )
        .route(
            "/prep-sessions/{id}/turns/{turn_id}/undo",
            post(prep::undo_turn),
        )
        .route(
            "/prep-sessions/{id}/turns/{turn_id}/plan",
            put(prep::save_plan_part),
        )
        .route(
            "/prep-sessions/{id}/turns/{turn_id}/plan/ask",
            post(prep::ask_plan_part),
        )
        .route(
            "/prep-sessions/{id}/turns/{turn_id}/siop-check",
            get(prep::siop_check).post(prep::rerun_siop_check),
        )
        .route(
            "/prep-sessions/{id}/turns/{turn_id}/rating/shown",
            post(prep::rating_shown),
        )
        .route(
            "/prep-sessions/{id}/turns/{turn_id}/rating",
            put(prep::rating_save),
        )
        .route(
            "/prep-sessions/{id}/turns/{turn_id}/rating/skip",
            post(prep::rating_skip),
        )
        // material library, original files and annotations (Phase 2.2)
        .route("/materials", get(library::list).post(library::create))
        .route("/materials/split-preview", post(library::split_preview))
        .route(
            "/materials/upload",
            post(library::upload).layer(DefaultBodyLimit::max(
                crate::materials::MAX_UPLOAD_REQUEST_BYTES,
            )),
        )
        .route(
            "/materials/{id}",
            get(library::get_one)
                .put(library::update)
                .delete(library::remove),
        )
        .route("/materials/{id}/exam", get(library::exam))
        .route("/materials/{id}/file", get(library::file))
        .route("/materials/{id}/file-link", post(library::file_link))
        .route("/materials/{id}/thumbnail", get(library::thumbnail))
        .route("/materials/{id}/pages/{page}", get(library::page))
        .route("/materials/{id}/ocr", post(library::run_ocr))
        .route(
            "/materials/{id}/annotations",
            get(library::list_annotations).post(library::create_annotation),
        )
        .route(
            "/materials/{id}/annotations/ai",
            get(library::ai_annotations),
        )
        .route(
            "/annotations/{id}",
            put(library::update_annotation).delete(library::delete_annotation),
        )
        .route(
            "/lessons/{id}/materials/{material_id}",
            put(library::link_lesson).delete(library::unlink_lesson),
        )
        .route("/ai/{interaction_id}/decision", post(feedback::decision))
        .route("/ai-jobs/{id}", delete(ai_queue::cancel))
        // 單字學習單（#642）：從課文挑值得教的字
        .route("/word-suggestions", post(word_suggestions::suggest))
        .route("/pattern-suggestions", post(pattern_suggestions::suggest))
        .route("/pattern-rule", post(pattern_suggestions::rule))
        .route("/example-sentences", post(example_sentences::search))
        // 內容目標與語言目標的草擬（SIOP G2、G3）
        .route("/objective-drafts", post(objectives::draft))
        .route(
            "/objective-drafts/progress/{progress_id}",
            get(objectives::draft_progress),
        )
        .route("/scaffold-events", post(feedback::scaffold_event))
        .route("/teacher-cases", get(feedback::teacher_cases))
        // Teach & Record (Phase 1.2)
        .route("/runs", get(runs::list_mine))
        .route(
            "/lessons/{id}/runs",
            get(runs::list_for_lesson).post(runs::start),
        )
        .route("/runs/{id}", get(runs::detail))
        .route("/runs/{id}/end", post(runs::end))
        .route("/runs/{id}/events/sync", post(runs::sync))
        .route(
            "/runs/{id}/events/{device_event_id}/review",
            put(runs::review),
        )
        .route("/runs/{id}/review/complete", post(runs::complete_review))
        .route(
            "/runs/{id}/pairing",
            post(runs::create_pairing).delete(runs::revoke_pairing),
        )
        // phone remote (run-scoped token, no teacher login)
        .route("/remote/pair", post(remote::pair))
        .route("/remote/run", get(remote::get_run))
        .route("/remote/events/sync", post(remote::sync))
        // knowledge base (Phase 2.0)
        .route("/knowledge/curriculum", get(knowledge::search_curriculum))
        // knowledge-base management (PI or 知識庫管理員)
        .route(
            "/admin/knowledge/import",
            post(admin::import_knowledge).layer(DefaultBodyLimit::max(IMPORT_BODY_LIMIT)),
        )
        .route(
            "/admin/vocabulary/import",
            post(admin::import_vocabulary).layer(DefaultBodyLimit::max(IMPORT_BODY_LIMIT)),
        )
        .route("/admin/knowledge/summary", get(admin::knowledge_summary))
        .route("/admin/knowledge/embeddings", get(embeddings::status))
        .route(
            "/admin/knowledge/embeddings/rebuild",
            post(embeddings::rebuild),
        )
        .route(
            "/admin/knowledge/retire-demo",
            post(admin::retire_demo_knowledge),
        )
        .route("/admin/knowledge/items", get(knowledge::browse_items))
        .route(
            "/admin/hidden-examples",
            get(example_sentences::hidden_list).put(example_sentences::set_hidden),
        )
        // 教材與範本管理 (Phase 2.9; PI or 知識庫管理員)
        .route(
            "/admin/library",
            get(library_admin::list)
                .post(library_admin::upload)
                .layer(DefaultBodyLimit::max(
                    crate::materials::MAX_UPLOAD_REQUEST_BYTES,
                )),
        )
        .route(
            "/admin/library/templates",
            post(library_admin::upload_template).layer(DefaultBodyLimit::max(
                crate::materials::MAX_UPLOAD_REQUEST_BYTES,
            )),
        )
        .route(
            "/admin/library/templates/{id}",
            patch(library_admin::patch_template).delete(library_admin::delete_template),
        )
        .route(
            "/admin/library/templates/{id}/retry",
            post(library_admin::retry_template),
        )
        .route(
            "/admin/library/{id}",
            patch(library_admin::patch_material).delete(library_admin::delete_material),
        )
        .route("/admin/vocabulary/items", get(knowledge::browse_vocabulary))
        // PI
        .route(
            "/admin/announcements",
            get(admin::announcements::list).post(admin::announcements::create),
        )
        .route(
            "/admin/announcements/{id}",
            patch(admin::announcements::update).delete(admin::announcements::delete),
        )
        .route(
            "/admin/announcements/{id}/publish",
            post(admin::announcements::publish),
        )
        .route(
            "/admin/announcements/{id}/withdraw",
            post(admin::announcements::withdraw),
        )
        .route(
            "/admin/research-statements",
            get(admin::research_statements::list).post(admin::research_statements::publish),
        )
        .route("/admin/accounts", get(admin::list_accounts))
        .route("/admin/accounts/{id}", patch(admin::update_account_role))
        .route(
            "/admin/accounts/{id}/google-email",
            put(admin::assign_google_email),
        )
        .route("/admin/accounts/{id}/google", delete(admin::unbind_google))
        .route("/admin/accounts/{id}/disabled", put(admin::set_disabled))
        .route(
            "/admin/settings",
            get(admin::get_settings).put(admin::put_settings),
        )
        .route("/admin/ai-traffic", get(admin_ai_traffic::get))
        .route(
            "/admin/ai-daily-limit",
            get(admin::ai_daily_limit::get).put(admin::ai_daily_limit::put),
        )
        .route(
            "/admin/ai-model",
            get(admin::ai_model::get)
                .put(admin::ai_model::put)
                .delete(admin::ai_model::reset),
        )
        .route("/admin/blind-test", get(admin::blind_test::get))
        .route("/admin/blind-test/tests", post(admin::blind_test::test))
        .route("/admin/blind-test/rounds", post(admin::blind_test::start))
        .route(
            "/admin/blind-test/rounds/{id}/models/{model_id}/stop",
            post(admin::blind_test::stop_model),
        )
        .route(
            "/admin/blind-test/rounds/{id}/end",
            post(admin::blind_test::end),
        )
        .route(
            "/admin/prompts",
            get(admin::list_prompts).post(admin::create_prompt),
        )
        .route(
            "/admin/prompts/{key}/versions",
            get(admin::list_prompt_versions),
        )
        .route("/admin/prompts/{key}/try", post(admin::try_prompt))
        .route(
            "/admin/core-examples",
            get(admin::list_examples).post(admin::create_example),
        )
        .route(
            "/admin/core-examples/{code}",
            put(admin::update_example).delete(admin::retire_example),
        )
        .route(
            "/admin/core-examples/import",
            post(admin::import_examples).layer(DefaultBodyLimit::max(IMPORT_BODY_LIMIT)),
        )
        .route(
            "/admin/teacher-cases/import",
            post(admin::import_teacher_cases).layer(DefaultBodyLimit::max(IMPORT_BODY_LIMIT)),
        )
        .fallback(api_not_found)
}

async fn api_not_found() -> AppError {
    AppError::not_found("找不到這個 API。")
}

async fn health(State(state): State<AppState>) -> impl IntoResponse {
    let db = crate::db::ping(&state.db).await;
    let status = if db {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        status,
        Json(json!({ "ok": db, "db": db, "commit": running_commit() })),
    )
}

/// Git commit of the running build, so a deployment can be checked against what was pushed.
/// First `BUILD_COMMIT`, baked into the image from the `SOURCE_COMMIT` build argument (see the
/// Dockerfile and README「部署」), then `SOURCE_COMMIT` from the runtime environment.
fn running_commit() -> String {
    commit_from(&[
        std::env::var("BUILD_COMMIT").ok(),
        std::env::var("SOURCE_COMMIT").ok(),
    ])
}

/// The first value that is a commit hash, or "unknown". Placeholders a deployment may pass
/// instead (empty, "unknown", "HEAD") do not hide a later real value.
fn commit_from(candidates: &[Option<String>]) -> String {
    candidates
        .iter()
        .flatten()
        .map(|c| c.trim())
        .find(|c| (7..=64).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_hexdigit()))
        .map_or_else(|| "unknown".to_string(), str::to_string)
}

async fn public_config(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let c = &state.config;
    // The model's name is the PI's to see (the admin page), never the teachers' (the blind comparison, #612).
    let ai = state.ai.active();
    Ok(Json(json!({
        "demo_mode": c.demo_mode,
        "ai_enabled": ai.enabled(),
        "route_choice_enabled": crate::settings::route_choice_enabled(&state.db).await?,
        // 社群: the PI's switch (off: the web shows nothing about it).
        "community_enabled": crate::settings::community_enabled(&state.db).await?,
        // 社群's second switch (notes, links, pictures, 資源); false while 社群 itself is off.
        "community_resources_enabled":
            crate::settings::community_resources_enabled(&state.db).await?,
        // Whether files can be uploaded to the material library (pasting always works).
        "uploads_enabled": state.storage.is_some(),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_baked_commit_comes_first_then_the_runtime_one() {
        let sha = "0123abcd0123abcd0123abcd0123abcd0123abcd";
        let some = |s: &str| Some(s.to_string());
        // Baked into the image at build time: wins over the runtime value.
        assert_eq!(commit_from(&[some(sha), some("89abcdef")]), sha);
        // No build argument (a local `docker build`): the runtime value.
        for baked in [None, some(""), some("  "), some("unknown"), some("HEAD")] {
            assert_eq!(commit_from(&[baked, some(&format!(" {sha}\n"))]), sha);
        }
        // Neither: "unknown".
        assert_eq!(commit_from(&[None, None]), "unknown");
        assert_eq!(commit_from(&[some(""), some("unknown")]), "unknown");
        assert_eq!(commit_from(&[some("HEAD"), some("main")]), "unknown");
        // Short hashes count; anything that is not hex does not.
        assert_eq!(commit_from(&[some("abc1234"), None]), "abc1234");
        assert_eq!(commit_from(&[some("abc123"), some("deadbeefz")]), "unknown");
    }
}
