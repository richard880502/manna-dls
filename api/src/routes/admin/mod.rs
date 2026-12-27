//! Management endpoints. Accounts and roles, platform settings, prompt versions and the
//! teacher-case import are PI-only ([`Capability::Administer`]); the knowledge-base and
//! vocabulary imports, their status and the demo retirement need
//! [`Capability::ManageKnowledge`] (PI or 知識庫管理員).
//! Contract: docs/API.md「Phase 2.0：知識庫與詞彙」and「帳號與角色」.

mod accounts;
pub mod ai_daily_limit;
pub mod ai_model;
pub mod announcements;
pub mod blind_test;
mod core_examples;
mod imports;
mod prompts;
pub mod research_statements;
mod settings;

pub use accounts::{
    assign_google_email, list_accounts, set_disabled, unbind_google, update_account_role,
};
pub use core_examples::{
    create_example, import_examples, list_examples, retire_example, update_example,
};
pub use imports::{
    import_knowledge, import_teacher_cases, import_vocabulary, knowledge_summary,
    retire_demo_knowledge,
};
pub use prompts::{create_prompt, list_prompt_versions, list_prompts, try_prompt};
pub use settings::{get_settings, put_settings};
