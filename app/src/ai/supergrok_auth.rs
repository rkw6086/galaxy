//! SuperGrok device authorization. Only the verification link and short user
//! code leave this module. Galaxy never reads another application's credentials.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use futures::channel::oneshot;
use futures::StreamExt;
use galaxy_agent_rig::SuperGrokCredentialResolver;
use galaxyui::{Entity, ModelContext, SingletonEntity};
use galaxyui_extras::secure_storage::AppContextExt as _;
use instant::Instant;
use url::Url;

// Public device client shared by Grok CLI integrations. Identify Galaxy to xAI
// rather than sending another application's referrer.
const CLIENT: &str = "b1a00492-073a-47ea-816f-4c329264a828";
const SCOPE: &str = "openid profile email offline_access grok-cli:access api:access";
const GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
const AUTH_BASE: &str = "https://auth.x.ai";
const API_BASE: &str = "https://api.x.ai";
const AUTH_STORAGE_KEY: &str = "galaxy.supergrok.oauth";
const SIGN_IN_REQUIRED: &str =
    "SuperGrok sign-in required. Connect or reconnect SuperGrok in Providers.";
const EXPIRED: &str = "The SuperGrok sign-in code expired. Choose Sign in to get a new one.";
const CANCELLED: &str = "SuperGrok sign-in was cancelled or replaced.";
const MANUAL_MODELS: &str =
    "Enter a model ID your plan supports, such as grok-4.6, if discovery does not list it.";
const REFRESH_MARGIN_SECS: i64 = 300;

type Reply = oneshot::Sender<Result<String, String>>;
static RESOLVER: OnceLock<Mutex<Option<async_channel::Sender<Reply>>>> = OnceLock::new();

#[cfg(test)]
static TEST_AUTH_BASE: Mutex<Option<String>> = Mutex::new(None);
#[cfg(test)]
static TEST_API_BASE: Mutex<Option<String>> = Mutex::new(None);
#[cfg(test)]
static FAST_POLL: AtomicBool = AtomicBool::new(false);

/// Current state of the local SuperGrok subscription connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SuperGrokAuthState {
    NotConnected,
    Starting,
    AwaitingDevice {
        user_code: String,
        verification_url: String,
        url: String,
    },
    Connected,
    Failed(String),
}

#[derive(Clone, Debug)]
pub(crate) enum SuperGrokAuthModelEvent {
    StateChanged,
}

/// Coordinates device-code authorization for SuperGrok subscriptions.
pub(crate) struct SuperGrokAuthModel {
    state: SuperGrokAuthState,
    record: Option<AuthRecord>,
    refresh: RefreshCoordinator,
    sign_in_generation: u64,
    sign_in_cancel: Option<Arc<AtomicBool>>,
}

impl SuperGrokAuthModel {
    pub(crate) fn new(ctx: &mut ModelContext<Self>) -> Self {
        let (tx, rx) = async_channel::bounded(64);
        *RESOLVER.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some(tx);
        ctx.spawn_stream_local(rx, |model, reply, ctx| model.resolve(reply, ctx), |_, _| {});
        let record = ctx
            .secure_storage()
            .read_value(AUTH_STORAGE_KEY)
            .ok()
            .and_then(|json| serde_json::from_str::<AuthRecord>(&json).ok())
            .filter(|record| record.access_token().is_ok() || record.can_refresh());
        let state = if record.is_some() {
            SuperGrokAuthState::Connected
        } else {
            SuperGrokAuthState::NotConnected
        };
        Self {
            state,
            record,
            refresh: RefreshCoordinator::default(),
            sign_in_generation: 0,
            sign_in_cancel: None,
        }
    }

    pub(crate) fn state(&self) -> &SuperGrokAuthState {
        &self.state
    }

    fn begin_sign_in(&mut self) -> Option<u64> {
        if matches!(
            self.state,
            SuperGrokAuthState::Starting | SuperGrokAuthState::AwaitingDevice { .. }
        ) {
            return None;
        }
        self.refresh.invalidate();
        self.sign_in_generation += 1;
        Some(self.sign_in_generation)
    }

    /// Starts a fresh xAI device authorization flow.
    pub(crate) fn connect(&mut self, ctx: &mut ModelContext<Self>) -> Option<u64> {
        let generation = self.begin_sign_in()?;
        let cancelled = Arc::new(AtomicBool::new(false));
        self.sign_in_cancel = Some(cancelled.clone());
        self.set_state(SuperGrokAuthState::Starting, ctx);
        let _ = ctx.spawn(
            async move { start_device_login().await },
            move |model, result, ctx| {
                if model.sign_in_generation != generation {
                    return;
                }
                let start = match result {
                    Ok(start) => start,
                    Err(error) => {
                        model.fail(error, ctx);
                        return;
                    }
                };
                model.set_state(
                    SuperGrokAuthState::AwaitingDevice {
                        user_code: start.user_code.clone(),
                        verification_url: start.verification_url.clone(),
                        url: start.url.clone(),
                    },
                    ctx,
                );
                ctx.open_url(&start.url);
                let poll_cancel = cancelled.clone();
                let _ = ctx.spawn(
                    async move { poll_device_login(start, poll_cancel).await },
                    move |model, result, ctx| {
                        if model.sign_in_generation != generation {
                            return;
                        }
                        match result.and_then(|record| {
                            save_auth_record(&record, ctx)?;
                            Ok(record)
                        }) {
                            Ok(record) => {
                                model.record = Some(record);
                                model.sign_in_cancel = None;
                                model.set_state(SuperGrokAuthState::Connected, ctx);
                            }
                            Err(error) => model.fail(error, ctx),
                        }
                    },
                );
            },
        );
        Some(generation)
    }

    pub(crate) fn pending_sign_in(&self) -> Option<u64> {
        self.sign_in_cancel
            .as_ref()
            .map(|_| self.sign_in_generation)
    }

    fn fail(&mut self, error: String, ctx: &mut ModelContext<Self>) {
        if let Some(cancelled) = self.sign_in_cancel.take() {
            cancelled.store(true, Ordering::SeqCst);
        }
        self.set_state(SuperGrokAuthState::Failed(error), ctx);
    }

    fn set_state(&mut self, state: SuperGrokAuthState, ctx: &mut ModelContext<Self>) {
        if self.state != state {
            self.state = state;
            ctx.emit(SuperGrokAuthModelEvent::StateChanged);
        }
    }

    pub(crate) fn cancel_sign_in(&mut self, generation: u64, ctx: &mut ModelContext<Self>) {
        if self.sign_in_generation != generation {
            return;
        }
        if let Some(cancelled) = self.sign_in_cancel.take() {
            cancelled.store(true, Ordering::SeqCst);
            self.sign_in_generation += 1;
            self.refresh.invalidate();
            let state = if self
                .record
                .as_ref()
                .is_some_and(|record| record.access_token().is_ok() || record.can_refresh())
            {
                SuperGrokAuthState::Connected
            } else {
                SuperGrokAuthState::NotConnected
            };
            self.set_state(state, ctx);
        }
    }

    pub(crate) fn disconnect(&mut self, ctx: &mut ModelContext<Self>) {
        if let Some(cancelled) = self.sign_in_cancel.take() {
            cancelled.store(true, Ordering::SeqCst);
        }
        self.sign_in_generation += 1;
        self.refresh.invalidate();
        if let Some(refresh) = self
            .record
            .as_ref()
            .and_then(|record| record.refresh_token.clone())
        {
            let _ = ctx.spawn(
                async move { revoke_refresh_token(&refresh).await },
                |_, _, _| {},
            );
        }
        self.record = None;
        if save_auth_record(&AuthRecord::default(), ctx).is_err() {
            log::warn!("[supergrok/auth] Could not clear stored SuperGrok credentials");
        }
        self.set_state(SuperGrokAuthState::NotConnected, ctx);
    }

    fn resolve(&mut self, reply: Reply, ctx: &mut ModelContext<Self>) {
        if reply.is_canceled() {
            return;
        }
        if matches!(
            self.state,
            SuperGrokAuthState::Starting | SuperGrokAuthState::AwaitingDevice { .. }
        ) {
            let _ = reply.send(Err("SuperGrok sign-in is in progress.".to_owned()));
            return;
        }
        let Some(record) = self.record.as_ref() else {
            let _ = reply.send(Err(SIGN_IN_REQUIRED.to_owned()));
            return;
        };
        if let Ok(token) = record.usable_access_token(now()) {
            let _ = reply.send(Ok(token));
            return;
        }
        if !record.can_refresh() {
            let _ = reply.send(Err(SIGN_IN_REQUIRED.to_owned()));
            self.fail(SIGN_IN_REQUIRED.to_owned(), ctx);
            return;
        }
        let record = record.clone();
        let Some(generation) = self.refresh.begin(reply) else {
            return;
        };
        let _ = ctx.spawn(
            async move { refresh_tokens(&record).await },
            move |model, result, ctx| {
                let completed = model
                    .refresh
                    .complete(generation, result, |record| save_auth_record(record, ctx));
                match completed {
                    None => {}
                    Some(Ok(record)) => {
                        model.record = Some(record);
                        model.set_state(SuperGrokAuthState::Connected, ctx);
                    }
                    Some(Err(error)) => {
                        if error.reauthenticate {
                            model.record = None;
                            if save_auth_record(&AuthRecord::default(), ctx).is_err() {
                                log::warn!(
                                    "[supergrok/auth] Could not persist reconnect-required state"
                                );
                            }
                        }
                        model.fail(error.message, ctx);
                    }
                }
            },
        );
    }
}

impl Entity for SuperGrokAuthModel {
    type Event = SuperGrokAuthModelEvent;
}

impl SingletonEntity for SuperGrokAuthModel {}

pub(crate) fn credential_resolver() -> SuperGrokCredentialResolver {
    Arc::new(|| Box::pin(load_or_refresh_access_token()))
}

pub(crate) async fn load_or_refresh_access_token() -> Result<String, String> {
    let (tx, rx) = oneshot::channel();
    RESOLVER
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap()
        .as_ref()
        .ok_or("SuperGrok authorization service is unavailable.")?
        .try_send(tx)
        .map_err(|_| "SuperGrok authorization service is busy or unavailable.")?;
    match futures::future::select(
        Box::pin(rx),
        Box::pin(async_io::Timer::after(Duration::from_secs(35))),
    )
    .await
    {
        futures::future::Either::Left((result, _)) => {
            result.map_err(|_| "SuperGrok authorization service stopped.".to_owned())?
        }
        futures::future::Either::Right(_) => {
            Err("SuperGrok credential refresh timed out. Retry or sign in again.".to_owned())
        }
    }
}

#[derive(Clone, Debug)]
struct AuthFailure {
    message: String,
    reauthenticate: bool,
}

#[derive(Default)]
struct RefreshCoordinator {
    generation: u64,
    active: Option<(u64, Vec<Reply>)>,
}

impl RefreshCoordinator {
    fn begin(&mut self, reply: Reply) -> Option<u64> {
        if let Some((_, replies)) = &mut self.active {
            replies.push(reply);
            return None;
        }
        self.generation += 1;
        self.active = Some((self.generation, vec![reply]));
        Some(self.generation)
    }

    fn invalidate(&mut self) {
        self.generation += 1;
        if let Some((_, replies)) = self.active.take() {
            for reply in replies {
                let _ = reply.send(Err(
                    "SuperGrok session was replaced. Please sign in again.".to_owned()
                ));
            }
        }
    }

    fn complete(
        &mut self,
        generation: u64,
        result: Result<AuthRecord, AuthFailure>,
        persist: impl FnOnce(&AuthRecord) -> Result<(), String>,
    ) -> Option<Result<AuthRecord, AuthFailure>> {
        if self
            .active
            .as_ref()
            .is_none_or(|(active, _)| *active != generation)
        {
            return None;
        }
        let (_, replies) = self.active.take()?;
        let result = result.and_then(|record| {
            let token = record.access_token().map_err(|message| AuthFailure {
                message,
                reauthenticate: true,
            })?;
            persist(&record).map_err(|_| AuthFailure {
                message:
                    "Could not securely save refreshed SuperGrok credentials. Please sign in again."
                        .to_owned(),
                reauthenticate: true,
            })?;
            Ok((record, token))
        });
        for reply in replies {
            let response = result
                .as_ref()
                .map(|(_, token)| token.clone())
                .map_err(|error| error.message.clone());
            let _ = reply.send(response);
        }
        Some(result.map(|(record, _)| record))
    }
}

#[derive(Clone)]
pub(crate) struct DeviceLoginStart {
    pub(crate) url: String,
    pub(crate) user_code: String,
    pub(crate) verification_url: String,
    expires_in_seconds: u64,
    interval: u64,
    device_code: String,
}

impl std::fmt::Debug for DeviceLoginStart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceLoginStart")
            .field("url", &self.url)
            .field("user_code", &self.user_code)
            .field("verification_url", &self.verification_url)
            .field("expires_in_seconds", &self.expires_in_seconds)
            .field("device_code", &"<redacted>")
            .finish()
    }
}

#[derive(serde::Deserialize)]
struct DeviceResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    verification_uri_complete: Option<String>,
    expires_in: Option<u64>,
    interval: Option<u64>,
}

fn verification_link(value: &str) -> Result<String, String> {
    let url = Url::parse(value).map_err(|_| "Invalid xAI sign-in link.")?;
    if url.scheme() != "https"
        || !matches!(url.host_str(), Some("accounts.x.ai" | "auth.x.ai"))
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || value.len() > 4096
    {
        return Err("Unexpected xAI sign-in link. Try again.".into());
    }
    Ok(url.into())
}

fn device_login_start(device: DeviceResponse) -> Result<DeviceLoginStart, String> {
    if device.user_code.is_empty()
        || device.user_code.len() > 128
        || !device.user_code.bytes().all(|c| c.is_ascii_graphic())
        || device.device_code.is_empty()
        || device.device_code.len() > 32768
    {
        return Err("xAI did not return a valid sign-in code.".into());
    }
    let verification_url = verification_link(&device.verification_uri)?;
    let url = match &device.verification_uri_complete {
        Some(link) => verification_link(link)?,
        None => verification_url.clone(),
    };
    Ok(DeviceLoginStart {
        url,
        user_code: device.user_code,
        verification_url,
        expires_in_seconds: device
            .expires_in
            .filter(|&s| s > 0)
            .unwrap_or(300)
            .min(3600),
        interval: device.interval.filter(|&s| s > 0).unwrap_or(5),
        device_code: device.device_code,
    })
}

fn auth_base() -> String {
    #[cfg(test)]
    if let Some(base) = TEST_AUTH_BASE.lock().unwrap().clone() {
        return base;
    }
    AUTH_BASE.to_owned()
}

fn api_base() -> String {
    #[cfg(test)]
    if let Some(base) = TEST_API_BASE.lock().unwrap().clone() {
        return base;
    }
    API_BASE.to_owned()
}

fn user_agent() -> String {
    format!("Galaxy/{}", env!("CARGO_PKG_VERSION"))
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(user_agent())
        .build()
        .map_err(|_| "Could not create the SuperGrok authorization client.".to_owned())
}

async fn start_device_login() -> Result<DeviceLoginStart, String> {
    let client = http_client()?;
    let response = client
        .post(format!("{}/oauth2/device/code", auth_base()))
        .header(reqwest::header::ACCEPT, "application/json")
        .form(&[
            ("client_id", CLIENT),
            ("scope", SCOPE),
            ("referrer", "galaxy"),
        ])
        .send()
        .await
        .map_err(|_| "Could not reach xAI for sign-in. Try again.".to_owned())?;
    if !response.status().is_success() {
        return Err(format!(
            "xAI could not start device sign-in (HTTP {}). Try again later.",
            response.status().as_u16()
        ));
    }
    let body = read_bounded(response, 128 * 1024).await?;
    let device: DeviceResponse = serde_json::from_slice(&body)
        .map_err(|_| "xAI returned an incomplete sign-in request.".to_owned())?;
    device_login_start(device)
}

async fn poll_device_login(
    start: DeviceLoginStart,
    cancelled: Arc<AtomicBool>,
) -> Result<AuthRecord, String> {
    let deadline = now().saturating_add(start.expires_in_seconds as i64);
    let mut delay = start.interval.saturating_add(poll_margin());
    loop {
        if cancelled.load(Ordering::SeqCst) {
            return Err(CANCELLED.to_owned());
        }
        if now() >= deadline {
            return Err(EXPIRED.to_owned());
        }
        sleep_or_cancel(Duration::from_secs(delay.min(3600)), &cancelled).await?;
        if cancelled.load(Ordering::SeqCst) {
            return Err(CANCELLED.to_owned());
        }
        if now() >= deadline {
            return Err(EXPIRED.to_owned());
        }
        let client = http_client()?;
        let response = match client
            .post(format!("{}/oauth2/token", auth_base()))
            .header(reqwest::header::ACCEPT, "application/json")
            .form(&[
                ("grant_type", GRANT),
                ("client_id", CLIENT),
                ("device_code", start.device_code.as_str()),
            ])
            .send()
            .await
        {
            Ok(response) => response,
            Err(error) if error.is_timeout() || error.is_connect() => {
                delay = delay.saturating_mul(2);
                continue;
            }
            Err(_) => return Err("Could not reach xAI to finish sign-in. Try again.".to_owned()),
        };
        let status = response.status();
        if status.is_success() {
            let body = read_bounded(response, 128 * 1024).await?;
            return record_from_token_bytes(&body, None, now()).map_err(|error| error.message);
        }
        if status.as_u16() == 429 || status.is_server_error() {
            let retry = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            delay = delay.saturating_add(5).max(retry);
            continue;
        }
        let body = read_bounded(response, 128 * 1024).await?;
        let parsed = serde_json::from_slice::<serde_json::Value>(&body).unwrap_or_default();
        match parsed["error"].as_str() {
            Some("authorization_pending") => {}
            Some("slow_down") => delay = delay.saturating_add(5),
            Some("access_denied" | "authorization_denied") => {
                return Err("SuperGrok sign-in was denied. Choose Sign in to try again.".to_owned());
            }
            Some("expired_token") => return Err(EXPIRED.to_owned()),
            _ => {
                return Err(format!(
                    "xAI could not finish sign-in (HTTP {}). Try signing in again.",
                    status.as_u16()
                ));
            }
        }
    }
}

fn poll_margin() -> u64 {
    #[cfg(test)]
    if FAST_POLL.load(Ordering::SeqCst) {
        return 0;
    }
    3
}

async fn sleep_or_cancel(duration: Duration, cancelled: &AtomicBool) -> Result<(), String> {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        if cancelled.load(Ordering::SeqCst) {
            return Err(CANCELLED.to_owned());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        async_io::Timer::after(remaining.min(Duration::from_millis(50))).await;
    }
    Ok(())
}

async fn refresh_tokens(previous: &AuthRecord) -> Result<AuthRecord, AuthFailure> {
    let refresh_token = previous
        .refresh_token
        .as_deref()
        .filter(|token| !token.trim().is_empty())
        .ok_or_else(|| AuthFailure {
            message: SIGN_IN_REQUIRED.to_owned(),
            reauthenticate: true,
        })?;
    let client = http_client().map_err(|message| AuthFailure {
        message,
        reauthenticate: false,
    })?;
    let response = client
        .post(format!("{}/oauth2/token", auth_base()))
        .header(reqwest::header::ACCEPT, "application/json")
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", CLIENT),
            ("refresh_token", refresh_token),
        ])
        .send()
        .await
        .map_err(|_| AuthFailure {
            message: "SuperGrok authorization request failed. Retry the connection.".to_owned(),
            reauthenticate: false,
        })?;
    let status = response.status().as_u16();
    let body = read_bounded(response, 64 * 1024)
        .await
        .map_err(|message| AuthFailure {
            message,
            reauthenticate: (200..300).contains(&status),
        })?;
    if (200..300).contains(&status) {
        return record_from_token_bytes(&body, Some(previous), now());
    }
    parse_refresh_error(status, &body)
}

fn parse_refresh_error(status: u16, bytes: &[u8]) -> Result<AuthRecord, AuthFailure> {
    let body = serde_json::from_slice::<serde_json::Value>(bytes).unwrap_or_default();
    let code = body.get("error").and_then(|error| {
        error
            .as_str()
            .or_else(|| error.get("code").and_then(|code| code.as_str()))
    });
    let reauthenticate = matches!(status, 401 | 403)
        || (status == 400
            && matches!(
                code,
                Some(
                    "invalid_grant"
                        | "refresh_token_reused"
                        | "refresh_token_expired"
                        | "refresh_token_invalid"
                )
            ));
    let message = if reauthenticate {
        format!(
            "SuperGrok authorization expired or was rejected (HTTP {status}). Please sign in again."
        )
    } else {
        format!("SuperGrok authorization failed (HTTP {status}). Retry the connection.")
    };
    Err(AuthFailure {
        message,
        reauthenticate,
    })
}

async fn revoke_refresh_token(refresh: &str) {
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(user_agent())
        .build()
    else {
        return;
    };
    let _ = client
        .post(format!("{}/oauth2/revoke", auth_base()))
        .form(&[
            ("token", refresh),
            ("token_type_hint", "refresh_token"),
            ("client_id", CLIENT),
        ])
        .send()
        .await;
}

pub(crate) async fn discover_models() -> Result<Vec<crate::settings::OpenAIModelConfig>, String> {
    let token = load_or_refresh_access_token().await?;
    discover_models_with_token(&token).await
}

pub(crate) async fn discover_models_with_token(
    token: &str,
) -> Result<Vec<crate::settings::OpenAIModelConfig>, String> {
    let client = http_client()?;
    for path in ["/v1/language-models", "/v1/models"] {
        let response = client
            .get(format!("{}{path}", api_base()))
            .header(reqwest::header::ACCEPT, "application/json")
            .bearer_auth(token)
            .send()
            .await
            .map_err(|_| "Could not reach the xAI model catalog. Try again.".to_owned())?;
        match response.status().as_u16() {
            401 | 403..=405 if path == "/v1/language-models" => continue,
            401 => {
                return Err(format!(
                    "xAI declined to list models for this session. {MANUAL_MODELS} If chat also fails, disconnect and sign in again."
                ));
            }
            429 => return Err("xAI model discovery is rate limited. Try again later.".into()),
            code if !response.status().is_success() => {
                return Err(format!(
                    "xAI model discovery returned HTTP {code}. {MANUAL_MODELS}"
                ));
            }
            _ => {}
        }
        let body = read_bounded(response, 2 * 1024 * 1024).await?;
        let parsed = serde_json::from_slice::<serde_json::Value>(&body)
            .map_err(|_| "xAI returned an invalid model catalog.".to_owned())?;
        let models = model_ids(&parsed);
        if !models.is_empty() {
            return Ok(models
                .into_iter()
                .map(|model_id| crate::settings::OpenAIModelConfig {
                    display_name: model_id.clone(),
                    model_id,
                    vision_supported: true,
                    context_size: 256_000,
                    max_input_tokens: None,
                    default_context_size: None,
                    max_output_tokens: None,
                    provider: Some("xai".to_string()),
                    supports_system_messages: Some(true),
                    capability_overrides: std::collections::HashMap::new(),
                    reasoning_efforts: Vec::new(),
                    enabled: true,
                })
                .collect());
        }
    }
    Err(format!(
        "xAI did not list any Grok chat models. {MANUAL_MODELS}"
    ))
}

pub(crate) fn manual_model(model_id: &str) -> Option<crate::settings::OpenAIModelConfig> {
    let model_id = model_id.trim();
    if model_id.is_empty()
        || model_id.len() > 128
        || !model_id.bytes().all(|byte| byte.is_ascii_graphic())
    {
        return None;
    }
    Some(crate::settings::OpenAIModelConfig {
        model_id: model_id.to_owned(),
        display_name: model_id.to_owned(),
        vision_supported: true,
        context_size: 256_000,
        max_input_tokens: None,
        default_context_size: None,
        max_output_tokens: None,
        provider: Some("xai".to_string()),
        supports_system_messages: Some(true),
        capability_overrides: std::collections::HashMap::new(),
        reasoning_efforts: Vec::new(),
        enabled: true,
    })
}

fn model_ids(body: &serde_json::Value) -> Vec<String> {
    let mut models: Vec<_> = body
        .get("models")
        .or_else(|| body.get("data"))
        .and_then(|list| list.as_array())
        .into_iter()
        .flatten()
        .filter(|item| {
            item["output_modalities"]
                .as_array()
                .is_none_or(|outputs| outputs.iter().any(|value| value == "text"))
        })
        .filter_map(|item| item["id"].as_str())
        .filter(|id| {
            id.starts_with("grok-")
                && id.len() <= 128
                && id.bytes().all(|byte| byte.is_ascii_graphic())
                && ![
                    "image",
                    "imagine",
                    "video",
                    "voice",
                    "audio",
                    "tts",
                    "stt",
                    "realtime",
                    "embedding",
                    "transcribe",
                ]
                .iter()
                .any(|needle| id.contains(needle))
        })
        .map(str::to_owned)
        .collect();
    models.sort();
    models.dedup();
    models
}

fn record_from_token_bytes(
    bytes: &[u8],
    previous: Option<&AuthRecord>,
    now: i64,
) -> Result<AuthRecord, AuthFailure> {
    let mut data: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| AuthFailure {
        message: "xAI returned invalid credentials. Please sign in again.".to_owned(),
        reauthenticate: true,
    })?;
    if let Some(token) = data["access_token"].as_str() {
        if data["expires_in"].as_u64().unwrap_or(0) == 0
            && decode_jwt_claims(token)["exp"].as_u64().is_none()
        {
            data["expires_in"] = serde_json::json!(3600);
        }
    }
    record_from_json(&data, previous, now)
}

fn record_from_json(
    data: &serde_json::Value,
    previous: Option<&AuthRecord>,
    now: i64,
) -> Result<AuthRecord, AuthFailure> {
    let access_token = data["access_token"]
        .as_str()
        .filter(|token| !token.is_empty() && token.len() <= 32768)
        .ok_or_else(|| AuthFailure {
            message: "xAI did not return a valid access token.".to_owned(),
            reauthenticate: true,
        })?
        .to_owned();
    if access_token.chars().any(char::is_control) {
        return Err(AuthFailure {
            message: "xAI returned an invalid access token.".to_owned(),
            reauthenticate: true,
        });
    }
    let expires_at = data["expires_in"]
        .as_u64()
        .filter(|seconds| *seconds > 0)
        .and_then(|seconds| i64::try_from(seconds).ok())
        .map(|seconds| now.saturating_add(seconds))
        .or_else(|| extract_expiration_timestamp(&access_token));
    let refresh_token = data["refresh_token"]
        .as_str()
        .filter(|token| !token.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| previous.and_then(|record| record.refresh_token.clone()));
    if refresh_token.is_none() {
        return Err(AuthFailure {
            message: "xAI did not grant offline access. Sign in again to connect SuperGrok."
                .to_owned(),
            reauthenticate: true,
        });
    }
    Ok(AuthRecord {
        access_token: Some(access_token),
        refresh_token,
        expires_at,
    })
}

async fn read_bounded(response: reqwest::Response, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk =
            chunk.map_err(|_| "Could not read the xAI authorization response.".to_owned())?;
        if bytes.len().saturating_add(chunk.len()) > limit {
            return Err("xAI returned an oversized response.".to_owned());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn save_auth_record(record: &AuthRecord, ctx: &galaxyui::AppContext) -> Result<(), String> {
    let json = serde_json::to_string(record)
        .map_err(|_| "Could not encode SuperGrok credentials.".to_owned())?;
    ctx.secure_storage()
        .write_value_with_owner_only_fallback(AUTH_STORAGE_KEY, &json)
        .map_err(|_| {
            "Could not securely save SuperGrok credentials. Please sign in again.".to_owned()
        })
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

fn extract_expiration_timestamp(token: &str) -> Option<i64> {
    decode_jwt_claims(token)
        .get("exp")
        .and_then(|value| value.as_i64().or_else(|| value.as_u64().map(|n| n as i64)))
}

fn decode_jwt_claims(token: &str) -> serde_json::Value {
    let payload = token.split('.').nth(1).unwrap_or_default();
    URL_SAFE_NO_PAD
        .decode(payload.as_bytes())
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .unwrap_or(serde_json::Value::Null)
}

#[derive(Clone, Default, serde::Deserialize, serde::Serialize)]
struct AuthRecord {
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_at: Option<i64>,
}

impl std::fmt::Debug for AuthRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SuperGrokAuthRecord")
            .field("credentials", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

impl AuthRecord {
    fn can_refresh(&self) -> bool {
        self.refresh_token
            .as_deref()
            .is_some_and(|token| !token.trim().is_empty())
    }

    fn access_token(&self) -> Result<String, String> {
        self.access_token
            .as_deref()
            .filter(|token| !token.trim().is_empty())
            .map(ToOwned::to_owned)
            .ok_or_else(|| SIGN_IN_REQUIRED.to_owned())
    }

    fn usable_access_token(&self, now: i64) -> Result<String, String> {
        let expiry = self.expires_at.or_else(|| {
            self.access_token
                .as_deref()
                .and_then(extract_expiration_timestamp)
        });
        if expiry.is_none_or(|expiry| now >= expiry.saturating_sub(REFRESH_MARGIN_SECS)) {
            return Err(SIGN_IN_REQUIRED.to_owned());
        }
        self.access_token()
    }
}

#[cfg(test)]
pub(crate) fn set_test_bases(auth: Option<String>, api: Option<String>) {
    *TEST_AUTH_BASE.lock().unwrap() = auth;
    *TEST_API_BASE.lock().unwrap() = api;
}

#[cfg(test)]
pub(crate) fn set_fast_poll(enabled: bool) {
    FAST_POLL.store(enabled, Ordering::SeqCst);
}

#[cfg(test)]
#[path = "supergrok_auth_tests.rs"]
mod tests;
