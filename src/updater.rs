//! Signed background update checks, downloads, and confirmation-gated installation.
//!
//! Network access is limited to HTTPS requests made by `rune-update` against the GitHub release
//! manifest. Updates are verified with Ed25519 signatures and SHA-256 checksums before anything
//! is staged, and installation always waits for explicit user confirmation.

use crate::app::AppState;
use crate::service::AppPaths;
use rune::{AppHandle, QuitReason, Tx, Waker};
use rune_update::config::UpdaterConfig;
use rune_update::feed::{Feed, StaticJsonFeed, VersionPolicy};
use rune_update::hooks::{DefaultHooks, UpdateHooks};
use rune_update::machine::View;
use rune_update::platform::Platform;
use rune_update::service::{Answer, QuitDecision, QuitRequester, Snapshot, Ticket, UpdaterService};
use rune_update::store::{FileUpdateStore, UpdateStore};
use rune_update::transport::{Transport, UreqTransport};
use rune_update::trust::{SignatureMode, TrustPolicy};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const UPDATE_MANIFEST_URL: &str =
    "https://github.com/mst-ghi/co-learn/releases/latest/download/latest.json";

/// Ed25519 public key used to verify signed update manifests.
pub const UPDATE_PUBLIC_KEY: [u8; 32] = [
    0xef, 0xe7, 0x61, 0xb5, 0x4f, 0x75, 0x3f, 0x6f, 0xff, 0x72, 0x32, 0xbf, 0x51, 0xa9, 0x01, 0x87,
    0x6e, 0xc9, 0x04, 0x7a, 0x30, 0x57, 0xc7, 0xfe, 0x5b, 0xd6, 0x47, 0x47, 0x4b, 0x8e, 0xf4, 0x07,
];

pub const UPDATE_RELEASES_URL: &str = "https://github.com/mst-ghi/co-learn/releases";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateProgress {
    pub step: String,
    pub downloaded: u64,
    pub total: u64,
}

impl UpdateProgress {
    pub fn percent(&self) -> i64 {
        if self.total == 0 {
            return 0;
        }
        ((self.downloaded.min(self.total) as u128 * 100) / self.total as u128) as i64
    }

    pub fn step_label(&self) -> &str {
        match self.step.as_str() {
            "downloading" => "Downloading",
            "patching" => "Patching",
            "unpacking" => "Unpacking",
            "verifying" => "Verifying",
            other => other,
        }
    }

    pub fn bytes_label(&self) -> String {
        if self.total > 0 {
            format!(
                "{} / {}",
                format_bytes(self.downloaded),
                format_bytes(self.total)
            )
        } else {
            format!("{} downloaded", format_bytes(self.downloaded))
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let value = bytes as f64;
    if value < KIB {
        format!("{bytes} B")
    } else if value < MIB {
        format!("{:.1} KB", value / KIB)
    } else if value < GIB {
        format!("{:.1} MB", value / MIB)
    } else {
        format!("{:.2} GB", value / GIB)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdaterState {
    pub view: View,
    pub progress: Option<UpdateProgress>,
    pub staging: Option<String>,
    pub current_version: String,
}

impl UpdaterState {
    pub fn new() -> Self {
        Self {
            view: View::Idle,
            progress: None,
            staging: None,
            current_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    fn apply_snapshot(&mut self, snapshot: &Snapshot) -> bool {
        let progress = snapshot.progress.map(|p| UpdateProgress {
            step: p.step.as_str().to_string(),
            downloaded: p.downloaded,
            total: p.total,
        });
        let next = Self {
            view: snapshot.state.clone(),
            progress,
            staging: snapshot.staging.clone(),
            current_version: snapshot.version.clone(),
        };
        if *self == next {
            false
        } else {
            *self = next;
            true
        }
    }
}

impl Default for UpdaterState {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdatePrompt {
    Ready(String),
    Download(String),
}

impl UpdatePrompt {
    fn from_view(view: &View) -> Option<Self> {
        match view {
            View::Ready(version) => Some(Self::Ready(version.clone())),
            View::DownloadRequired(version) => Some(Self::Download(version.clone())),
            _ => None,
        }
    }
}

pub fn base_config() -> UpdaterConfig {
    let mut config = UpdaterConfig::new("Co Learn", env!("CARGO_PKG_VERSION"));
    config.app_slug = "co-learn".to_string();
    config.bundle_id = "dev.rune.co-learn".to_string();
    config.build_channel = rune_update::model::BuildChannel::Stable;
    config.feed_channel = "stable".to_string();
    config.auto_check = true;
    config.auto_install_on_ready = false;
    config.install_on_quit = false;
    // Kick off the first signed check immediately so the header indicator shows the checking
    // state as soon as the app starts, rather than idling until the first delayed tick.
    config.initial_delay = Duration::ZERO;
    config.check_interval = Duration::from_secs(6 * 60 * 60);
    config.trust = TrustPolicy {
        ed25519_public_keys: vec![UPDATE_PUBLIC_KEY],
        signature_mode: SignatureMode::Required,
        enforce_monotonic_sequence: true,
        ..Default::default()
    };
    config
}

fn runtime_config(paths: &AppPaths) -> UpdaterConfig {
    let mut config = base_config();
    config.updates_dir = Some(paths.cache_dir.join("updates"));
    config.user_agent = Some(format!("CoLearn/{}", env!("CARGO_PKG_VERSION")));
    config
}

fn make_platform(
    config: &UpdaterConfig,
    feed: Arc<dyn Feed>,
    transport: Arc<dyn Transport>,
    store: Arc<dyn UpdateStore>,
    hooks: Arc<dyn UpdateHooks>,
) -> Option<Arc<dyn Platform>> {
    let exe = std::env::current_exe().ok()?;
    #[cfg(target_os = "linux")]
    {
        let linux_cfg = rune_update::linux::LinuxUpdateConfig::from_updater(config);
        let platform =
            rune_update::linux::Linux::new(&exe, linux_cfg, feed, transport, store, hooks)?;
        Some(Arc::new(platform) as Arc<dyn Platform>)
    }
    #[cfg(target_os = "windows")]
    {
        let options = rune_update::windows::WindowsOptions {
            product: Some(rune_update::win_install::ProductSpec::new(
                "Co Learn",
                "co-learn",
                "co-learn.exe",
                env!("CARGO_PKG_VERSION"),
            )),
            ..Default::default()
        };
        let platform = rune_update::windows::WindowsPlatform::build(
            &exe,
            config.clone(),
            feed,
            transport,
            Some(store),
            Some(hooks),
            options,
        )?;
        Some(platform as Arc<dyn Platform>)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (exe, config, feed, transport, store, hooks);
        None
    }
}

struct UpdaterPollOutcome {
    changed: bool,
    cancel_quit: bool,
    toast: Option<(String, bool)>,
    modal: Option<crate::app::Modal>,
    handoff: Option<bool>,
}

pub struct UpdaterRuntime {
    service: UpdaterService,
    pending_check: Option<Ticket>,
    pending_install: Option<Ticket>,
    prompted: Option<UpdatePrompt>,
}

impl UpdaterRuntime {
    pub fn start(paths: &AppPaths, handle: AppHandle<AppState>) -> Option<Self> {
        let config = runtime_config(paths);
        if config.validate().is_err() {
            return None;
        }
        let feed: Arc<dyn Feed> = Arc::new(
            StaticJsonFeed::new(UPDATE_MANIFEST_URL)
                .with_id("github-releases")
                .with_version_policy(VersionPolicy::SemverNewer)
                .with_expected_identity("co-learn", "co-learn", "stable"),
        );
        let transport: Arc<dyn Transport> = Arc::new(UreqTransport::new());
        let store: Arc<dyn UpdateStore> = Arc::new(FileUpdateStore::new(
            paths.data_dir.join("updater-store.json"),
        ));
        let hooks: Arc<dyn UpdateHooks> = Arc::new(DefaultHooks);

        let platform_config = config.clone();
        let platform_store = store.clone();
        let platform_hooks = hooks.clone();
        let make_platform = Box::new(move || {
            make_platform(
                &platform_config,
                feed,
                transport,
                platform_store,
                platform_hooks,
            )
        });

        let quit_handle = handle.clone();
        let quit_requester: QuitRequester = Arc::new(move |_attempt, reply| {
            let reply = Arc::new(Mutex::new(Some(reply)));
            let after = quit_handle.clone();
            quit_handle.request_quit_then(QuitReason::Update, move |approved| {
                let decision = if approved {
                    QuitDecision::Approved
                } else {
                    QuitDecision::Cancelled
                };
                if let Some(callback) = reply.lock().ok().and_then(|mut slot| slot.take()) {
                    callback(decision);
                }
                after.update(|state: &mut AppState, tx: &mut Tx| {
                    state.poll_updater(tx);
                });
            });
        });

        let wake_handle = handle.clone();
        let wake: Waker = Arc::new(move || {
            let handle = wake_handle.clone();
            handle.update(|state: &mut AppState, tx: &mut Tx| {
                state.poll_updater(tx);
            });
        });

        let service = UpdaterService::start(
            &config,
            make_platform,
            Some(store),
            Some(hooks),
            Some(quit_requester),
            Some(wake),
        );
        Some(Self {
            service,
            pending_check: None,
            pending_install: None,
            prompted: None,
        })
    }

    pub fn add_waker(&self, waker: Waker) {
        self.service.add_waker(waker);
    }

    pub fn request_check(&mut self) -> bool {
        if self.pending_check.is_some() {
            return false;
        }
        self.pending_check = Some(self.service.check());
        true
    }

    pub fn request_install(&mut self) -> bool {
        if self.pending_install.is_some() {
            return false;
        }
        self.pending_install = Some(self.service.install());
        true
    }

    pub fn mark_prompted(&mut self, prompt: &UpdatePrompt) {
        self.prompted = Some(prompt.clone());
    }

    pub fn on_quit(&mut self) {
        if let Some(ticket) = self.pending_check.take() {
            self.service.forget(ticket);
        }
        if let Some(ticket) = self.pending_install.take() {
            self.service.forget(ticket);
        }
        let _ = self.service.quitting();
    }

    fn poll_into(&mut self, updater: &mut UpdaterState, modal_open: bool) -> UpdaterPollOutcome {
        let mut changed = self.service.poll();
        let mut cancel_quit = false;
        let mut toast = None;
        let mut modal = None;

        let mut check_answer = None;
        if let Some(ticket) = self.pending_check
            && let Some(answer) = self.service.take_answer(ticket)
        {
            self.pending_check = None;
            changed = true;
            check_answer = Some(answer);
        }

        let mut install_answer = None;
        if let Some(ticket) = self.pending_install
            && let Some(answer) = self.service.take_answer(ticket)
        {
            self.pending_install = None;
            changed = true;
            install_answer = Some(answer);
        }

        let snapshot = self.service.snapshot().clone();
        let previous_view = updater.view.clone();
        if updater.apply_snapshot(&snapshot) {
            changed = true;
        }
        let view = snapshot.state;

        if let Some(Answer::Installed(Err(why))) = install_answer {
            cancel_quit = true;
            if why != "Update cancelled" {
                toast = Some((format!("Update failed: {why}"), true));
            }
        }
        if matches!(view, View::Error(_)) && previous_view != view {
            cancel_quit = true;
            if toast.is_none()
                && let View::Error(message) = &view
            {
                toast = Some((format!("Update failed: {message}"), true));
            }
        }
        if let Some(Answer::Checked(checked_view)) = check_answer {
            match checked_view {
                View::UpToDate if toast.is_none() => {
                    toast = Some(("Co Learn is up to date.".to_string(), false));
                }
                View::Error(message) if toast.is_none() => {
                    toast = Some((format!("Update check failed: {message}"), true));
                }
                _ => {}
            }
        }

        if !modal_open
            && let Some(prompt) = UpdatePrompt::from_view(&view)
            && self.prompted.as_ref() != Some(&prompt)
        {
            self.prompted = Some(prompt.clone());
            modal = Some(match prompt {
                UpdatePrompt::Ready(version) => crate::app::Modal::UpdateReady { version },
                UpdatePrompt::Download(version) => crate::app::Modal::UpdateDownload { version },
            });
            changed = true;
        }

        let mut handoff = None;
        if self.service.take_handoff_quit() {
            handoff = Some(self.service.relaunches());
            changed = true;
        }

        UpdaterPollOutcome {
            changed,
            cancel_quit,
            toast,
            modal,
            handoff,
        }
    }
}

/// Polls the updater service from `AppState::poll`, updating UI state and handling quit handoff.
pub fn poll_runtime(state: &mut AppState, tx: &mut Tx) -> bool {
    let Some(runtime) = state.updater_runtime.as_mut() else {
        return false;
    };
    let modal_open = state.modal.is_some();
    let outcome = runtime.poll_into(&mut state.updater, modal_open);
    if outcome.cancel_quit {
        tx.cancel_quit();
    }
    if let Some((message, is_error)) = outcome.toast {
        if is_error {
            state.toast_error(message);
        } else {
            state.toast_ok(message);
        }
    }
    if let Some(modal) = outcome.modal {
        state.modal = Some(modal);
    }
    if let Some(relaunch) = outcome.handoff {
        if relaunch {
            tx.relaunch();
        } else {
            tx.quit();
        }
    }
    if outcome.changed {
        tx.request_poll();
    }
    outcome.changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_config_is_valid_and_requires_ed25519_signatures() {
        let config = base_config();
        assert!(config.validate().is_ok());
        assert_eq!(config.app_slug, "co-learn");
        assert_eq!(config.bundle_id, "dev.rune.co-learn");
        assert!(config.auto_check);
        assert!(!config.auto_install_on_ready);
        assert!(config.initial_delay.is_zero());
        assert_eq!(config.trust.signature_mode, SignatureMode::Required);
        assert_eq!(config.trust.ed25519_public_keys, vec![UPDATE_PUBLIC_KEY]);
        assert!(config.trust.enforce_monotonic_sequence);
    }

    #[test]
    fn update_progress_and_byte_formatting_are_bounded() {
        let progress = UpdateProgress {
            step: "downloading".to_string(),
            downloaded: 1536,
            total: 2048,
        };
        assert_eq!(progress.percent(), 75);
        assert_eq!(progress.step_label(), "Downloading");
        assert_eq!(progress.bytes_label(), "1.5 KB / 2.0 KB");
        let clamped = UpdateProgress {
            step: "verifying".to_string(),
            downloaded: 4096,
            total: 1024,
        };
        assert_eq!(clamped.percent(), 100);
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(
            UpdatePrompt::from_view(&View::Ready("0.2.1".to_string())),
            Some(UpdatePrompt::Ready("0.2.1".to_string()))
        );
        assert_eq!(UpdatePrompt::from_view(&View::Idle), None);
    }
}
