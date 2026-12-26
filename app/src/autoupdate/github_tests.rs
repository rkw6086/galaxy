use super::*;

fn cache(checked_at: i64, attempted_at: i64, blocked_until: i64, has_version: bool) -> CheckCache {
    CheckCache {
        checked_at,
        attempted_at,
        blocked_until,
        checked_for_commit: None,
        version: has_version.then(|| VersionInfo::new("4.1.0".to_owned())),
    }
}

#[test]
fn manual_check_inside_cooldown_reuses_valid_signed_cache() {
    let now = 1_000_000;
    let cache = cache(now - 30, now - 30, 0, true);
    assert_eq!(
        cached_check_decision(true, now, &cache, None, true),
        CachedCheck::Reuse
    );
}

#[test]
fn automatic_check_inside_normal_interval_reuses_valid_signed_cache() {
    let now = 1_000_000;
    let cache = cache(now - 60, now - 60, 0, true);
    assert_eq!(
        cached_check_decision(false, now, &cache, None, true),
        CachedCheck::Reuse
    );
}

#[test]
fn manual_check_after_cooldown_fetches_again() {
    let now = 1_000_000;
    let cache = cache(now - MANUAL_INTERVAL, now - MANUAL_INTERVAL, 0, true);
    assert_eq!(
        cached_check_decision(true, now, &cache, None, true),
        CachedCheck::Fetch
    );
}

#[test]
fn invalid_cached_result_is_never_reused() {
    let now = 1_000_000;
    let cache = cache(now - 30, now - 30, 0, true);
    assert_eq!(
        cached_check_decision(true, now, &cache, None, false),
        CachedCheck::Cooldown
    );
}

#[test]
fn cooldown_without_cache_does_not_fetch() {
    let now = 1_000_000;
    let cache = cache(0, now - 10, 0, false);
    assert_eq!(
        cached_check_decision(true, now, &cache, None, false),
        CachedCheck::Cooldown
    );
    assert_eq!(
        cached_check_decision(false, now, &cache, None, false),
        CachedCheck::Cooldown
    );
}

#[test]
fn rate_limit_blocks_fetch_but_not_valid_cached_manual_result() {
    let now = 1_000_000;
    let blocked = cache(now - 30, now - 30, now + 120, true);
    assert_eq!(
        cached_check_decision(true, now, &blocked, None, true),
        CachedCheck::Reuse
    );

    let blocked_without_cache = cache(0, now - MANUAL_INTERVAL, now + 120, false);
    assert_eq!(
        cached_check_decision(true, now, &blocked_without_cache, None, false),
        CachedCheck::RateLimited
    );
}

fn version_with_update(version: &str, channel: &str, commit: &str) -> VersionInfo {
    let mut info = VersionInfo::new(version.to_owned());
    info.galaxy_update = Some(::channel_versions::GalaxyUpdate {
        channel: channel.to_owned(),
        tag: if channel == "beta" {
            "beta".to_owned()
        } else {
            version.to_owned()
        },
        release_id: 1,
        source_commit: commit.to_owned(),
        build_id: None,
        artifact_identity: version.to_owned(),
        manifest: Vec::new(),
        signature: Vec::new(),
        asset_id: 1,
        asset_name: "Galaxy.deb".to_owned(),
        asset_size: 1,
        asset_sha256: "00".repeat(32),
        asset_url: "https://github.com/rkw6086/galaxy/releases/download/1/Galaxy.deb".to_owned(),
    });
    info
}

#[test]
fn skip_keys_use_stable_version_or_beta_commit() {
    let stable = version_with_update(
        "4.1.0",
        "release",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    );
    let beta = version_with_update("4.1.0", "beta", "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
    assert_eq!(skip_key(&stable).as_deref(), Some("stable:4.1.0"));
    assert_eq!(
        skip_key(&beta).as_deref(),
        Some("beta:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
    );
    assert!(skipped_matches("stable:4.1.0", &stable));
    assert!(!skipped_matches("stable:4.1.0", &beta));
    let newer = version_with_update(
        "4.2.0",
        "release",
        "cccccccccccccccccccccccccccccccccccccccc",
    );
    assert!(!skipped_matches("stable:4.1.0", &newer));
}

#[test]
fn skipped_version_persists_across_reads() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("skipped.json");
    write_skipped_version_to(&path, "stable:4.1.0").unwrap();
    assert_eq!(
        read_skipped_version_from(&path).as_deref(),
        Some("stable:4.1.0")
    );
}

#[test]
fn release_notes_strip_markers_and_treat_empty_notes_as_unavailable() {
    let notes = sanitize_release_notes(
        "<!-- galaxy-release:v1 tag=4.1.0 commit=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa -->\n## Fixes\nQuiet updates.\n",
    );
    assert_eq!(notes, "## Fixes\nQuiet updates.");
    assert!(sanitize_release_notes("<!-- galaxy-update:v1 manifest=a signature=b -->").is_empty());
}

#[test]
fn cooldown_error_is_recognized_without_treating_other_failures_as_cooldown() {
    let cooldown = anyhow::anyhow!("{CHECK_COOLDOWN_MESSAGE}");
    assert!(is_check_cooldown_error(&cooldown));
    assert!(!is_check_cooldown_error(&anyhow::anyhow!(
        "GitHub update request failed (HTTP 500)."
    )));
}
