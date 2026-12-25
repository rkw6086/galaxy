//! Platform-independent helpers for macOS computer-use permission errors and TCC reset targets.
//!
//! The live preflight checks, `tccutil` invocation, and bundle-id lookup stay in the macOS
//! backend. This module is compiled on every platform so the message and reset-target rules can
//! be unit-tested without calling `tccutil`.

/// Prefix used to recognize a computer-use permission error in UI and tests.
pub const PERMISSION_ERROR_PREFIX: &str = "Computer use stopped because Galaxy is missing macOS";

/// A macOS privacy permission required for computer use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputerUsePermission {
    /// Screen & System Audio Recording (`tccutil` service `ScreenCapture`).
    ScreenRecording,
    /// Accessibility / post-event access (`tccutil` service `Accessibility`).
    Accessibility,
}

impl ComputerUsePermission {
    /// The `tccutil` service name for this permission.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn tcc_service(self) -> &'static str {
        match self {
            Self::ScreenRecording => "ScreenCapture",
            Self::Accessibility => "Accessibility",
        }
    }

    /// The System Settings label shown to the user.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn settings_name(self) -> &'static str {
        match self {
            Self::ScreenRecording => {
                "Screen & System Audio Recording (Screen Recording on older macOS versions)"
            }
            Self::Accessibility => "Accessibility",
        }
    }
}

/// Which computer-use permissions are currently missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MissingComputerUsePermissions {
    pub screen_recording: bool,
    pub accessibility: bool,
}

impl MissingComputerUsePermissions {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn any(self) -> bool {
        self.screen_recording || self.accessibility
    }

    /// Missing permissions in a stable Screen Recording, then Accessibility order.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn permissions(self) -> Vec<ComputerUsePermission> {
        let mut permissions = Vec::new();
        if self.screen_recording {
            permissions.push(ComputerUsePermission::ScreenRecording);
        }
        if self.accessibility {
            permissions.push(ComputerUsePermission::Accessibility);
        }
        permissions
    }

    fn settings_list(self) -> String {
        match (self.screen_recording, self.accessibility) {
            (true, true) => format!(
                "both {} and {}",
                ComputerUsePermission::Accessibility.settings_name(),
                ComputerUsePermission::ScreenRecording.settings_name()
            ),
            (true, false) => ComputerUsePermission::ScreenRecording
                .settings_name()
                .to_string(),
            (false, true) => ComputerUsePermission::Accessibility
                .settings_name()
                .to_string(),
            (false, false) => String::new(),
        }
    }
}

/// Builds the user- and model-facing error for missing computer-use permissions.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn permission_error_message(
    missing: MissingComputerUsePermissions,
    bundle_id: Option<&str>,
) -> String {
    let settings = missing.settings_list();
    let reset_target = match bundle_id.and_then(|id| validated_bundle_id(id).ok()) {
        Some(bundle_id) => format!("Galaxy's own privacy entries for bundle id {bundle_id}"),
        None => "Galaxy's own privacy entries for the running app".to_string(),
    };
    let services = missing
        .permissions()
        .into_iter()
        .map(ComputerUsePermission::tcc_service)
        .collect::<Vec<_>>()
        .join(" and ");
    format!(
        "{PERMISSION_ERROR_PREFIX} {settings} permission. An entry left by an older copy of \
         Galaxy can still look enabled in System Settings while macOS does not apply it to this \
         build. Quit and reopen cannot fix that mismatch.\n\n\
         Stop and report this to the user. Do not retry computer use in a loop.\n\n\
         Next step: use Reset Galaxy permission on this error to remove only {reset_target} for \
         the missing permission(s) ({services}) and let macOS ask again. Then grant the \
         permission if prompted and retry. If that control is unavailable, reset only those \
         services for this app's bundle identifier with /usr/bin/tccutil, then enable Galaxy in \
         System Settings > Privacy & Security."
    )
}

/// Returns true when `message` is a computer-use permission error produced by
/// [`permission_error_message`].
pub fn is_permission_error_message(message: &str) -> bool {
    message.starts_with(PERMISSION_ERROR_PREFIX)
}

/// Validates a bundle identifier before it is passed to `tccutil`.
///
/// The reset path must use the running app's real identifier and must never accept a value that
/// could be interpreted as another argument or another app.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn validated_bundle_id(bundle_id: &str) -> Result<&str, String> {
    if bundle_id.is_empty() {
        return Err("Galaxy could not determine its bundle identifier.".to_string());
    }
    if bundle_id.len() > 255 {
        return Err("Galaxy's bundle identifier is too long to reset permissions.".to_string());
    }
    if !bundle_id.contains('.') {
        return Err(format!(
            "Galaxy's bundle identifier {bundle_id:?} is not a valid reset target."
        ));
    }
    if !bundle_id
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
    {
        return Err(format!(
            "Galaxy's bundle identifier {bundle_id:?} is not a valid reset target."
        ));
    }
    if bundle_id.starts_with('.') || bundle_id.ends_with('.') || bundle_id.contains("..") {
        return Err(format!(
            "Galaxy's bundle identifier {bundle_id:?} is not a valid reset target."
        ));
    }
    Ok(bundle_id)
}

/// Owned argv for `/usr/bin/tccutil reset <service> <bundle_id>`.
///
/// Callers must invoke `tccutil` with these arguments directly and must not pass them through a
/// shell.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn tccutil_reset_argv(
    permission: ComputerUsePermission,
    bundle_id: &str,
) -> Result<[String; 3], String> {
    let bundle_id = validated_bundle_id(bundle_id)?;
    Ok([
        "reset".to_string(),
        permission.tcc_service().to_string(),
        bundle_id.to_string(),
    ])
}

/// Absolute path of the system `tccutil` binary.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const TCCUTIL_PATH: &str = "/usr/bin/tccutil";

#[cfg(test)]
#[path = "permission_recovery_tests.rs"]
mod tests;
