use std::sync::Arc;

use async_trait::async_trait;
use futures::StreamExt;
use futures::future::BoxFuture;
use galaxy_agent_core::{
    AgentError, AgentErrorKind, AgentEvent, AgentEventStream, AgentRuntime, ConversationMessage,
    MessageContent, MessageRole, RuntimeCapabilities, RuntimeDescriptor, RuntimeKind, TurnControl,
    TurnRequest, turn_control,
};
use http::{HeaderMap, HeaderValue};
use rig_core::client::CompletionClient;
use rig_core::providers::xai;

use crate::http_client::DiagnosticHttpClient;
use crate::request::build_completion_request;
use crate::stream::start_model_turn;

const XAI_API_BASE: &str = "https://api.x.ai";
const SIGN_IN_REQUIRED: &str =
    "SuperGrok sign-in required. Connect or reconnect SuperGrok in Providers.";

pub type SuperGrokCredentialResolver =
    Arc<dyn Fn() -> BoxFuture<'static, Result<String, String>> + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuperGrokRuntimeConfig {
    pub model: String,
    pub reasoning_effort: Option<String>,
    pub max_output_tokens: Option<u64>,
}

#[derive(Clone)]
pub struct SuperGrokRuntime {
    config: SuperGrokRuntimeConfig,
    descriptor: RuntimeDescriptor,
    credential_resolver: Option<SuperGrokCredentialResolver>,
    #[cfg(test)]
    test_endpoint: Option<String>,
}

impl std::fmt::Debug for SuperGrokRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SuperGrokRuntime")
            .field("config", &self.config)
            .field(
                "has_credential_resolver",
                &self.credential_resolver.is_some(),
            )
            .finish()
    }
}

fn reasoning_additional_params(reasoning_effort: Option<&str>) -> Option<serde_json::Value> {
    reasoning_effort
        .map(|effort| {
            serde_json::json!({
                "store": false,
                "include": ["reasoning.encrypted_content"],
                "reasoning": { "effort": effort }
            })
        })
        .or_else(|| {
            Some(serde_json::json!({
                "store": false,
                "include": ["reasoning.encrypted_content"]
            }))
        })
}

fn galaxy_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Ok(value) = HeaderValue::from_str(concat!("Galaxy/", env!("CARGO_PKG_VERSION"))) {
        headers.insert(http::header::USER_AGENT, value);
    }
    headers
}

fn redact_token(message: String, token: &str) -> String {
    if token.is_empty() {
        message
    } else {
        message.replace(token, "<redacted>")
    }
}

impl SuperGrokRuntime {
    pub fn new(config: SuperGrokRuntimeConfig) -> Self {
        let descriptor = RuntimeDescriptor {
            id: format!("rig-supergrok-subscription:{}", config.model),
            display_name: format!("SuperGrok Subscription / {}", config.model),
            kind: RuntimeKind::Provider,
            capabilities: RuntimeCapabilities::provider(),
        };
        Self {
            config,
            descriptor,
            credential_resolver: None,
            #[cfg(test)]
            test_endpoint: None,
        }
    }

    pub fn with_credential_resolver(mut self, resolver: SuperGrokCredentialResolver) -> Self {
        self.credential_resolver = Some(resolver);
        self
    }

    async fn resolve_token(&self) -> Result<String, AgentError> {
        let resolver = self
            .credential_resolver
            .as_ref()
            .ok_or_else(|| AgentError::new(AgentErrorKind::Authentication, SIGN_IN_REQUIRED))?;
        let token = resolver()
            .await
            .map_err(|message| AgentError::new(AgentErrorKind::Authentication, message))?;
        if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(AgentError::new(
                AgentErrorKind::Authentication,
                "Invalid SuperGrok credentials. Reconnect SuperGrok in Providers.",
            ));
        }
        Ok(token)
    }

    /// Completes a text-only request for callers such as crosscheck reviewers.
    pub async fn complete_text(
        &self,
        system_prompt: String,
        user_prompt: String,
    ) -> Result<String, String> {
        let mut request = TurnRequest::new(
            self.config.model.clone(),
            vec![ConversationMessage {
                role: MessageRole::User,
                content: MessageContent::Text(user_prompt),
            }],
        );
        request.system_prompt = Some(system_prompt);
        request.max_output_tokens = self.config.max_output_tokens;

        let (_sender, control) = turn_control();
        let mut stream = self
            .start_turn(request, control)
            .await
            .map_err(|error| error.to_string())?;
        let mut output = String::new();
        while let Some(event) = stream.next().await {
            match event.map_err(|error| error.to_string())? {
                AgentEvent::TextDelta { text } => output.push_str(&text),
                AgentEvent::ReasoningDelta { .. }
                | AgentEvent::ReasoningCompleted { .. }
                | AgentEvent::TurnStarted { .. }
                | AgentEvent::KeepAlive
                | AgentEvent::ToolCallProgress { .. }
                | AgentEvent::UsageUpdated { .. }
                | AgentEvent::RuntimeActivityUpdated { .. }
                | AgentEvent::ContextUsageUpdated { .. }
                | AgentEvent::UserInputAccepted { .. }
                | AgentEvent::RuntimeNotice { .. }
                | AgentEvent::TurnStopped { .. }
                | AgentEvent::Tool { .. } => {}
            }
        }

        if output.is_empty() {
            return Err("SuperGrok returned an empty response.".to_string());
        }
        Ok(output)
    }
}

#[async_trait]
impl AgentRuntime for SuperGrokRuntime {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    async fn start_turn(
        &self,
        request: TurnRequest,
        control: TurnControl,
    ) -> Result<AgentEventStream, AgentError> {
        let token = self.resolve_token().await?;
        // Never send a subscription token to a profile URL or environment override.
        let mut builder = xai::Client::builder()
            .api_key(token.clone())
            .http_client(DiagnosticHttpClient::new())
            .http_headers(galaxy_headers());
        #[cfg(test)]
        if let Some(endpoint) = &self.test_endpoint {
            builder = builder.base_url(endpoint);
        } else {
            builder = builder.base_url(XAI_API_BASE);
        }
        #[cfg(not(test))]
        {
            builder = builder.base_url(XAI_API_BASE);
        }
        let client = builder
            .build()
            .map_err(|error| AgentError::new(AgentErrorKind::Configuration, error.to_string()))?;
        let model = client.completion_model(&self.config.model);
        let max_output_tokens = request.max_output_tokens.or(self.config.max_output_tokens);
        let additional_params =
            reasoning_additional_params(self.config.reasoning_effort.as_deref());
        let completion_request = build_completion_request(
            request,
            self.config.max_output_tokens,
            true,
            true,
            additional_params,
        )?;

        let stream = start_model_turn(model, completion_request, control, max_output_tokens)
            .await
            .map_err(|error| AgentError::new(error.kind, redact_token(error.message, &token)))?;
        Ok(Box::pin(stream.map(move |event| {
            event.map_err(|error| AgentError::new(error.kind, redact_token(error.message, &token)))
        })))
    }
}

#[cfg(test)]
#[path = "supergrok_tests.rs"]
mod tests;
