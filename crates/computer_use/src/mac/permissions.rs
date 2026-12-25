use command::blocking::Command;
use objc2_core_graphics::{
    CGPreflightPostEventAccess, CGPreflightScreenCaptureAccess, CGRequestPostEventAccess,
    CGRequestScreenCaptureAccess,
};
use objc2_foundation::NSBundle;

use crate::permission_recovery::{
    MissingComputerUsePermissions, TCCUTIL_PATH, permission_error_message, tccutil_reset_argv,
    validated_bundle_id,
};

fn request_screen_recording() -> bool {
    CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess()
}

pub(crate) fn request_screen_capture_access() -> Result<(), String> {
    require_grants(MissingComputerUsePermissions {
        screen_recording: !request_screen_recording(),
        accessibility: false,
    })
}

pub(crate) fn request_control_access() -> Result<(), String> {
    // Register both missing permissions on this explicit request. The user can then enable
    // both in System Settings before relaunching the app.
    let screen_recording = request_screen_recording();
    let accessibility = CGPreflightPostEventAccess() || CGRequestPostEventAccess();
    require_grants(MissingComputerUsePermissions {
        screen_recording: !screen_recording,
        accessibility: !accessibility,
    })
}

pub(super) fn check_access(sends_input: bool) -> Result<(), String> {
    require_grants(MissingComputerUsePermissions {
        screen_recording: !CGPreflightScreenCaptureAccess(),
        accessibility: sends_input && !CGPreflightPostEventAccess(),
    })
}

fn require_grants(missing: MissingComputerUsePermissions) -> Result<(), String> {
    if missing.any() {
        Err(permission_error_message(
            missing,
            current_bundle_id().ok().as_deref(),
        ))
    } else {
        Ok(())
    }
}

fn current_bundle_id() -> Result<String, String> {
    let bundle_id = NSBundle::mainBundle()
        .bundleIdentifier()
        .map(|identifier| identifier.to_string())
        .filter(|identifier| !identifier.is_empty())
        .ok_or_else(|| {
            "Galaxy could not determine its bundle identifier, so it cannot reset its own privacy entries."
                .to_string()
        })?;
    validated_bundle_id(&bundle_id)?;
    Ok(bundle_id)
}

fn currently_missing_permissions() -> MissingComputerUsePermissions {
    MissingComputerUsePermissions {
        screen_recording: !CGPreflightScreenCaptureAccess(),
        accessibility: !CGPreflightPostEventAccess(),
    }
}

/// Resets only Galaxy's own TCC entries for the computer-use permissions that are currently
/// missing, then asks macOS to prompt again.
///
/// This must be invoked only after an explicit user action. A denial can be deliberate, so
/// computer use never resets permissions on its own.
pub fn reset_own_computer_use_permissions() -> Result<String, String> {
    let missing = currently_missing_permissions();
    if !missing.any() {
        return Ok(
            "Galaxy already has the macOS Screen Recording and Accessibility permissions that computer use needs."
                .to_string(),
        );
    }

    let bundle_id = current_bundle_id()?;
    for permission in missing.permissions() {
        let argv = tccutil_reset_argv(permission, &bundle_id)?;
        let output = Command::new(TCCUTIL_PATH)
            .args(&argv)
            .output()
            .map_err(|error| {
                format!(
                    "Could not run {TCCUTIL_PATH} to reset Galaxy's {} permission: {error}",
                    permission.settings_name()
                )
            })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = if stderr.trim().is_empty() {
                output.status.to_string()
            } else {
                stderr.trim().to_string()
            };
            return Err(format!(
                "Could not reset Galaxy's {} permission ({detail}). Reset only this app's entry with {TCCUTIL_PATH} reset {} {bundle_id}, then grant the permission in System Settings.",
                permission.settings_name(),
                permission.tcc_service()
            ));
        }
    }

    if missing.screen_recording {
        let _ = CGRequestScreenCaptureAccess();
    }
    if missing.accessibility {
        let _ = CGRequestPostEventAccess();
    }

    let names = missing
        .permissions()
        .into_iter()
        .map(|permission| permission.settings_name())
        .collect::<Vec<_>>()
        .join(" and ");
    Ok(format!(
        "Reset Galaxy's {names} permission. Grant it if macOS asks, then retry computer use."
    ))
}
