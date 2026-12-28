use super::{startup_decision, Entry, StartupDecision};

#[test]
fn fresh_install_opens_the_tutorial() {
    assert_eq!(
        startup_decision(None, false),
        StartupDecision::Show(Entry::FirstLaunch)
    );
}

#[test]
fn interrupted_intro_progress_opens_the_tutorial() {
    assert_eq!(
        startup_decision(Some("started"), false),
        StartupDecision::Show(Entry::FirstLaunch)
    );
}

#[test]
fn unfinished_guide_resumes_the_tutorial() {
    assert_eq!(
        startup_decision(Some("guide"), false),
        StartupDecision::Show(Entry::ResumeGuide)
    );
    assert_eq!(
        startup_decision(Some("guide-muted"), true),
        StartupDecision::Show(Entry::ResumeGuide)
    );
}

#[test]
fn completed_guide_stays_closed() {
    assert_eq!(
        startup_decision(Some("guide-complete"), false),
        StartupDecision::Skip
    );
}

#[test]
fn existing_connection_skips_first_run_setup() {
    assert_eq!(
        startup_decision(None, true),
        StartupDecision::RememberComplete
    );
}

#[test]
fn skipped_legacy_wizard_without_a_connection_opens_the_tutorial() {
    assert_eq!(
        startup_decision(Some("complete"), false),
        StartupDecision::Show(Entry::FirstLaunch)
    );
    assert_eq!(
        startup_decision(Some("complete"), true),
        StartupDecision::Skip
    );
}
