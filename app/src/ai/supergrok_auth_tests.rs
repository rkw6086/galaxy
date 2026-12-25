use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt;
use mockito::Matcher;
use serde_json::json;

use super::*;

const CHALLENGE: &str = r#"{
    "device_code":"private-device", "user_code":"CODE-1234",
    "verification_uri":"https://accounts.x.ai/oauth2/device",
    "verification_uri_complete":"https://accounts.x.ai/oauth2/device?user_code=CODE-1234",
    "expires_in":1800, "interval":1
}"#;

fn record(access: &str, refresh: &str) -> AuthRecord {
    AuthRecord {
        access_token: Some(access.to_owned()),
        refresh_token: Some(refresh.to_owned()),
        expires_at: Some(10_000),
    }
}

struct TestBases;

impl TestBases {
    fn set(server: &mockito::ServerGuard) -> Self {
        set_test_bases(Some(server.url()), Some(server.url()));
        set_fast_poll(true);
        Self
    }
}

impl Drop for TestBases {
    fn drop(&mut self) {
        set_test_bases(None, None);
        set_fast_poll(false);
    }
}

#[tokio::test]
#[serial_test::serial]
async fn device_login_waits_for_consent_and_refresh_rotates_credentials() {
    let mut server = mockito::Server::new_async().await;
    let _bases = TestBases::set(&server);
    let start_mock = server
        .mock("POST", "/oauth2/device/code")
        .match_header("user-agent", Matcher::Regex("Galaxy/".into()))
        .match_body(Matcher::AllOf(vec![
            Matcher::UrlEncoded("client_id".into(), CLIENT.into()),
            Matcher::UrlEncoded("referrer".into(), "galaxy".into()),
            Matcher::UrlEncoded("scope".into(), SCOPE.into()),
        ]))
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(CHALLENGE)
        .create_async()
        .await;
    let start = start_device_login().await.unwrap();
    start_mock.assert_async().await;
    assert_eq!(start.user_code, "CODE-1234");
    assert_eq!(
        start.verification_url,
        "https://accounts.x.ai/oauth2/device"
    );
    assert_eq!(
        start.url,
        "https://accounts.x.ai/oauth2/device?user_code=CODE-1234"
    );
    assert!(!format!("{start:?}").contains("private-device"));

    let pending = server
        .mock("POST", "/oauth2/token")
        .match_body(Matcher::UrlEncoded("grant_type".into(), GRANT.into()))
        .with_status(400)
        .with_body(json!({"error":"authorization_pending"}).to_string())
        .expect(1)
        .create_async()
        .await;
    let slow = server
        .mock("POST", "/oauth2/token")
        .match_body(Matcher::UrlEncoded("grant_type".into(), GRANT.into()))
        .with_status(400)
        .with_body(json!({"error":"slow_down"}).to_string())
        .expect(1)
        .create_async()
        .await;
    let success = server
        .mock("POST", "/oauth2/token")
        .match_body(Matcher::AllOf(vec![
            Matcher::UrlEncoded("grant_type".into(), GRANT.into()),
            Matcher::UrlEncoded("device_code".into(), "private-device".into()),
            Matcher::UrlEncoded("client_id".into(), CLIENT.into()),
        ]))
        .with_status(200)
        .with_body(r#"{"access_token":"old","refresh_token":"initial","expires_in":60}"#)
        .create_async()
        .await;
    let record = poll_device_login(start, Arc::new(AtomicBool::new(false)))
        .await
        .unwrap();
    pending.assert_async().await;
    slow.assert_async().await;
    success.assert_async().await;
    assert_eq!(record.access_token.as_deref(), Some("old"));
    assert_eq!(record.refresh_token.as_deref(), Some("initial"));

    let refresh = server
        .mock("POST", "/oauth2/token")
        .match_body(Matcher::AllOf(vec![
            Matcher::UrlEncoded("grant_type".into(), "refresh_token".into()),
            Matcher::UrlEncoded("refresh_token".into(), "initial".into()),
            Matcher::UrlEncoded("client_id".into(), CLIENT.into()),
        ]))
        .with_status(200)
        .with_body(r#"{"access_token":"current","refresh_token":"rotated","expires_in":3600}"#)
        .expect(1)
        .create_async()
        .await;
    let refreshed = refresh_tokens(&record).await.unwrap();
    assert_eq!(refreshed.access_token.as_deref(), Some("current"));
    assert_eq!(refreshed.refresh_token.as_deref(), Some("rotated"));
    refresh.assert_async().await;

    let language = server
        .mock("GET", "/v1/language-models")
        .match_header("authorization", "Bearer current")
        .match_header("user-agent", Matcher::Regex("Galaxy/".into()))
        .with_status(403)
        .with_body("{}")
        .create_async()
        .await;
    let models = server
        .mock("GET", "/v1/models")
        .match_header("authorization", "Bearer current")
        .with_status(200)
        .with_body(r#"{"data":[{"id":"grok-imagine-image"},{"id":"grok-4.6"},{"id":"grok-4.6"}]}"#)
        .create_async()
        .await;
    let discovered = discover_models_with_token("current").await.unwrap();
    language.assert_async().await;
    models.assert_async().await;
    assert_eq!(
        discovered
            .iter()
            .map(|model| model.model_id.as_str())
            .collect::<Vec<_>>(),
        ["grok-4.6"]
    );

    let revoke = server
        .mock("POST", "/oauth2/revoke")
        .match_body(Matcher::UrlEncoded("token".into(), "rotated".into()))
        .with_status(200)
        .with_body("{}")
        .create_async()
        .await;
    revoke_refresh_token("rotated").await;
    revoke.assert_async().await;
}

#[tokio::test]
#[serial_test::serial]
async fn denied_expired_and_cancelled_codes_never_connect() {
    let mut server = mockito::Server::new_async().await;
    let _bases = TestBases::set(&server);
    for (error, expected) in [
        ("authorization_denied", "denied"),
        ("expired_token", "expired"),
        ("bad_grant", "HTTP 400"),
    ] {
        let _start = server
            .mock("POST", "/oauth2/device/code")
            .with_status(200)
            .with_body(CHALLENGE)
            .create_async()
            .await;
        let start = start_device_login().await.unwrap();
        let _poll = server
            .mock("POST", "/oauth2/token")
            .with_status(400)
            .with_body(json!({"error":error,"error_description":"private-device"}).to_string())
            .create_async()
            .await;
        let message = poll_device_login(start, Arc::new(AtomicBool::new(false)))
            .await
            .unwrap_err();
        assert!(message.contains(expected), "{message}");
        assert!(!message.contains("private-device"));
    }

    let _start = server
        .mock("POST", "/oauth2/device/code")
        .with_status(200)
        .with_body(CHALLENGE)
        .create_async()
        .await;
    let start = start_device_login().await.unwrap();
    let cancelled = Arc::new(AtomicBool::new(true));
    let message = poll_device_login(start, cancelled).await.unwrap_err();
    assert_eq!(message, CANCELLED);
}

#[tokio::test]
#[serial_test::serial]
async fn local_timeout_ends_polling_with_an_actionable_error() {
    let mut server = mockito::Server::new_async().await;
    let _bases = TestBases::set(&server);
    let short = CHALLENGE.replace("1800", "1");
    let _start = server
        .mock("POST", "/oauth2/device/code")
        .with_status(200)
        .with_body(short)
        .create_async()
        .await;
    let start = start_device_login().await.unwrap();
    assert_eq!(start.expires_in_seconds, 1);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let message = poll_device_login(start, Arc::new(AtomicBool::new(false)))
        .await
        .unwrap_err();
    assert_eq!(message, EXPIRED);
}

#[tokio::test]
#[serial_test::serial]
async fn rejected_refresh_requires_sign_in_without_echoing_tokens() {
    let mut server = mockito::Server::new_async().await;
    let _bases = TestBases::set(&server);
    let _refresh = server
        .mock("POST", "/oauth2/token")
        .with_status(400)
        .with_body(r#"{"error":"invalid_grant","error_description":"sensitive-refresh-token"}"#)
        .create_async()
        .await;
    let error = refresh_tokens(&record("old", "sensitive-refresh-token"))
        .await
        .unwrap_err();
    assert!(error.reauthenticate);
    assert!(error.message.contains("sign in"));
    assert!(!error.message.contains("sensitive-refresh-token"));
}

#[test]
fn links_tokens_and_catalog_are_checked_before_use() {
    for url in [
        "http://accounts.x.ai",
        "https://accounts.x.ai.example",
        "https://bad@auth.x.ai",
        "file:///tmp/device",
        "https://accounts.x.ai:4444/",
    ] {
        let mut device: DeviceResponse = serde_json::from_str(CHALLENGE).unwrap();
        device.verification_uri_complete = Some(url.into());
        assert!(device_login_start(device).is_err());
        let mut device: DeviceResponse = serde_json::from_str(CHALLENGE).unwrap();
        device.verification_uri = url.into();
        device.verification_uri_complete = None;
        assert!(device_login_start(device).is_err());
    }
    let first = record_from_json(
        &json!({"access_token":"opaque","refresh_token":"keep"}),
        None,
        100,
    )
    .unwrap();
    let rotated = record_from_json(
        &json!({"access_token":"next","expires_in":900}),
        Some(&first),
        100,
    )
    .unwrap();
    assert_eq!(rotated.refresh_token.as_deref(), Some("keep"));
    assert!(record_from_json(&json!({"access_token":"opaque"}), None, 100).is_err());
    let list = json!({"models":[{"id":"grok-4.6","output_modalities":["text"]},{"id":"grok-other","output_modalities":["audio"]},{"id":"unrelated"}]});
    assert_eq!(model_ids(&list), ["grok-4.6"]);
    assert!(manual_model("grok-4.6").is_some());
    assert!(manual_model("bad id").is_none());
}

#[test]
fn concurrent_requests_share_one_refresh_and_wait_for_persistence() {
    let mut coordinator = RefreshCoordinator::default();
    let (first_tx, mut first_rx) = oneshot::channel();
    let (second_tx, mut second_rx) = oneshot::channel();
    let generation = coordinator.begin(first_tx).unwrap();
    assert_eq!(coordinator.begin(second_tx), None);
    let result = coordinator.complete(
        generation,
        Ok(record("rotated-access", "rotated-refresh")),
        |record| {
            assert_eq!(first_rx.try_recv().unwrap(), None);
            assert_eq!(second_rx.try_recv().unwrap(), None);
            assert_eq!(record.refresh_token.as_deref(), Some("rotated-refresh"));
            Ok(())
        },
    );
    assert!(result.unwrap().is_ok());
    let first = first_rx.now_or_never().unwrap().unwrap().unwrap();
    let second = second_rx.now_or_never().unwrap().unwrap().unwrap();
    assert_eq!(first, second);
    assert_eq!(first, "rotated-access");
}

#[test]
fn settings_round_trip_keeps_supergrok_kind_without_tokens() {
    let provider: crate::settings::OpenAIProviderConfig = serde_json::from_value(json!({
        "kind": "supergrok",
        "enabled": true,
        "name": "SuperGrok",
        "base_url": "",
        "models": [{"model_id":"grok-4.6","display_name":"grok-4.6"}]
    }))
    .unwrap();
    assert_eq!(
        provider.kind,
        crate::settings::OpenAIProviderKind::SuperGrok
    );
    let encoded = serde_json::to_value(&provider).unwrap();
    assert_eq!(encoded["kind"], "supergrok");
    assert!(encoded.get("api_key").is_none() || encoded["api_key"].is_null());
    let debug = format!("{provider:?}");
    assert!(!debug.contains("access_token"));
    assert!(!debug.contains("refresh_token"));
    assert!(debug.contains("api_key_configured: false"));
}

#[test]
fn credential_debug_output_is_redacted() {
    let credentials = record("sensitive-access-token", "sensitive-refresh-token");
    assert!(!format!("{credentials:?}").contains("sensitive-access-token"));
    assert!(!format!("{credentials:?}").contains("sensitive-refresh-token"));
}
