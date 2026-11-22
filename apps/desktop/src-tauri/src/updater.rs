//! Official-build update operations. One worker owns offers and verified session bytes.
//! No plugin guest permissions are granted: the webview cannot bypass restart safety.
mod session;
use crate::preference_storage::{PreferencesError, PreferencesStore};
use hotkey_dotfiles::preferences::UpdateChannel;
use serde::Serialize;
use specta::Type;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

use tauri::Manager;
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::{mpsc, watch};

const MAX_DOWNLOAD: usize = 256 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UpdateSnapshot {
    Unavailable,
    Idle,
    Checking,
    Available {
        version: String,
        notes: String,
    },
    Downloading {
        received: String,
        total: Option<String>,
    },
    Ready {
        version: String,
        notes: String,
    },
    Failed,
    RestartBlocked,
    PreparingRestart,
    ChannelRecoveryRequired,
    #[serde(rename_all = "camelCase")]
    InstallRecoveryRequired {
        previous_app: String,
    },
}

enum Action {
    Check,
    Download,
    Restart,
    Channel(
        UpdateChannel,
        tokio::sync::oneshot::Sender<Result<(), PreferencesError>>,
    ),
}

pub struct Updates {
    state: watch::Receiver<UpdateSnapshot>,
    actions: mpsc::Sender<Action>,
    stop: watch::Sender<bool>,
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

/// Only release arm64 macOS builds explicitly supplied with official public build
/// inputs are eligible. Runtime settings and environment cannot enable networking.
fn official(enabled: Option<&str>, key: Option<&str>, debug: bool, supported: bool) -> bool {
    !debug && supported && enabled == Some("1") && key.is_some_and(|key| !key.trim().is_empty())
}

fn build_config(channel: UpdateChannel) -> Option<tauri_plugin_updater::Config> {
    let enabled = option_env!("HOTKEY_OFFICIAL_BUILD");
    let key = option_env!("HOTKEY_OFFICIAL_UPDATE_PUBLIC_KEY");
    if !official(
        enabled,
        key,
        cfg!(debug_assertions),
        cfg!(all(target_os = "macos", target_arch = "aarch64")),
    ) {
        return None;
    }
    if !valid_public_key(key?) {
        return None;
    }
    let endpoint = format!(
        "https://update.hotkey.email/v1/{}/{{{{target}}}}/{{{{arch}}}}/{{{{current_version}}}}",
        channel.as_str()
    );
    Some(tauri_plugin_updater::Config {
        endpoints: vec![endpoint.parse().ok()?],
        pubkey: key?.to_owned(),
        require_signed_version: true,
        ..Default::default()
    })
}

impl Updates {
    pub fn start(app: tauri::AppHandle, preferences: Arc<PreferencesStore>) -> Self {
        let config = build_config(preferences.update_channel());
        let (state_tx, state) = watch::channel(if config.is_some() {
            UpdateSnapshot::Idle
        } else {
            UpdateSnapshot::Unavailable
        });
        let (actions, requests) = mpsc::channel(1);
        let (stop, stopped) = watch::channel(false);
        let task = config.map(|config| {
            tauri::async_runtime::spawn(run_worker(
                app,
                preferences,
                config,
                state_tx,
                requests,
                stopped,
            ))
        });
        Self {
            state,
            actions,
            stop,
            task: Mutex::new(task),
        }
    }

    pub async fn shutdown(&self) {
        let _ = self.stop.send(true);
        let task = self
            .task
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(task) = task {
            let _ = task.await;
        }
    }
}

fn make_source(
    app: &tauri::AppHandle,
    config: tauri_plugin_updater::Config,
) -> tauri_plugin_updater::Result<tauri_plugin_updater::Updater> {
    app.updater_builder()
        .pubkey(config.pubkey)
        .endpoints(config.endpoints)
        .and_then(|builder| {
            builder
                .timeout(Duration::from_secs(15 * 60))
                .configure_client(|client| client.https_only(true))
                .build()
        })
}

async fn run_worker(
    app: tauri::AppHandle,
    preferences: Arc<PreferencesStore>,
    config: tauri_plugin_updater::Config,
    state_tx: watch::Sender<UpdateSnapshot>,
    mut requests: mpsc::Receiver<Action>,
    mut stopped: watch::Receiver<bool>,
) {
    let Ok(source) = make_source(&app, config) else {
        state_tx.send_replace(UpdateSnapshot::Failed);
        return;
    };
    let mut session = session::Session::new(source);
    let mut schedule = crate::update_schedule::Schedule::new(SystemTime::now());
    // Wall time, checked every minute, catches overdue checks after macOS sleep.
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let action = tokio::select! {
            _ = stopped.changed() => break,
            request = requests.recv() => match request { Some(action) => action, None => break },
            _ = tokio::time::sleep(Duration::from_secs(10)), if schedule.due(SystemTime::now() + Duration::from_secs(10), preferences.current().automatic_update_downloads) => Action::Check,
            _ = tick.tick() => {
                if !schedule.due(SystemTime::now(), preferences.current().automatic_update_downloads) { continue; }
                Action::Check
            }
        };
        // Manual filesystem recovery takes precedence over automatic checks and channel changes.
        if matches!(
            *state_tx.borrow(),
            UpdateSnapshot::InstallRecoveryRequired { .. }
        ) {
            continue;
        }
        let mut checked = false;
        let work = async {
            if let Action::Channel(channel, reply) = action {
                let Some(config) = build_config(channel) else {
                    let _ = reply.send(Err(PreferencesError::Unavailable));
                    return false;
                };
                let Ok(source) = make_source(&app, config) else {
                    let _ = reply.send(Err(PreferencesError::Unavailable));
                    return false;
                };
                let store = Arc::clone(&preferences);
                let saved =
                    tauri::async_runtime::spawn_blocking(move || store.set_update_channel(channel))
                        .await;
                let result = saved
                    .map_err(|_| PreferencesError::CommitUncertain)
                    .and_then(|r| r.map_err(PreferencesError::from));
                if result.is_ok() {
                    session = session::Session::new(source);
                    state_tx.send_replace(UpdateSnapshot::Idle);
                }
                if matches!(result, Err(PreferencesError::CommitUncertain)) {
                    session.disable();
                    state_tx.send_replace(UpdateSnapshot::ChannelRecoveryRequired);
                }
                let _ = reply.send(result);
                return true;
            }
            if matches!(action, Action::Restart) {
                let safety = app.state::<crate::update_restart::RestartSafety>();
                let mail = app.state::<Arc<hotkey_mail::MailRuntime>>();
                if session.bytes.is_none() || !safety.begin_restart() {
                    return false;
                }
                state_tx.send_replace(UpdateSnapshot::PreparingRestart);
                let prepared =
                    tokio::time::timeout(Duration::from_secs(30), safety.prepare(&app, &mail))
                        .await
                        == Ok(true);
                if !prepared {
                    safety.cancel();
                    state_tx.send_replace(UpdateSnapshot::RestartBlocked);
                    return true;
                }
                checked = true;
                let fresh = session::Source::check(&session.source).await;
                if !matches!(&fresh, Ok(found) if same_offer(session.offer.as_ref(), found.as_ref()))
                {
                    safety.cancel();
                    session.bytes = None;
                    return false;
                }
                let Some(update) = session.offer.clone() else {
                    safety.cancel();
                    return false;
                };
                let Some(downloaded) = session.bytes.take() else {
                    safety.cancel();
                    return false;
                };
                // install verifies the signature/version again before extraction.
                let installed =
                    tauri::async_runtime::spawn_blocking(move || update.install(downloaded)).await;
                if let Ok(Err(error)) = &installed
                    && let Some(recovery) = install_recovery_snapshot(error)
                {
                    safety.cancel();
                    state_tx.send_replace(recovery);
                    return true;
                }
                if matches!(installed, Ok(Ok(()))) {
                    app.request_restart();
                    return true;
                }
                safety.cancel();
                return false;
            }

            checked = matches!(action, Action::Check);
            session
                .refresh(
                    matches!(action, Action::Check),
                    matches!(action, Action::Download)
                        || preferences.current().automatic_update_downloads,
                    &state_tx,
                )
                .await
        };
        let success = tokio::select! {
            _ = stopped.changed() => break,
            success = work => success,
        };
        if session.is_disabled() {
            break;
        }
        if checked {
            schedule.completed(SystemTime::now(), success);
        }
        if !success {
            state_tx.send_replace(UpdateSnapshot::Failed);
        }
    }
}

fn install_recovery_snapshot(error: &tauri_plugin_updater::Error) -> Option<UpdateSnapshot> {
    match error {
        tauri_plugin_updater::Error::PreviousAppNotRestored(path) => {
            Some(UpdateSnapshot::InstallRecoveryRequired {
                previous_app: path.to_string_lossy().into_owned(),
            })
        }
        _ => None,
    }
}

fn plain_version(version: &str) -> bool {
    let parts: Vec<_> = version.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && (part.len() == 1 || !part.starts_with('0'))
                && part.bytes().all(|b| b.is_ascii_digit())
                && part.parse::<u64>().is_ok()
        })
}
fn same_offer(left: Option<&Update>, right: Option<&Update>) -> bool {
    matches!((left, right), (Some(a), Some(b)) if a.version == b.version && a.download_url == b.download_url && a.signature == b.signature)
}

#[tauri::command]
#[specta::specta]
pub fn update_snapshot(updates: tauri::State<'_, Updates>) -> UpdateSnapshot {
    updates.state.borrow().clone()
}

/// Queue is bounded and coalesces repeated clicks. Unofficial builds never enqueue.
#[tauri::command]
#[specta::specta]
pub fn check_for_updates(updates: tauri::State<'_, Updates>) {
    if !matches!(
        *updates.state.borrow(),
        UpdateSnapshot::Unavailable
            | UpdateSnapshot::ChannelRecoveryRequired
            | UpdateSnapshot::InstallRecoveryRequired { .. }
    ) {
        let _ = updates.actions.try_send(Action::Check);
    }
}
#[tauri::command]
#[specta::specta]
pub fn download_update(updates: tauri::State<'_, Updates>) {
    if !matches!(
        *updates.state.borrow(),
        UpdateSnapshot::Unavailable
            | UpdateSnapshot::ChannelRecoveryRequired
            | UpdateSnapshot::InstallRecoveryRequired { .. }
    ) {
        let _ = updates.actions.try_send(Action::Download);
    }
}

/// Explicit restart only; never called by ordinary quit or a background worker.
#[tauri::command]
#[specta::specta]
pub fn restart_to_update(updates: tauri::State<'_, Updates>) {
    if matches!(
        *updates.state.borrow(),
        UpdateSnapshot::Ready { .. } | UpdateSnapshot::RestartBlocked
    ) {
        let _ = updates.actions.try_send(Action::Restart);
    }
}

#[tauri::command]
#[specta::specta]
pub fn update_channel(store: tauri::State<'_, Arc<PreferencesStore>>) -> UpdateChannel {
    store.update_channel()
}

#[tauri::command]
#[specta::specta]
pub async fn set_update_channel(
    channel: UpdateChannel,
    updates: tauri::State<'_, Updates>,
) -> Result<(), PreferencesError> {
    if matches!(
        *updates.state.borrow(),
        UpdateSnapshot::Unavailable
            | UpdateSnapshot::PreparingRestart
            | UpdateSnapshot::ChannelRecoveryRequired
            | UpdateSnapshot::InstallRecoveryRequired { .. }
    ) {
        return Err(PreferencesError::Unavailable);
    }
    let (reply, response) = tokio::sync::oneshot::channel();
    updates
        .actions
        .try_send(Action::Channel(channel, reply))
        .map_err(|_| PreferencesError::Unavailable)?;
    response.await.map_err(|_| PreferencesError::Unavailable)?
}

// Reject malformed compile-time public inputs before the first network operation.
fn valid_public_key(key: &str) -> bool {
    use base64::Engine;
    let Ok(encoded) = base64::prelude::BASE64_STANDARD.decode(key.trim()) else {
        return false;
    };
    let Ok(text) = std::str::from_utf8(&encoded) else {
        return false;
    };
    let Some(line) = text.lines().nth(1) else {
        return false;
    };
    matches!(base64::prelude::BASE64_STANDARD.decode(line.trim()), Ok(bytes) if bytes.len() == 42 && &bytes[..2] == b"Ed")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_restore_preserves_the_actionable_recovery_location() {
        let path = std::path::Path::new("/Applications/Hotkey (previous version).app");
        assert!(
            install_recovery_snapshot(&tauri_plugin_updater::Error::InsecureTransportProtocol)
                .is_none()
        );
        let error = tauri_plugin_updater::Error::PreviousAppNotRestored(path.into());
        let snapshot = install_recovery_snapshot(&error);
        assert!(
            matches!(snapshot, Some(UpdateSnapshot::InstallRecoveryRequired { previous_app }) if previous_app == path.to_string_lossy())
        );
    }

    #[test]
    fn checked_in_plugin_configuration_deserializes_without_official_keys() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("app config");
        let updater: tauri_plugin_updater::Config =
            serde_json::from_value(config["plugins"]["updater"].clone())
                .expect("plugin startup config");
        assert!(updater.pubkey.is_empty());
        assert!(updater.require_signed_version);
        assert!(updater.endpoints.is_empty());
    }

    #[test]
    fn official_gate_cannot_be_enabled_by_a_source_or_debug_build() {
        assert!(!official(None, None, false, true));
        assert!(!official(Some("1"), Some("public"), true, true));
        assert!(!official(Some("1"), Some("public"), false, false));
        assert!(!official(Some("other"), Some("public"), false, true));
        assert!(!official(Some("1"), Some(" "), false, true));
        assert!(official(Some("1"), Some("public"), false, true));
    }
    #[test]
    fn only_plain_release_versions_are_accepted() {
        for version in ["0.1.0", "1.20.3"] {
            assert!(plain_version(version));
        }
        for version in [
            "0.1.0-nightly.1",
            "01.2.3",
            "1.2",
            "1.2.3+meta",
            "1.2.18446744073709551616",
        ] {
            assert!(!plain_version(version));
        }
    }
}
