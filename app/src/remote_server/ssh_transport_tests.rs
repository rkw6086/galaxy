use warpui::r#async::BoxFuture;

use super::*;

fn static_auth_context() -> Arc<RemoteServerAuthContext> {
    Arc::new(RemoteServerAuthContext::new(
        || -> BoxFuture<'static, Option<String>> { Box::pin(async { None }) },
        || "user id/with spaces".to_string(),
        String::new(),
        String::new(),
        true,
    ))
}

#[test]
fn remote_proxy_command_quotes_identity_key() {
    let transport = SshTransport::new(
        PathBuf::from("/tmp/control-master.sock"),
        static_auth_context(),
        true,
    );

    let command = transport.remote_proxy_command(None);

    assert!(command.contains("remote-server-proxy --identity-key"));
    assert!(command.contains("'user id/with spaces'"));
}

#[cfg(target_os = "linux")]
mod bundled_installer {
    use std::fs;
    use std::path::{Path, PathBuf};

    use command::blocking::Command;
    use sha2::{Digest, Sha256};

    const BINARY: &str = "galaxy-ai-oss";
    const VERIFY: &str = include_str!("ssh_transport/installation/verify_bundled_helper.sh");
    const INSTALL: &str = include_str!("ssh_transport/installation/install_bundled_helper.sh");

    fn install_helper(root: &Path, release: &str) -> PathBuf {
        install_with_mode(root, release, false)
    }

    fn install_with_mode(root: &Path, release: &str, replace: bool) -> PathBuf {
        let fixture = tempfile::tempdir().unwrap();
        let source = fixture.path().join("source");
        fs::create_dir_all(source.join("resources")).unwrap();
        let payload = format!("#!/bin/sh\n[ \"$1\" = --version ] && echo {release}\n");
        let digest = hex::encode(Sha256::digest(payload.as_bytes()));
        fs::write(source.join(BINARY), payload).unwrap();
        fs::write(source.join("wormhole-version"), &digest).unwrap();
        fs::write(source.join("resources/skill.txt"), release).unwrap();

        let upload = fixture.path().join("helper.tar.gz");
        let tar = Command::new("tar")
            .current_dir(source)
            .arg("-czf")
            .arg(&upload)
            .args([BINARY, "wormhole-version", "resources"])
            .output()
            .unwrap();
        assert!(
            tar.status.success(),
            "{}",
            String::from_utf8_lossy(&tar.stderr)
        );

        let install = Command::new("bash")
            .arg("-c")
            .arg(format!("{VERIFY}\n{INSTALL}"))
            .env("root", root)
            .env("legacy_root", root)
            .env("replace", replace.to_string())
            .env("upload", &upload)
            .env("version", &digest)
            .env("name", BINARY)
            .output()
            .unwrap();
        assert!(
            install.status.success(),
            "{}",
            String::from_utf8_lossy(&install.stderr)
        );
        root.join("versions").join(digest)
    }

    fn verification_exit_code(slot: &Path) -> Option<i32> {
        Command::new("bash")
            .current_dir(slot)
            .arg("-c")
            .arg(format!(
                "{VERIFY}\nhelper_matches \"$1\" \"$1.wormhole-version\" \"$2\" full"
            ))
            .args(["verify", BINARY])
            .arg(slot.file_name().unwrap())
            .output()
            .unwrap()
            .status
            .code()
    }

    #[test]
    fn different_helpers_coexist_with_an_existing_legacy_install() {
        let host = tempfile::tempdir().unwrap();
        let root = host.path();
        let legacy = root.join("bundled_resources");
        fs::create_dir(&legacy).unwrap();
        fs::write(legacy.join("skill.txt"), "legacy skill").unwrap();
        fs::write(root.join(BINARY), "legacy helper").unwrap();

        let first = install_helper(root, "first");
        let second = install_helper(root, "second");
        assert_ne!(first, second);
        assert_eq!(install_helper(root, "first"), first);
        for (slot, release) in [(&first, "first"), (&second, "second")] {
            assert_eq!(verification_exit_code(slot), Some(0));
            assert_eq!(
                fs::read_to_string(slot.join("resources/skill.txt")).unwrap(),
                release
            );
        }
        assert_eq!(
            fs::read_to_string(root.join(BINARY)).unwrap(),
            "legacy helper"
        );
        assert_eq!(
            fs::read_to_string(legacy.join("skill.txt")).unwrap(),
            "legacy skill"
        );
    }

    #[test]
    fn incompatible_daemon_repair_replaces_even_a_matching_executable() {
        use std::os::unix::fs::MetadataExt;

        let host = tempfile::tempdir().unwrap();
        let slot = install_helper(host.path(), "current");
        let binary = slot.join(BINARY);
        let original = fs::File::open(&binary).unwrap().metadata().unwrap().ino();
        install_helper(host.path(), "current");
        assert_eq!(fs::metadata(&binary).unwrap().ino(), original);
        install_with_mode(host.path(), "current", true);
        assert_ne!(fs::metadata(&binary).unwrap().ino(), original);
        assert_eq!(verification_exit_code(&slot), Some(0));
    }

    #[test]
    fn repairs_changed_bytes_with_a_current_version_marker() {
        let host = tempfile::tempdir().unwrap();
        let root = host.path();
        let first = install_helper(root, "first");
        let second = install_helper(root, "second");
        let binary = first.join(BINARY);
        let original = fs::read(&binary).unwrap();
        fs::write(&binary, "#!/bin/sh\nexit 0\n").unwrap();
        assert_eq!(verification_exit_code(&first), Some(1));

        assert_eq!(install_helper(root, "first"), first);
        assert_eq!(fs::read(binary).unwrap(), original);
        assert_eq!(verification_exit_code(&first), Some(0));
        assert_eq!(verification_exit_code(&second), Some(0));
        assert_eq!(
            fs::read_link(root.join("bundled_resources")).unwrap(),
            first.join("resources")
        );
    }
}
