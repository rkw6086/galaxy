use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use futures::TryStreamExt;
use galaxy_agent_core::{
    AgentEvent, ConversationMessage, MessageContent, MessageRole, StopReason, ToolDefinition,
    ToolEvent, turn_control,
};
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

use super::*;

const MODEL: &str = "grok-4.6";

fn prompt() -> TurnRequest {
    TurnRequest::new(
        MODEL,
        vec![ConversationMessage {
            role: MessageRole::User,
            content: MessageContent::Text("Find the release".into()),
        }],
    )
}

async fn exchange(
    runtime: &SuperGrokRuntime,
    listener: &TcpListener,
    request: TurnRequest,
    reply: &str,
) -> (
    String,
    serde_json::Value,
    Result<Vec<AgentEvent>, AgentError>,
) {
    let server = async {
        let (socket, _) = listener.accept().await.unwrap();
        let mut reader = BufReader::new(socket);
        let mut headers = String::new();
        while reader.read_line(&mut headers).await.unwrap() > 0 && !headers.ends_with("\r\n\r\n") {}
        let headers = headers.to_ascii_lowercase();
        let size = headers
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .unwrap()
            .parse::<usize>()
            .unwrap();
        let mut body = vec![0; size];
        reader.read_exact(&mut body).await.unwrap();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
            reply.len()
        );
        reader
            .into_inner()
            .write_all(response.as_bytes())
            .await
            .unwrap();
        (headers, serde_json::from_slice(&body).unwrap())
    };
    let client = async {
        let (_sender, control) = turn_control();
        runtime
            .start_turn(request, control)
            .await
            .unwrap()
            .try_collect()
            .await
    };
    let ((headers, body), events) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(server, client)
    })
    .await
    .unwrap();
    (headers, body, events)
}

#[test]
fn runtime_descriptor_identifies_supergrok_subscription() {
    let runtime = SuperGrokRuntime::new(SuperGrokRuntimeConfig {
        model: MODEL.to_string(),
        reasoning_effort: Some("high".to_string()),
        max_output_tokens: None,
    });
    assert_eq!(
        runtime.descriptor().id,
        "rig-supergrok-subscription:grok-4.6"
    );
}

#[tokio::test]
async fn xai_streams_text_and_tools_and_resolves_credentials_again_on_followup() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let count = AtomicUsize::new(1);
    let mut runtime = SuperGrokRuntime::new(SuperGrokRuntimeConfig {
        model: MODEL.to_string(),
        reasoning_effort: None,
        max_output_tokens: None,
    })
    .with_credential_resolver(Arc::new(move || {
        let n = count.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move { Ok(format!("token-{n}")) })
    }));
    runtime.test_endpoint = Some(format!("http://{}", listener.local_addr().unwrap()));
    let mut request = prompt();
    request.system_prompt = Some("Use lookup.".into());
    request.tools.push(ToolDefinition {
        name: "lookup".into(),
        description: "Find a release".into(),
        input_schema: json!({"type":"object","properties":{"id":{"type":"integer"}}}),
    });
    let reply = r#"data: {"type":"response.output_text.delta","item_id":"msg_1","output_index":0,"content_index":0,"sequence_number":1,"delta":"Checking."}

data: {"type":"response.output_item.done","output_index":1,"sequence_number":2,"item":{"type":"function_call","id":"fc_1","name":"lookup","arguments":"{\"id\":5}","call_id":"call_1","status":"completed"}}

data: {"type":"response.completed","sequence_number":3,"response":{"id":"resp_1","object":"response","created_at":1,"status":"completed","error":null,"incomplete_details":null,"instructions":null,"max_output_tokens":null,"model":"grok-4.6","usage":{"input_tokens":4,"input_tokens_details":{"cached_tokens":0},"output_tokens":8,"output_tokens_details":{"reasoning_tokens":0},"total_tokens":12},"output":[],"tools":[]}}

data: [DONE]

"#;
    let (headers, body, events) = exchange(&runtime, &listener, request.clone(), reply).await;
    assert!(headers.starts_with("post /v1/responses "));
    assert!(headers.contains("authorization: bearer token-1\r\n"));
    assert!(headers.contains("user-agent: galaxy/"));
    assert!(!headers.contains("solar"));
    assert_eq!(body["model"], MODEL);
    assert_eq!(body["stream"], true);
    assert_eq!(body["store"], false);
    assert_eq!(body["include"], json!(["reasoning.encrypted_content"]));
    assert_eq!(body["tools"][0]["name"], "lookup");
    let events = events.unwrap();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, AgentEvent::TextDelta { text } if text == "Checking."))
    );
    let call = events
        .iter()
        .find_map(|event| match event {
            AgentEvent::Tool {
                event: ToolEvent::Proposed { call },
            } => Some(call),
            _ => None,
        })
        .unwrap();
    assert_eq!(call.id, "call_1");
    assert_eq!(call.name, "lookup");
    assert_eq!(call.arguments, json!({"id":5}));
    assert!(matches!(
        events.last(),
        Some(AgentEvent::TurnStopped {
            reason: StopReason::Completed
        })
    ));
    request.messages.extend([
        ConversationMessage {
            role: MessageRole::Assistant,
            content: MessageContent::ToolUse {
                tool_use_id: call.id.clone(),
                name: call.name.clone(),
                input: call.arguments.clone(),
            },
        },
        ConversationMessage {
            role: MessageRole::User,
            content: MessageContent::ToolResult {
                tool_use_id: call.id.clone(),
                content: "Found".into(),
                is_error: false,
            },
        },
    ]);
    let failure = "data: {\"type\":\"response.failed\",\"sequence_number\":1,\"response\":{\"id\":\"resp_2\",\"object\":\"response\",\"created_at\":1,\"status\":\"failed\",\"error\":{\"code\":\"server_error\",\"message\":\"provider echoed token-2\"},\"incomplete_details\":null,\"instructions\":null,\"max_output_tokens\":null,\"model\":\"grok-4.6\",\"usage\":null,\"output\":[],\"tools\":[]}}\n\n";
    let (headers, body, events) = exchange(&runtime, &listener, request, failure).await;
    assert!(headers.contains("authorization: bearer token-2\r\n"));
    assert!(
        body["input"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| { item["type"] == "function_call_output" && item["call_id"] == "call_1" })
    );
    let error = events.unwrap_err();
    assert!(!error.message.contains("token-2"));
    assert!(
        error.message.contains("provider echoed <redacted>"),
        "{error:?}"
    );
}

#[tokio::test]
async fn invalid_or_missing_credentials_fail_before_connecting() {
    for token in [Err("Sign in first"), Ok(""), Ok("private\nvalue")] {
        let runtime = SuperGrokRuntime::new(SuperGrokRuntimeConfig {
            model: MODEL.to_string(),
            reasoning_effort: None,
            max_output_tokens: None,
        })
        .with_credential_resolver(Arc::new(move || {
            Box::pin(async move { token.map(str::to_owned).map_err(str::to_owned) })
        }));
        let (_sender, control) = turn_control();
        let Err(error) = runtime.start_turn(prompt(), control).await else {
            panic!("invalid credentials must never reach the provider");
        };
        assert_eq!(error.kind, AgentErrorKind::Authentication);
        assert!(!error.message.contains("private"));
    }
}
