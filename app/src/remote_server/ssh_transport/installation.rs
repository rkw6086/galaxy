#[path = "installation/scp_fallback.rs"]
mod scp_fallback;

use std::path::{Path, PathBuf};

use anyhow::Result;
use remote_server::setup::RemotePlatform;
use remote_server::ssh::SshCommandError;
use remote_server::transport::{Error, InstallMode, InstallOutcome, InstallSource};

/// The locally shipped executable for one remote architecture. The same digest drives
/// discovery, installation, daemon selection and launch throughout a connection.
pub(super) struct BundledHelper {
    tarball: PathBuf,
    version: String,
}

impl BundledHelper {
    pub(super) async fn for_platform(platform: &RemotePlatform) -> Result<Self, Error> {
        scp_fallback::bundled_helper(platform).await
    }

    pub(super) fn version(&self) -> &str {
        &self.version
    }

    fn legacy_resource_root() -> String {
        remote_server::setup::remote_server_dir_for_channel(galaxy_core::channel::Channel::Oss)
    }

    fn directory(&self) -> String {
        format!(
            "{}/versions/{}",
            remote_server::setup::remote_server_dir(),
            self.version
        )
    }

    pub(super) fn binary_path(&self) -> String {
        format!(
            "{}/{}",
            self.directory(),
            remote_server::setup::binary_name()
        )
    }

    /// The inexpensive discovery check also recognizes installations that need repair.
    /// Verify the executable bytes immediately before every launch, including reconnects.
    pub(super) async fn is_installed(
        &self,
        socket_path: &Path,
        verify_contents: bool,
    ) -> Result<bool, Error> {
        let binary = self.binary_path();
        let resources = format!("{}/resources", self.directory());
        let after_verification = if verify_contents {
            format!(
                " && ensure_legacy_resources {resources} {} && retire_obsolete_helpers {} {} {}",
                Self::legacy_resource_root(),
                remote_server::setup::remote_server_dir(),
                remote_server::setup::binary_name(),
                self.version,
            )
        } else {
            String::new()
        };
        let script = format!(
            "{VERIFY_BUNDLED_HELPER}\n[ -d {resources} ] && helper_matches {binary} {binary}.wormhole-version {} {}{after_verification}",
            self.version,
            if verify_contents { "full" } else { "marker" },
        );
        let timeout = if verify_contents {
            remote_server::setup::INSTALL_TIMEOUT
        } else {
            remote_server::setup::CHECK_TIMEOUT
        };
        let output = remote_server::ssh::run_ssh_script(socket_path, &script, timeout).await?;
        match output.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            code => Err(Error::ScriptFailed {
                exit_code: code.unwrap_or(-1),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            }),
        }
    }

    pub(super) async fn install(&self, socket_path: &Path, mode: InstallMode) -> Result<(), Error> {
        scp_fallback::install_tarball(socket_path, &self.tarball, Some((self, mode))).await
    }
}

const VERIFY_BUNDLED_HELPER: &str = include_str!("installation/verify_bundled_helper.sh");

/// Install the selected static Galaxy helper, or use the channel's release service.
pub(super) async fn install_binary(
    socket_path: &Path,
    helper: Option<&BundledHelper>,
    mode: InstallMode,
) -> InstallOutcome {
    if let Some(helper) = helper {
        log::info!(
            "Installing bundled Wormhole helper to {}",
            helper.binary_path()
        );
        return InstallOutcome {
            source: Some(InstallSource::Client),
            result: helper.install(socket_path, mode).await,
        };
    }
    if remote_server::setup::uses_static_linux_helper() {
        return InstallOutcome {
            source: None,
            result: Err(Error::Other(anyhow::anyhow!(
                "Galaxy bundles Wormhole helpers for Linux. Install a matching native helper manually on macOS."
            ))),
        };
    }
    let binary_path = remote_server::setup::remote_server_binary();
    log::info!("Installing remote server binary to {binary_path}");
    let mut outcome = match install_on_server(socket_path).await {
        Ok(()) => InstallOutcome {
            source: Some(InstallSource::Server),
            result: Ok(()),
        },
        Err(server_err) => {
            if scp_fallback::should_try_install(&server_err) {
                log::info!("Remote server install failed; falling back to SCP upload");
                match scp_fallback::install(socket_path).await {
                    Ok(()) => InstallOutcome {
                        source: Some(InstallSource::Client),
                        result: Ok(()),
                    },
                    Err(e) => InstallOutcome {
                        source: Some(InstallSource::Client),
                        result: Err(e),
                    },
                }
            } else {
                InstallOutcome {
                    source: Some(InstallSource::Server),
                    result: Err(server_err),
                }
            }
        }
    };

    // Post-install verification: confirm the binary actually landed at the
    // expected path and is functional. This catches silent install failures
    // that would otherwise surface as a cryptic IPC handshake error.
    if outcome.result.is_ok() {
        log::info!("Running post-install verification for {binary_path}");
        let check_cmd = remote_server::setup::binary_check_command();
        let verify = remote_server::ssh::run_ssh_command(
            socket_path,
            &check_cmd,
            remote_server::setup::CHECK_TIMEOUT,
        )
        .await;
        match verify {
            Ok(output) if output.status.success() => {}
            Ok(output) => {
                let code = output.status.code().unwrap_or(-1);
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                outcome.result = Err(Error::Other(anyhow::anyhow!(
                    "Post-install verification failed: binary not found or not \
                     executable at {binary_path} (exit {code}): {stderr}"
                )));
            }
            Err(e) => {
                outcome.result = Err(Error::Other(anyhow::anyhow!(
                    "Post-install verification failed: {e}"
                )));
            }
        }
    }

    outcome
}

/// Runs the install script on the remote host to download and install the
/// binary directly from the CDN.
async fn install_on_server(socket_path: &Path) -> Result<(), Error> {
    let script = remote_server::setup::install_script(None);
    match remote_server::ssh::run_ssh_script(
        socket_path,
        &script,
        remote_server::setup::INSTALL_TIMEOUT,
    )
    .await
    {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => {
            let exit_code = output.status.code().unwrap_or(-1);
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            Err(Error::ScriptFailed { exit_code, stderr })
        }
        Err(SshCommandError::TimedOut { .. }) => Err(Error::TimedOut),
        Err(e) => Err(Error::Other(e.into())),
    }
}
