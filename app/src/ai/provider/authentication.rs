use std::collections::HashMap;
use std::time::SystemTime;

use ai::api_keys::{
    ApiKeyManager, AwsCredentials, AwsCredentialsRefreshStrategy, AwsCredentialsState,
};
use futures::channel::oneshot;
use futures::future::{BoxFuture, Shared, WeakShared};
use futures::FutureExt;
use galaxyui::{AppContext, Entity, ModelContext, SingletonEntity};
use settings::Setting;

use super::client::{BedrockClientConfig, BedrockError};
use crate::ai::agent::RenderableAIError;
use crate::settings::{AISettings, AISettingsChangedEvent, BedrockAuthMethod};

impl BedrockClientConfig {
    pub(crate) fn from_settings(settings: &AISettings) -> Self {
        Self {
            auth_method: *settings.bedrock_auth_method.value(),
            profile: settings.bedrock_profile.value().clone(),
            region: settings.bedrock_region.value().clone(),
            access_key_id: settings.bedrock_access_key_id.value().clone(),
            secret_access_key: settings.bedrock_secret_access_key.value().clone(),
            session_token: None,
            credentials_expiry: None,
            invocation_model_id: None,
            cross_region_inference: *settings.bedrock_cross_region_inference.value(),
        }
    }

    pub(crate) fn with_model_route(
        mut self,
        model_id: &str,
        models: &[crate::settings::BedrockModelConfig],
    ) -> Self {
        self.invocation_model_id = models
            .iter()
            .find(|model| {
                model.model_id == model_id
                    || model.invocation_model_id == model_id
                    || super::models::foundation_model_id(&model.model_id)
                        == super::models::foundation_model_id(model_id)
            })
            .and_then(|model| {
                (!model.invocation_model_id.is_empty()).then(|| model.invocation_model_id.clone())
            });
        self
    }

    pub(crate) fn with_managed_credentials(
        mut self,
        strategy: &AwsCredentialsRefreshStrategy,
        state: &AwsCredentialsState,
    ) -> Self {
        match strategy {
            AwsCredentialsRefreshStrategy::LocalChain => self,
            AwsCredentialsRefreshStrategy::OidcManaged { region, .. } => {
                self.auth_method = BedrockAuthMethod::StaticKeys;
                self.region.clone_from(region);
                self.access_key_id.clear();
                self.secret_access_key.clear();
                self.session_token = None;
                self.credentials_expiry = None;
                if let AwsCredentialsState::Loaded { credentials, .. } = state {
                    self.access_key_id = credentials.access_key().to_owned();
                    self.secret_access_key = credentials.secret_key().to_owned();
                    self.session_token = credentials.session_token().map(str::to_owned);
                    self.credentials_expiry =
                        Some(credentials.expires_at().unwrap_or(SystemTime::UNIX_EPOCH));
                }
                self
            }
        }
    }
}

pub(crate) fn credentials_are_current(expiry: Option<SystemTime>, now: SystemTime) -> bool {
    expiry.is_none_or(|expiry| expiry > now)
}

pub(crate) fn provider_startup_error(error: &anyhow::Error, model: &str) -> RenderableAIError {
    match error.downcast_ref::<BedrockError>() {
        Some(BedrockError::CredentialsNotConfigured | BedrockError::CredentialsLoadFailed(_)) => {
            RenderableAIError::AwsBedrockCredentialsExpiredOrInvalid {
                model_name: model.to_owned(),
            }
        }
        Some(
            BedrockError::RegionNotConfigured
            | BedrockError::ApiError(_)
            | BedrockError::ModelNotFound(_)
            | BedrockError::AccessDenied(_)
            | BedrockError::Throttling(_)
            | BedrockError::ValidationError(_),
        )
        | None => RenderableAIError::other(error.to_string(), false),
    }
}

pub(crate) fn login_command(configured: &str, profile: &str) -> String {
    if configured != "aws sso login" {
        return configured.to_owned();
    }
    if profile.is_empty() {
        configured.to_owned()
    } else {
        format!("aws sso login --profile {}", shell_words::quote(profile))
    }
}

pub(crate) fn login_command_parts(command: &str) -> Result<Vec<String>, String> {
    let parts = shell_words::split(command)
        .map_err(|_| "AWS login command contains invalid quoting".to_owned())?;
    if parts.is_empty() {
        return Err("AWS login command is not configured".to_owned());
    }
    Ok(parts)
}

#[derive(Clone, PartialEq)]
pub(crate) struct BedrockAuthConnection {
    pub(crate) config: BedrockClientConfig,
    pub(crate) enabled: bool,
    pub(crate) auto_login: bool,
    pub(crate) command: String,
}

impl BedrockAuthConnection {
    pub(crate) fn current(ctx: &AppContext) -> Self {
        let settings = AISettings::as_ref(ctx);
        let config = BedrockClientConfig::from_settings(settings);
        Self {
            command: match config.auth_method {
                BedrockAuthMethod::Sso => login_command(
                    settings.bedrock_auth_refresh_command.value(),
                    &config.profile,
                ),
                BedrockAuthMethod::Profile | BedrockAuthMethod::StaticKeys => String::new(),
            },
            config,
            enabled: *settings.bedrock_enabled.value(),
            auto_login: *settings.bedrock_auto_login.value(),
        }
    }

    fn identity(&self) -> String {
        format!(
            "{:?}:{}:{}:{}",
            self.config.auth_method, self.config.profile, self.config.region, self.command
        )
    }
}

#[derive(Default)]
struct RecoveryAttempts {
    exchanges: HashMap<String, (String, String)>,
}

impl RecoveryAttempts {
    fn begin(
        &mut self,
        conversation: &str,
        exchange: &str,
        connection: &str,
        manual: bool,
    ) -> bool {
        let attempt = (exchange.to_owned(), connection.to_owned());
        if !manual && self.exchanges.get(conversation) == Some(&attempt) {
            return false;
        }
        self.exchanges.insert(conversation.to_owned(), attempt);
        true
    }
}

type LoginTask = BoxFuture<'static, Result<(), String>>;
pub(crate) type SsoLogin = Shared<LoginTask>;

/// Prepare a lazy login for an explicit SSO connection. A successful catalog
/// request never polls this future or launches the configured command.
pub(crate) fn discovery_login(
    config: &BedrockClientConfig,
    automatic: bool,
    command: &str,
    ctx: &mut AppContext,
) -> Option<SsoLogin> {
    if config.auth_method != BedrockAuthMethod::Sso || !automatic {
        return None;
    }
    Some(BedrockAuthentication::handle(ctx).update(ctx, |auth, ctx| {
        auth.sso_login(
            &config.profile,
            login_command(command, &config.profile),
            ctx,
        )
    }))
}

async fn run_login_command(
    profile: String,
    command: String,
    shell_path: BoxFuture<'static, Option<String>>,
) -> Result<(), String> {
    use std::process::Stdio;

    use crate::util::path::{resolve_executable, resolve_executable_in_path};

    let parts = login_command_parts(&command)?;
    let path = tokio::time::timeout(std::time::Duration::from_secs(10), shell_path)
        .await
        .ok()
        .flatten();
    let program = path
        .as_deref()
        .and_then(|path| resolve_executable_in_path(&parts[0], path.as_ref()))
        .or_else(|| resolve_executable(&parts[0]));
    // Finder launches can predate shell initialization and lack both CLI install directories.
    #[cfg(target_os = "macos")]
    let program = program.or_else(|| {
        resolve_executable_in_path(&parts[0], "/opt/homebrew/bin:/usr/local/bin".as_ref())
    });
    let program = program.ok_or_else(|| {
        "AWS login command not found. Install the AWS CLI or set the full executable path in Bedrock settings.".to_owned()
    })?;
    // Use argv, never a shell. The AWS CLI opens the browser for confirmation.
    let mut child = tokio::process::Command::new(program.as_os_str());
    child
        .args(&parts[1..])
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(path) = path {
        child.env("PATH", path);
    }
    if !profile.is_empty() {
        child.env("AWS_PROFILE", profile);
    }
    let status = tokio::time::timeout(std::time::Duration::from_secs(300), child.status())
        .await
        .map_err(|_| {
            "AWS sign-in timed out. Retry and complete sign-in in your browser.".to_owned()
        })?
        .map_err(|error| format!("Failed to start AWS login: {error}"))?;
    if !status.success() {
        return Err(format!("AWS login failed ({status}). Check the SSO profile and login command in Bedrock settings."));
    }
    Ok(())
}

type CredentialResult = Result<AwsCredentials, String>;
type CredentialFuture = Shared<BoxFuture<'static, CredentialResult>>;

#[derive(Default)]
pub(crate) struct BedrockAuthentication {
    attempts: RecoveryAttempts,
    logins: HashMap<(String, String), WeakShared<LoginTask>>,
    active: Vec<(u64, BedrockAuthConnection, CredentialFuture)>,
    generation: u64,
    revision: u64,
}

impl BedrockAuthentication {
    pub(crate) fn new(ctx: &mut ModelContext<Self>) -> Self {
        ctx.subscribe_to_model(&AISettings::handle(ctx), |me, _, event, _| {
            if matches!(
                event,
                AISettingsChangedEvent::BedrockEnabled { .. }
                    | AISettingsChangedEvent::BedrockAuthMethod { .. }
                    | AISettingsChangedEvent::BedrockProfile { .. }
                    | AISettingsChangedEvent::BedrockRegion { .. }
                    | AISettingsChangedEvent::BedrockAuthRefreshCommand { .. }
                    | AISettingsChangedEvent::BedrockAutoLogin { .. }
                    | AISettingsChangedEvent::BedrockCrossRegionInference { .. }
                    | AISettingsChangedEvent::BedrockAccessKeyId { .. }
                    | AISettingsChangedEvent::BedrockSecretAccessKey { .. }
            ) {
                me.revision += 1;
                me.active.clear();
                me.logins.clear();
            }
        });
        Self::default()
    }

    // Catalog checks and failed conversations for the same profile can race.
    // Share one browser flow, without retaining its outcome for a later expiry.
    fn sso_login(
        &mut self,
        profile: &str,
        command: String,
        ctx: &mut ModelContext<Self>,
    ) -> SsoLogin {
        let key = (profile.to_owned(), command);
        self.logins
            .retain(|_, task| task.upgrade().is_some_and(|login| login.peek().is_none()));
        if let Some(login) = self.logins.get(&key).and_then(WeakShared::upgrade) {
            return login;
        }
        #[cfg(feature = "local_tty")]
        let path = {
            use crate::terminal::local_shell::LocalShellState;
            if ctx
                .try_get_singleton_model_as_ref::<LocalShellState>()
                .is_some()
            {
                LocalShellState::handle(ctx)
                    .update(ctx, |state, ctx| state.get_interactive_path_env_var(ctx))
            } else {
                futures::future::ready(None).boxed()
            }
        };
        #[cfg(not(feature = "local_tty"))]
        let path = futures::future::ready(None).boxed();
        let login = run_login_command(key.0.clone(), key.1.clone(), path)
            .boxed()
            .shared();
        if let Some(weak) = login.downgrade() {
            self.logins.insert(key, weak);
        }
        login
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }
    pub(crate) fn recover(
        &mut self,
        conversation: &str,
        exchange: &str,
        manual: bool,
        ctx: &mut ModelContext<Self>,
    ) -> BoxFuture<'static, Result<(), String>> {
        let connection = BedrockAuthConnection::current(ctx);
        if !connection.enabled || (!manual && !connection.auto_login) {
            return Box::pin(async { Err("Automatic AWS login is disabled".to_owned()) });
        }
        if !self
            .attempts
            .begin(conversation, exchange, &connection.identity(), manual)
        {
            return Box::pin(async {
                Err("AWS authentication still failed after recovery. Use Refresh AWS Credentials to retry.".to_owned())
            });
        }
        let strategy = ApiKeyManager::as_ref(ctx).aws_credentials_refresh_strategy();
        if matches!(strategy, AwsCredentialsRefreshStrategy::OidcManaged { .. }) {
            return ApiKeyManager::handle(ctx).update(ctx, |manager, ctx| {
                crate::ai::aws_credentials::refresh_aws_credentials(manager, ctx)
            });
        }
        if connection.config.auth_method == BedrockAuthMethod::StaticKeys {
            return Box::pin(async {
                Err("Update the configured AWS static keys to authenticate.".to_owned())
            });
        }

        let (generation, future) = match self
            .active
            .iter()
            .find(|(_, active, _)| active == &connection)
        {
            Some((generation, _, future)) => (*generation, future.clone()),
            None => {
                self.generation += 1;
                let config = connection.config.clone();
                let login = (config.auth_method == BedrockAuthMethod::Sso)
                    .then(|| self.sso_login(&config.profile, connection.command.clone(), ctx));
                let future = recover_credentials(
                    connection.config.auth_method,
                    // The SDK may still return the credentials AWS just rejected.
                    // A failed SSO request must renew the session before reloading.
                    manual || login.is_some(),
                    move || {
                        let config = config.clone();
                        async move {
                            crate::ai::aws_credentials::load_aws_credentials_from_sdk(&config)
                                .await
                                .map_err(|error| error.to_string())
                        }
                        .boxed()
                    },
                    move || {
                        login
                            .clone()
                            .expect("only SSO uses a login command")
                            .boxed()
                    },
                )
                .boxed()
                .shared();
                self.active
                    .push((self.generation, connection.clone(), future.clone()));
                (self.generation, future)
            }
        };
        let revision = self.revision;
        let (tx, rx) = oneshot::channel();
        let _ = ctx.spawn(future, move |me, result, ctx| {
            me.active.retain(|(active, _, _)| *active != generation);
            if me.revision != revision
                || BedrockAuthConnection::current(ctx) != connection
                || ApiKeyManager::as_ref(ctx).aws_credentials_refresh_strategy() != strategy
            {
                let _ = tx.send(Err(
                    "AWS connection changed during authentication".to_owned()
                ));
                return;
            }
            let outcome = result.as_ref().map(|_| ()).map_err(Clone::clone);
            ApiKeyManager::handle(ctx).update(ctx, |manager, ctx| {
                let state = match result {
                    Ok(credentials) => AwsCredentialsState::Loaded {
                        credentials,
                        loaded_at: SystemTime::now(),
                    },
                    Err(message) => AwsCredentialsState::Failed { message },
                };
                manager.set_aws_credentials_state(state, ctx);
            });
            let _ = tx.send(outcome);
        });
        async move {
            rx.await
                .unwrap_or_else(|_| Err("AWS authentication was interrupted".to_owned()))
        }
        .boxed()
    }
}

async fn recover_credentials(
    auth_method: BedrockAuthMethod,
    login_first: bool,
    load: impl Fn() -> BoxFuture<'static, CredentialResult>,
    login: impl Fn() -> BoxFuture<'static, Result<(), String>>,
) -> CredentialResult {
    match auth_method {
        BedrockAuthMethod::Profile => return load().await,
        BedrockAuthMethod::StaticKeys => {
            return Err("Update the configured AWS static keys to authenticate.".to_owned());
        }
        BedrockAuthMethod::Sso => {}
    }
    if !login_first {
        if let Ok(credentials) = load().await {
            return Ok(credentials);
        }
    }
    login().await?;
    load().await
}

impl Entity for BedrockAuthentication {
    type Event = ();
}

impl SingletonEntity for BedrockAuthentication {}

pub(crate) fn connection_revision(ctx: &AppContext) -> u64 {
    ctx.try_get_singleton_model_as_ref::<BedrockAuthentication>()
        .map_or(0, |authentication| authentication.revision())
}

#[cfg(test)]
#[path = "authentication_tests.rs"]
mod tests;
