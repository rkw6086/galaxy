use super::{
    ComputerUsePermission, MissingComputerUsePermissions, PERMISSION_ERROR_PREFIX, TCCUTIL_PATH,
    is_permission_error_message, permission_error_message, reset_success_message,
    tccutil_reset_argv, validated_bundle_id,
};

fn assert_recovery_order(message: &str) {
    let settings = message
        .find("Enable Galaxy for")
        .expect("error should tell the user to enable Galaxy in System Settings");
    let reopen = message
        .find("quit and reopen Galaxy")
        .expect("error should tell the user to quit and reopen after enabling");
    let reset = message
        .rfind("Reset Galaxy permission")
        .expect("error should mention Reset Galaxy permission only after reopening");
    assert!(
        settings < reopen && reopen < reset,
        "recovery steps must be enable, then reopen, then reset: {message}"
    );
}

#[test]
fn permission_error_names_the_missing_screen_recording_permission() {
    let message = permission_error_message(MissingComputerUsePermissions {
        screen_recording: true,
        accessibility: false,
    });

    assert!(message.starts_with(PERMISSION_ERROR_PREFIX));
    assert!(message.contains("Screen & System Audio Recording"));
    assert!(!message.contains("Accessibility permission"));
    assert!(message.contains("System Settings > Privacy & Security"));
    assert!(message.contains("look enabled"));
    assert!(message.contains("Stop and report this to the user"));
    assert!(message.contains("Do not retry computer use in a loop"));
    assert!(message.contains("Do not reset permissions yourself"));
    assert!(!message.contains("tccutil"));
    assert!(!message.contains("/usr/bin/tccutil"));
    assert_recovery_order(&message);
    assert!(is_permission_error_message(&message));
}

#[test]
fn permission_error_names_the_missing_accessibility_permission() {
    let message = permission_error_message(MissingComputerUsePermissions {
        screen_recording: false,
        accessibility: true,
    });

    assert!(message.contains("Accessibility"));
    assert!(!message.contains("tccutil"));
    assert_recovery_order(&message);
}

#[test]
fn permission_error_names_both_missing_permissions() {
    let message = permission_error_message(MissingComputerUsePermissions {
        screen_recording: true,
        accessibility: true,
    });

    assert!(message.contains("both Accessibility and Screen & System Audio Recording"));
    assert!(!message.contains("tccutil"));
    assert_recovery_order(&message);
}

#[test]
fn reset_success_toast_asks_to_enable_then_reopen() {
    let message = reset_success_message(MissingComputerUsePermissions {
        screen_recording: true,
        accessibility: false,
    });

    assert!(message.contains("Screen & System Audio Recording"));
    assert!(message.contains("Enable Galaxy when macOS asks"));
    assert!(message.contains("quit and reopen Galaxy before retrying"));
}

#[test]
fn unrelated_errors_are_not_permission_errors() {
    assert!(!is_permission_error_message(
        "Failed to capture initial screenshot"
    ));
    assert!(!is_permission_error_message(
        "To use this feature, open System Settings > Privacy & Security"
    ));
}

#[test]
fn reset_argv_targets_only_the_requested_service_and_bundle() {
    assert_eq!(
        tccutil_reset_argv(
            ComputerUsePermission::ScreenRecording,
            "com.galaxy.GalaxyOss"
        )
        .unwrap(),
        [
            "reset".to_string(),
            "ScreenCapture".to_string(),
            "com.galaxy.GalaxyOss".to_string()
        ]
    );
    assert_eq!(
        tccutil_reset_argv(ComputerUsePermission::Accessibility, "com.galaxy.GalaxyOss").unwrap(),
        [
            "reset".to_string(),
            "Accessibility".to_string(),
            "com.galaxy.GalaxyOss".to_string()
        ]
    );
    assert_eq!(TCCUTIL_PATH, "/usr/bin/tccutil");
}

#[test]
fn reset_targets_follow_only_the_missing_permissions() {
    let missing = MissingComputerUsePermissions {
        screen_recording: true,
        accessibility: false,
    };
    let argv: Vec<_> = missing
        .permissions()
        .into_iter()
        .map(|permission| tccutil_reset_argv(permission, "com.example.App").unwrap())
        .collect();

    assert_eq!(
        argv,
        vec![[
            "reset".to_string(),
            "ScreenCapture".to_string(),
            "com.example.App".to_string()
        ]]
    );
}

#[test]
fn bundle_id_validation_rejects_unsafe_reset_targets() {
    assert!(validated_bundle_id("").is_err());
    assert!(validated_bundle_id("Galaxy").is_err());
    assert!(validated_bundle_id("com.galaxy.GalaxyOss; rm").is_err());
    assert!(validated_bundle_id("com.galaxy.GalaxyOss /tmp").is_err());
    assert!(validated_bundle_id("../com.other.App").is_err());
    assert!(validated_bundle_id(".com.galaxy.GalaxyOss").is_err());
    assert!(validated_bundle_id("com.galaxy.GalaxyOss.").is_err());
    assert!(validated_bundle_id("com..galaxy.GalaxyOss").is_err());
    assert_eq!(
        validated_bundle_id("com.galaxy.GalaxyOss").unwrap(),
        "com.galaxy.GalaxyOss"
    );
}

#[test]
fn reset_argv_rejects_an_invalid_bundle_id() {
    assert!(tccutil_reset_argv(ComputerUsePermission::Accessibility, "not a bundle").is_err());
}
