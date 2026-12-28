# Galaxy changelog

## [Unreleased]

## [4.2.0]

- Fix macOS computer use failing when an older Galaxy copy left a privacy permission that still looks enabled. The installer keeps a valid Developer ID signature instead of replacing it with an ad-hoc one. A failed computer-use action offers **Reset Galaxy permission**, and the guidance asks you to enable Galaxy in System Settings, quit and reopen it if the permission was just enabled, and reset only if it is still missing. Screenshot regions and cursor positions on Retina displays now round instead of truncating.

- Check for updates in the background and show a quiet banner only when an update is ready or a manual download is required, instead of opening a blocking dialog. **Skip this version** stays skipped across restarts until a newer version is published. Update details show release notes inside Galaxy. Linux copies that are packaged but not registered with `dpkg` are offered the `.deb`, and copies that cannot update themselves explain why.

- Manage providers on one **Providers** page that lists only configured connections. **Add provider** and **Edit** open a pop-up modal with a provider dropdown and no models step. Claude Code Subscription and Anthropic API are separate choices. Each model has its own switch, with **Toggle all**, and subscription providers offer **Re-connect** when you edit them.

- Open the getting-started tutorial directly on first launch and from **Open Galaxy Setup**, without the startup load music or the Galaxy fly-in animation.

## [4.1.0]

- Connect your xAI SuperGrok subscription as a model provider. Choose **Connect SuperGrok** in Settings → Providers or during first-run setup, open the sign-in page, and enter the code Galaxy shows. Galaxy finds the models available to your subscription, or you can enter a model ID such as `grok-4.6`. Choose **Disconnect SuperGrok** to remove the saved session.

- Test a Bedrock connection before saving it. Galaxy saves only a connection that passed the test and lists only models that passed AWS access checks. Bedrock models whose IDs match another provider's stay on their verified Bedrock route. When automatic sign-in is enabled, Galaxy starts AWS SSO sign-in if the session has expired and retries. Bedrock setup switches now have labels, and model lists scroll fully below pinned headers.
- Copy the version, and the source commit when shown, from About Galaxy.
- Keep Linux update downloads in a private folder. If administrator approval for a Linux update is cancelled or the installer cannot start with administrator access, Galaxy now says which happened.

- Open the Galaxy wiki, troubleshooting guide, and issue forms directly from Help. Settings, terminal errors, and agent tips now link to Galaxy guides.

- Get a fresh Beta for each push to `master`. Nightly users should [install Beta](https://github.com/rkw6086/galaxy/releases/tag/beta) once to keep receiving updates. Stable updates still follow version tags.
- Run background jobs over SSH with updated Linux Wormhole helpers. Galaxy repairs incompatible installations on connection and leaves active sessions running.

- Fly into a full-screen spiral galaxy accompanied by “Forward Motion.” Choose **Next** at the title screen to learn about providers, terminal commands, split panes, profiles, and your first chat. Provider setup is optional. You can mute the music at any time in the guide, and it fades out when you open the workspace. Replay the welcome and guide with **Open Galaxy Setup** in the Command Palette.
- Check both Screen Recording and Accessibility when starting computer control on macOS. Failed clicks, keystrokes, and screenshots now show the reason in the chat.

## [4.0.6]

- See available updates in a dialog with release notes, download progress, and install or restart controls. Beta and Nightly check for a different source commit. Stable builds offer only newer versions.
- Connect multiple Galaxy versions to the same Linux host. Galaxy installs or repairs the matching Wormhole helper during the connection and keeps other helper versions available for their sessions.

## [4.0.5]

- Preserve split-view groups and divider widths when switching tabs and restarting Galaxy.
- Improve split-view resizing, tab drag and drop, and tab/group color consistency.
- Reduce duplicate work when saving window state and keep resize highlighting current.
- Add per-profile model startup timeouts and clearer expired AWS credential errors.
- Normalize Bedrock tool results for reliable multi-tool continuations.
- Use the outline Galaxy mark for loading indicators.
- Correct split-view migration rollback and improve resize cursor visibility on macOS.
- Update installer compatibility and version metadata, including a matching macOS icon fallback for older Xcode versions.
- Fix third-party license report generation and check the Windows installer before the application build.

## [4.0.4]

Unpublished; superseded by 4.0.5 after the Windows installer check exposed an ambiguous compiler path.

## [4.0.3]

Unpublished; superseded by 4.0.5 after Windows installer validation failed.

## [4.0.2]

Unpublished; superseded by 4.0.5 after the build exposed Linux tool-installation warnings.

## [4.0.0]

- Check for and download verified updates from GitHub Releases, with an update status and manual check in About Galaxy.
- Keep tagged builds on stable updates and Beta/Nightly builds on the rolling Nightly channel. Authenticate update metadata with an embedded Ed25519 public key and verify package checksums before installation.
- Apply updates through the native macOS and Windows installation flow, and use the system authorization prompt for Linux Debian package updates.
- Give Nightly downloads readable Central-time dates, times, and build numbers while retaining exact source and build provenance.
- Use Gitea as the single local Git origin, with server jobs synchronizing clean merges with GitHub and Samsung.
- Build Windows x64, Linux x64, and signed Apple Silicon macOS releases on GitHub Actions while keeping Gitea as the primary source and synchronizing repository branches.
- Keep one rolling Nightly download while preserving all tagged release history and assets.
- Build Nightly every day at 4 a.m. Central and manually on demand, with notes since the previous Nightly. Set tagged app versions automatically from each new tag.
- Sign and notarize Apple Silicon Nightly DMGs, with the source commit in About Galaxy. Tagged releases continue to display their version.

## [3.1.3]

- Fix a crash when opening Bedrock settings and other provider pages that display saved models in a scrollable table.

## [3.1.2]

- Prevent unavailable or placeholder worker models from falling back to AWS Bedrock and requesting AWS credentials.
- Make unconfigured worker models follow the active chat model, and validate provider restrictions before worker startup and recovery.
- Improve diagnostics for worker model lists and profile provider selections.

## [3.1.1]

- Fix macOS signing order so bundled plug-ins are signed before the main app.
- Publish the signed and notarized macOS release with the automated build workflow.

## [3.1.0]

Unpublished; superseded by 3.1.1 after the initial signing failure.

- Add signed and notarized Apple Silicon macOS releases, published automatically from version tags.
- Show the release version in About Galaxy and remove the commit ID row.
- Enforce orchestration provider choices for child models and their coding, terminal, and computer-use roles.
- Capture application warnings, errors, shell startup failures, and error banners in remote diagnostics when remote logging is enabled.
- Improve split-view colors and preserve other chats when closing an individual split pane.
- Reduce repeated work when changing Bedrock settings and improve provider selection controls.
- Include prebuilt Wormhole helpers in app resources for remote server installation.
