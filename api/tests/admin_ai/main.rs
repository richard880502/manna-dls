//! Admin, AI model, prompt, call-log, queue and teacher-memory API tests.

#[macro_use]
#[path = "../common/mod.rs"]
mod common;

mod admin_ai_model;
mod admin_ai_model_pin;
mod admin_ai_traffic;
mod admin_prompt_try;
mod admin_prompts;
mod ai_call_log;
mod ai_daily_limit;
mod blind_test;
mod chat_completions_api;
mod class_memory;
mod class_memory_prep;
mod generation_model_pin;
mod memory_acceptance;
mod memory_in_conversation;
mod multi_model;
mod queue;
mod responses_api;
mod teacher_memory;
