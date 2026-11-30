use objc2_core_graphics::{
    CGPreflightPostEventAccess, CGPreflightScreenCaptureAccess, CGRequestPostEventAccess,
    CGRequestScreenCaptureAccess,
};

fn request_screen_recording() -> bool {
    CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess()
}

pub(crate) fn request_screen_capture_access() -> Result<(), String> {
    require_grants(request_screen_recording(), true)
}

pub(crate) fn request_control_access() -> Result<(), String> {
    // Register both missing permissions on this explicit request. The user can then enable
    // both in System Settings before relaunching the app.
    let screen_recording = request_screen_recording();
    let accessibility = CGPreflightPostEventAccess() || CGRequestPostEventAccess();
    require_grants(screen_recording, accessibility)
}

pub(super) fn check_access(sends_input: bool) -> Result<(), String> {
    require_grants(
        CGPreflightScreenCaptureAccess(),
        !sends_input || CGPreflightPostEventAccess(),
    )
}

fn require_grants(screen_recording: bool, accessibility: bool) -> Result<(), String> {
    let settings = match (screen_recording, accessibility) {
        (true, true) => return Ok(()),
        (true, false) => "Accessibility",
        (false, true) => {
            "Screen & System Audio Recording (Screen Recording on older macOS versions)"
        }
        (false, false) => {
            "both Accessibility and Screen & System Audio Recording (Screen Recording on older macOS versions)"
        }
    };
    Err(format!(
        "To use this feature, open System Settings > Privacy & Security and enable Galaxy in {settings}. Then retry computer use. If the permission is already enabled, quit and reopen Galaxy before retrying."
    ))
}
