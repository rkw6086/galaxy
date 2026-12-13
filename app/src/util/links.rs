//! Public Galaxy documentation and support destinations.

pub const USER_DOCS_URL: &str = "https://github.com/rkw6086/galaxy/wiki/Home";
pub const TROUBLESHOOTING: &str = "https://github.com/rkw6086/galaxy/wiki/Troubleshooting";
pub const HOSTED_FEATURES: &str =
    "https://github.com/rkw6086/galaxy/wiki/Troubleshooting#docker-and-hosted-environments";
pub const REPORTING_ISSUES: &str =
    "https://github.com/rkw6086/galaxy/wiki/Troubleshooting#reporting-a-problem";
pub const DATA_AND_PRIVACY: &str = "https://github.com/rkw6086/galaxy/wiki/Data-and-Privacy";
pub const CREDENTIALS: &str = "https://github.com/rkw6086/galaxy/wiki/Data-and-Privacy#credentials";
pub const INSTALLATION: &str = "https://github.com/rkw6086/galaxy/wiki/Installation-and-Updates";
pub const UPDATES: &str =
    "https://github.com/rkw6086/galaxy/wiki/Installation-and-Updates#update-galaxy";
pub const TERMINAL: &str = "https://github.com/rkw6086/galaxy/wiki/Terminal-and-Workspace";
pub const FIND_ACTION: &str =
    "https://github.com/rkw6086/galaxy/wiki/Terminal-and-Workspace#find-an-action";
pub const TABS_AND_PANES: &str =
    "https://github.com/rkw6086/galaxy/wiki/Terminal-and-Workspace#tabs-panes-and-projects";
pub const TERMINAL_CONTEXT: &str = "https://github.com/rkw6086/galaxy/wiki/Terminal-and-Workspace#terminal-blocks-and-agent-context";
pub const APPEARANCE: &str =
    "https://github.com/rkw6086/galaxy/wiki/Terminal-and-Workspace#appearance-and-shell-behavior";
pub const LAUNCH_CONFIGS: &str = "https://github.com/rkw6086/galaxy/wiki/Terminal-and-Workspace#launch-configurations-and-workflows";
pub const PROVIDERS: &str =
    "https://github.com/rkw6086/galaxy/wiki/Providers-and-Models#add-a-connection";
pub const PROFILES: &str = "https://github.com/rkw6086/galaxy/wiki/Profiles-Permissions-and-Tools";
pub const PERMISSIONS: &str =
    "https://github.com/rkw6086/galaxy/wiki/Profiles-Permissions-and-Tools#permission-modes";
pub const RULES_AND_PLANS: &str =
    "https://github.com/rkw6086/galaxy/wiki/Profiles-Permissions-and-Tools#rules-skills-and-plans";
pub const MCP: &str =
    "https://github.com/rkw6086/galaxy/wiki/Profiles-Permissions-and-Tools#mcp-connections";
pub const BACKGROUND_COMMANDS: &str =
    "https://github.com/rkw6086/galaxy/wiki/Profiles-Permissions-and-Tools#background-commands";
pub const MODEL_RESTRICTIONS: &str = "https://github.com/rkw6086/galaxy/wiki/Profiles-Permissions-and-Tools#model-and-provider-restrictions";
pub const GITHUB_ISSUES_URL: &str = "https://github.com/rkw6086/galaxy/issues";
pub const FEEDBACK_URL: &str = "https://github.com/rkw6086/galaxy/issues/new/choose";
pub const CHANGELOG: &str = "https://github.com/rkw6086/galaxy/blob/master/CHANGELOG.md";

/// Old transcripts store relative documentation paths. Only open known Galaxy destinations.
pub fn documentation_for_citation(path: &str) -> &'static str {
    match path.trim_start_matches('/').split('/').next() {
        Some("terminal" | "code") => TERMINAL,
        Some("agent-platform") => PROFILES,
        Some("support-and-community" | "support-and-billing") => TROUBLESHOOTING,
        Some("changelog") => CHANGELOG,
        _ => USER_DOCS_URL,
    }
}
