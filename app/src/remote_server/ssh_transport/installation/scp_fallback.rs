use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context as _;
use futures::{AsyncWriteExt as _, TryStreamExt as _};
use http_client::StatusCode;
use remote_server::setup::RemotePlatform;
use remote_server::transport::{Error, InstallMode};

use super::BundledHelper;

const REMOTE_SERVER_TARBALL_CACHE_FILE_NAME: &str = "oz.tar.gz";
const WORMHOLE_HELPER_TARBALL_FILE_NAME: &str = "galaxy-wormhole.tar.gz";
const WORMHOLE_HELPER_VERSION_FILE_NAME: &str = "galaxy-wormhole.version";
const WORMHOLE_HELPERS_DIR_ENV: &str = "GALAXY_WORMHOLE_HELPERS_DIR";
// The bundled Linux archives exceed 50 MB. Allow them to finish over slower SSH links.
const BUNDLED_HELPER_UPLOAD_TIMEOUT: Duration = Duration::from_secs(20 * 60);

const REMOTE_SERVER_TARBALL_DOWNLOAD_ATTEMPTS: usize = 3;
// The local SCP fallback download can run over slow or captive networks. Match
// the install-script timeout so slow client-side downloads have the same budget
// as remote-host downloads.
const REMOTE_SERVER_TARBALL_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);

// Keep retry backoff short because retries only cover transient HTTP failures;
// the longer timeout above handles slow successful downloads.
const REMOTE_SERVER_TARBALL_DOWNLOAD_RETRY_DELAY: Duration = Duration::from_millis(250);

/// Exit codes where SCP fallback would not help because the failure is on the
/// remote host itself, not a network/download issue.
pub(super) fn should_try_install(error: &Error) -> bool {
    !matches!(error, Error::ScriptFailed { exit_code, .. } if *exit_code == 2)
}

/// Resolve one archive and its SHA-256 together so a missing or malformed sidecar
/// cannot silently select an unversioned remote executable.
pub(super) async fn bundled_helper(platform: &RemotePlatform) -> Result<BundledHelper, Error> {
    let tarball = local_helper_tarball(platform).ok_or_else(|| {
        Error::Other(anyhow::anyhow!(
            "Galaxy has no bundled Wormhole helper for {} {}.",
            platform.os.as_str(),
            platform.arch.as_str(),
        ))
    })?;
    let marker = tarball.with_file_name(WORMHOLE_HELPER_VERSION_FILE_NAME);
    let version = async_fs::read_to_string(&marker)
        .await
        .with_context(|| {
            format!(
                "Cannot read Wormhole helper version at {}",
                marker.display()
            )
        })
        .map_err(Error::Other)?;
    let version = version.trim();
    if version.len() != 64
        || !version
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(Error::Other(anyhow::anyhow!(
            "Invalid Wormhole helper SHA-256 at {}",
            marker.display()
        )));
    }
    Ok(BundledHelper {
        tarball,
        version: version.to_owned(),
    })
}

/// Installs the remote server via SCP fallback.
///
/// The tarball is downloaded or reused from the local cache first, then uploaded
/// to the remote host and passed to the install script as an already-downloaded
/// archive. This avoids requiring the remote host to download the tarball itself.
pub(super) async fn install(socket_path: &Path) -> Result<(), Error> {
    let platform = super::super::detect_remote_platform(socket_path).await?;

    let client_tarball_path = cached_remote_server_tarball(&platform)
        .await
        .map_err(Error::Other)?;
    install_tarball(socket_path, &client_tarball_path, None).await
}

pub(super) async fn install_tarball(
    socket_path: &Path,
    client_tarball_path: &Path,
    helper: Option<(&BundledHelper, InstallMode)>,
) -> Result<(), Error> {
    let install_dir = remote_server::setup::remote_server_dir();
    let remote_tarball_name = format!("oz-upload-{}.tar.gz", uuid::Uuid::new_v4());
    let remote_tarball_path = format!("{install_dir}/{remote_tarball_name}");

    // The normal install script creates this directory before downloading, but
    // SCP fallback can run after a failure that happened before that point.
    // Ensure the destination exists before uploading the staged tarball.
    let mkdir_output = remote_server::ssh::run_ssh_command(
        socket_path,
        &format!("mkdir -p {install_dir}"),
        remote_server::setup::CHECK_TIMEOUT,
    )
    .await
    .map_err(Error::from)?;
    if !mkdir_output.status.success() {
        let code = mkdir_output.status.code().unwrap_or(-1);
        let stderr = String::from_utf8_lossy(&mkdir_output.stderr).to_string();
        return Err(Error::ScriptFailed {
            exit_code: code,
            stderr,
        });
    }

    log::info!("Uploading tarball to remote at {remote_tarball_path}");

    let script = if let Some((helper, mode)) = helper {
        // All substitutions are fixed channel paths, a generated UUID, or a validated digest.
        format!(
            "root={install_dir}\nlegacy_root={}\nupload={remote_tarball_path}\nversion={}\nname={}\nreplace={}\n{}\n{}",
            BundledHelper::legacy_resource_root(),
            helper.version(),
            remote_server::setup::binary_name(),
            mode == InstallMode::ReplaceIncompatible,
            super::VERIFY_BUNDLED_HELPER,
            include_str!("install_bundled_helper.sh"),
        )
    } else {
        remote_server::setup::install_script(Some(&remote_tarball_path))
    };

    let transfer = async {
        remote_server::ssh::scp_upload(
            socket_path,
            client_tarball_path,
            &remote_tarball_path,
            if helper.is_some() {
                BUNDLED_HELPER_UPLOAD_TIMEOUT
            } else {
                remote_server::setup::SCP_INSTALL_TIMEOUT
            },
        )
        .await
        .map_err(Error::Other)?;
        log::info!("Extracting remote server archive at {remote_tarball_path}");
        let output = remote_server::ssh::run_ssh_script(
            socket_path,
            &script,
            remote_server::setup::SCP_INSTALL_TIMEOUT,
        )
        .await?;
        if !output.status.success() {
            return Err(Error::ScriptFailed {
                exit_code: output.status.code().unwrap_or(-1),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }
        Ok(())
    }
    .await;
    if transfer.is_err() {
        // SCP can leave a partial file before the remote installer gets a chance to clean it.
        let _ = remote_server::ssh::run_ssh_command(
            socket_path,
            &format!("rm -f {remote_tarball_path}"),
            remote_server::setup::CHECK_TIMEOUT,
        )
        .await;
    }
    transfer
}

fn helper_relative_path(platform: &RemotePlatform) -> Option<PathBuf> {
    if !matches!(&platform.os, remote_server::setup::RemoteOs::Linux) {
        return None;
    }

    Some(
        PathBuf::from(format!("linux-{}", platform.arch.as_str()))
            .join(WORMHOLE_HELPER_TARBALL_FILE_NAME),
    )
}

fn helper_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(path) = std::env::var_os(WORMHOLE_HELPERS_DIR_ENV) {
        roots.push(path.into());
    }
    if let Some(resources_dir) = galaxy_core::paths::bundled_resources_dir() {
        roots.push(resources_dir.join("wormhole-helpers"));
    }
    if cfg!(debug_assertions) {
        roots.push(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .expect("app manifest directory should have a workspace parent")
                .join("resources")
                .join("wormhole-helpers"),
        );
    }
    roots
}

fn local_helper_tarball(platform: &RemotePlatform) -> Option<PathBuf> {
    let relative_path = helper_relative_path(platform)?;
    helper_roots()
        .into_iter()
        .map(|root| root.join(&relative_path))
        .find(|path| {
            std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
        })
}

fn remote_server_tarball_cache_root() -> PathBuf {
    galaxy_core::paths::cache_dir()
        .join("remote-server")
        .join("tarballs")
}

fn remote_server_tarball_cache_temp_dir() -> PathBuf {
    remote_server_tarball_cache_root().join(".tmp")
}

fn current_remote_server_tarball_cache_version() -> &'static str {
    remote_server::setup::remote_server_artifact_version()
}

fn remote_server_tarball_cache_path(platform: &RemotePlatform) -> PathBuf {
    remote_server_tarball_cache_root()
        .join(current_remote_server_tarball_cache_version())
        .join(format!(
            "{}-{}",
            platform.os.as_str(),
            platform.arch.as_str()
        ))
        .join(REMOTE_SERVER_TARBALL_CACHE_FILE_NAME)
}

async fn is_valid_cached_tarball(path: &Path) -> bool {
    async_fs::metadata(path)
        .await
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
}

/// Returns a local tarball for the remote platform.
///
/// Reuses an existing cached tarball when available; otherwise downloads the
/// tarball into the cache and returns the newly cached path.
async fn cached_remote_server_tarball(platform: &RemotePlatform) -> anyhow::Result<PathBuf> {
    let cache_path = remote_server_tarball_cache_path(platform);
    if is_valid_cached_tarball(&cache_path).await {
        log::info!(
            "Using cached remote-server tarball at {}",
            cache_path.display()
        );
        return Ok(cache_path);
    }

    if async_fs::metadata(&cache_path).await.is_ok() {
        let _ = async_fs::remove_file(&cache_path).await;
    }

    let url = remote_server::setup::download_tarball_url(platform);
    log::info!(
        "Downloading remote-server tarball from {url} into cache at {}",
        cache_path.display()
    );
    download_remote_server_tarball_to_cache(&url, &cache_path).await?;
    Ok(cache_path)
}

async fn download_remote_server_tarball_to_cache(
    url: &str,
    cache_path: &Path,
) -> anyhow::Result<()> {
    let parent = cache_path
        .parent()
        .context("remote-server tarball cache path has no parent directory")?;
    async_fs::create_dir_all(parent).await.with_context(|| {
        format!(
            "Failed to create remote-server tarball cache directory '{}'",
            parent.display()
        )
    })?;
    let temp_dir = remote_server_tarball_cache_temp_dir();
    async_fs::create_dir_all(&temp_dir).await.with_context(|| {
        format!(
            "Failed to create remote-server tarball cache temp directory '{}'",
            temp_dir.display()
        )
    })?;

    // Download into a unique temp path first so a failed or partial download
    // never appears at the shared cache path that other installs may reuse.
    let temp_path = temp_dir.join(format!(
        ".{REMOTE_SERVER_TARBALL_CACHE_FILE_NAME}.{}.tmp",
        uuid::Uuid::new_v4()
    ));

    if let Err(e) = download_remote_server_tarball_with_retries(url, &temp_path).await {
        let _ = async_fs::remove_file(&temp_path).await;
        return Err(e);
    }
    if !is_valid_cached_tarball(&temp_path).await {
        let _ = async_fs::remove_file(&temp_path).await;
        anyhow::bail!("Downloaded remote-server tarball from {url} was empty");
    }

    if is_valid_cached_tarball(cache_path).await {
        let _ = async_fs::remove_file(&temp_path).await;
        return Ok(());
    }

    // Publish the validated temp file to the shared cache path. If another
    // concurrent fallback populated the cache after the check above, that valid
    // cache hit is good enough for this install, so discard our temp file.
    match async_fs::rename(&temp_path, cache_path).await {
        Ok(()) => Ok(()),
        Err(_e) if is_valid_cached_tarball(cache_path).await => {
            let _ = async_fs::remove_file(&temp_path).await;
            Ok(())
        }
        Err(e) => {
            let _ = async_fs::remove_file(&temp_path).await;
            Err(e).with_context(|| {
                format!(
                    "Failed to move remote-server tarball into cache at '{}'",
                    cache_path.display()
                )
            })
        }
    }
}

async fn download_remote_server_tarball_with_retries(
    url: &str,
    temp_path: &Path,
) -> anyhow::Result<()> {
    let http_client = http_client::Client::new();
    let mut last_retryable_error = None;

    for attempt in 1..=REMOTE_SERVER_TARBALL_DOWNLOAD_ATTEMPTS {
        match download_remote_server_tarball_internal(&http_client, url, temp_path).await {
            Ok(()) => return Ok(()),
            Err(DownloadAttemptError::Permanent(e)) => return Err(e),
            Err(DownloadAttemptError::Retryable(e)) => {
                last_retryable_error = Some(e);
                if attempt < REMOTE_SERVER_TARBALL_DOWNLOAD_ATTEMPTS {
                    log::warn!("Remote-server tarball download attempt {attempt} failed; retrying");
                    tokio::time::sleep(REMOTE_SERVER_TARBALL_DOWNLOAD_RETRY_DELAY).await;
                }
            }
        }
    }

    Err(last_retryable_error.unwrap_or_else(|| {
        anyhow::anyhow!("Remote-server tarball download failed without an error")
    }))
}

enum DownloadAttemptError {
    Retryable(anyhow::Error),
    Permanent(anyhow::Error),
}

async fn download_remote_server_tarball_internal(
    http_client: &http_client::Client,
    url: &str,
    temp_path: &Path,
) -> Result<(), DownloadAttemptError> {
    let response = http_client
        .get(url)
        .timeout(REMOTE_SERVER_TARBALL_DOWNLOAD_TIMEOUT)
        .send()
        .await
        .map_err(|e| {
            DownloadAttemptError::Retryable(anyhow::anyhow!(
                "Failed to download remote-server tarball from {url}: {e}"
            ))
        })?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        let error =
            anyhow::anyhow!("Remote-server tarball download failed with status {status}: {body}");
        return if is_retryable_download_status(status) {
            Err(DownloadAttemptError::Retryable(error))
        } else {
            Err(DownloadAttemptError::Permanent(error))
        };
    }

    let mut file = async_fs::File::create(temp_path).await.map_err(|e| {
        DownloadAttemptError::Permanent(anyhow::anyhow!(
            "Failed to create remote-server tarball cache file '{}': {e}",
            temp_path.display()
        ))
    })?;
    let mut bytes_stream = response.bytes_stream();
    while let Some(chunk) = bytes_stream.try_next().await.map_err(|e| {
        DownloadAttemptError::Retryable(anyhow::anyhow!(
            "Failed to read remote-server tarball response body from {url}: {e}"
        ))
    })? {
        file.write_all(&chunk).await.map_err(|e| {
            DownloadAttemptError::Permanent(anyhow::anyhow!(
                "Failed to write remote-server tarball cache file '{}': {e}",
                temp_path.display()
            ))
        })?;
    }
    file.sync_data().await.map_err(|e| {
        DownloadAttemptError::Permanent(anyhow::anyhow!(
            "Failed to sync remote-server tarball cache file '{}': {e}",
            temp_path.display()
        ))
    })?;

    Ok(())
}

fn is_retryable_download_status(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_MANY_REQUESTS
    ) || status.is_server_error()
}
