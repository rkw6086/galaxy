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
    assert!(message(126).contains("try installing again"));
    assert!(!message(126).contains("Check for updates"));
    assert!(message(127).contains("administrator access"));
    assert!(message(100).contains("could not install"));
    assert!(message(100).contains("try installing again"));
}

#[test]
fn linux_install_kind_explains_portable_and_missing_pkexec() {
    let packaged = Path::new("/opt/galaxy/galaxy-oss/galaxy-oss");
    let portable = Path::new("/home/dev/Galaxy/galaxy-oss");

    assert_eq!(
        classify_linux_install(Some(portable), true, true, false),
        LinuxInstallKind::Portable
    );
    assert!(linux_manual_update_reason(LinuxInstallKind::Portable).contains("portable"));
    assert!(linux_manual_update_reason(LinuxInstallKind::Portable).contains("archive"));
    assert!(!linux_manual_update_reason(LinuxInstallKind::Portable).contains(".deb"));

    assert_eq!(
        classify_linux_install(Some(packaged), false, true, true),
        LinuxInstallKind::MissingPkexec
    );
    assert!(linux_manual_update_reason(LinuxInstallKind::MissingPkexec).contains("pkexec"));
    assert!(linux_manual_update_reason(LinuxInstallKind::MissingPkexec).contains(".deb"));

    assert_eq!(
        classify_linux_install(Some(packaged), true, true, true),
        LinuxInstallKind::PackageReady
    );
}

#[test]
fn packaged_path_without_dpkg_registration_offers_the_deb() {
    let packaged = Path::new("/opt/galaxy/galaxy-oss/galaxy-oss");
    let kind = classify_linux_install(Some(packaged), true, true, false);
    assert_eq!(kind, LinuxInstallKind::PackageNotRegistered);
    assert!(linux_manual_update_reason(kind).contains(".deb"));
    assert!(!uses_portable_update_asset_for(kind));
    assert!(uses_portable_update_asset_for(LinuxInstallKind::Portable));
}

#[test]
fn test_repo_name() {
    assert_eq!(repo_name(Channel::Dev), "warpdotdev-dev");
    assert_eq!(repo_name(Channel::Stable), "warpdotdev");
}
