use super::*;

#[test]
fn galaxy_update_directory_is_private_and_writable() {
    let directory = create_update_directory().unwrap();
    let metadata = std::fs::symlink_metadata(directory.path()).unwrap();
    assert!(metadata.is_dir());
    assert_eq!(metadata.permissions().mode() & 0o777, 0o700);
    tempfile::NamedTempFile::new_in(directory.path()).unwrap();
}

#[test]
fn galaxy_update_distinguishes_cancelled_and_unavailable_authorization() {
    use std::os::unix::process::ExitStatusExt;

    let message = |code| {
        let status = command::ExitStatus::from_raw(code << 8);
        install_failure_message(&PackageInstallFailure(status).into())
    };
    assert!(message(126).contains("cancelled"));
    assert!(message(127).contains("administrator access"));
    assert!(message(100).contains("could not install"));
}

#[test]
fn test_repo_name() {
    assert_eq!(repo_name(Channel::Dev), "warpdotdev-dev");
    assert_eq!(repo_name(Channel::Stable), "warpdotdev");
}
