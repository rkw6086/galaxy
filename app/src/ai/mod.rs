//! This module should houses all horizontal/cross-cutting AI functionality throughout
//! Warp (including Agent Mode).
//!
//! The side panel Warp AI implementation lives in `super::ai_assistant`.
#[cfg(not(target_family = "wasm"))]
pub(crate) mod acp;
pub(crate) mod active_agent_views_model;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod activity;
pub(crate) mod agent;
pub(crate) mod agent_conversations_model;
pub(crate) mod agent_events;
pub(crate) mod agent_management;
pub(crate) mod agent_tips;
pub(crate) mod ai_document_view;
pub mod ambient_agents;
pub(crate) mod artifact_download;
pub mod artifacts;
pub(crate) mod attachment_utils;
pub mod auth_secret_types;
#[cfg(not(target_family = "wasm"))]
pub mod aws_credentials;
#[cfg(all(not(target_family = "wasm"), feature = "local_fs"))]
pub(crate) mod background_jobs;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod bedrock_credentials;
pub(crate) mod block_context;
pub(crate) mod blocklist;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod chatgpt_auth;
pub(crate) mod claude_oauth;
pub(crate) mod claude_subscription;
#[cfg(any(feature = "local_fs", not(target_family = "wasm")))]
pub(crate) mod codebase_auto_indexing;
pub mod control_code_parser;
pub(crate) mod conversation_details_panel;
pub(crate) mod conversation_navigation;
pub(crate) mod conversation_rename;
pub(crate) mod conversation_status_ui;
pub(crate) mod conversation_utils;
pub(crate) mod crosscheck;
pub(crate) mod custom_model_router_editor;
pub(crate) mod custom_model_routers;
pub(crate) mod document;
#[cfg(not(target_family = "wasm"))]
pub mod geap_credentials;
pub(crate) mod get_relevant_files;
pub mod harness_availability;
pub(crate) mod harness_display;
pub(crate) mod llms;
pub(crate) mod local_harness_setup;
pub(crate) mod metadata_project_rules;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod model_output_logging;
pub mod onboarding;
#[cfg(not(target_family = "wasm"))]
pub mod openai;
pub(crate) mod persisted_workspace;
pub(crate) mod predict;
pub mod provider;
#[cfg(all(not(target_family = "wasm"), feature = "local_fs"))]
pub(crate) mod remote_agent_context;
pub(crate) mod remote_context_files;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod remote_logging;
pub mod request_usage_model;
pub(crate) mod restored_conversations;
pub(crate) mod runtime;
pub(crate) mod skills;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod supergrok_auth;
pub(crate) mod tool_diagnostics;
pub(crate) mod voice;
pub use agent_tips::*;
use galaxyui::AppContext;
pub use request_usage_model::*;
#[cfg(not(target_family = "wasm"))]
pub mod agent_sdk;
pub mod cloud_agent_config;
pub mod cloud_agent_settings;
pub mod cloud_environments;
pub mod connected_self_hosted_workers;
pub mod execution_profiles;
pub mod facts;
pub(crate) mod generate_block_title;
pub(crate) mod generate_code_review_content;
pub(crate) mod grep_query;
pub(crate) mod loading;
pub mod mcp;
pub mod outline;

pub(crate) use ai::paths;

pub fn init(app: &mut AppContext) {
    #[cfg(all(not(target_family = "wasm"), feature = "local_fs"))]
    app.add_singleton_model(background_jobs::BackgroundJobsModel::new);
    #[cfg(not(target_family = "wasm"))]
    app.add_singleton_model(provider::authentication::BedrockAuthentication::new);
    #[cfg(not(target_family = "wasm"))]
    app.add_singleton_model(acp::AcpRuntimeModel::new);
    #[cfg(not(target_family = "wasm"))]
    app.add_singleton_model(chatgpt_auth::ChatGPTAuthModel::new);
    #[cfg(not(target_family = "wasm"))]
    app.add_singleton_model(supergrok_auth::SuperGrokAuthModel::new);
    #[cfg(not(target_family = "wasm"))]
    app.add_singleton_model(claude_oauth::ClaudeOAuthModel::new);
    blocklist::keyboard_navigable_buttons::init(app);
    blocklist::block::number_shortcut_buttons::init(app);
    blocklist::toggleable_items::init(app);
    blocklist::suggested_agent_mode_workflow_modal::init(app);
    blocklist::suggested_rule_modal::init(app);
    ai_document_view::init(app);
    conversation_details_panel::init(app);
    agent_management::init(app);
}
