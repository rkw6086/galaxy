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

#[test]
fn cooldown_error_is_recognized_without_treating_other_failures_as_cooldown() {
    let cooldown = anyhow::anyhow!("{CHECK_COOLDOWN_MESSAGE}");
    assert!(is_check_cooldown_error(&cooldown));
    assert!(!is_check_cooldown_error(&anyhow::anyhow!(
        "GitHub update request failed (HTTP 500)."
    )));
}
