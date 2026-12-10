//! Tauri transport and operating system integration.
use hotkey_mail::{self as accounts, MailRuntime};
mod account_management;
mod ai_inspector;
mod app_info;
mod attachments;
mod attention;
mod calendar;
mod clipboard;
mod commands;
mod config_files;
mod conversations;
mod desktop_integration;
mod developer;
mod drafts;
mod folder_management;
mod intelligence;
mod mailboxes;
mod message;
mod organize;
mod outbox;
mod outgoing;
mod preference_storage;
mod quit_flush;
mod recipients;
mod reminders;
mod reply;
mod search;
mod sender_logos;
mod shortcuts;
mod signals;
mod storage_events;
mod sync_control;
#[cfg(test)]
mod test_mail;
mod unsubscribe;
mod update_restart;
mod update_schedule;
mod updater;
mod window_chrome;
mod window_motion;

/// One registry drives runtime dispatch and generated command bindings.
pub fn bindings() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::new()
        .commands(tauri_specta::collect_commands![
            commands::accounts,
            account_management::account_status,
            account_management::watch_account_status,
            account_management::unwatch_account_status,
            account_management::unsent_work,
            attention::needs_attention,
            sync_control::sync_snapshot,
            sync_control::account_stats,
            sync_control::sync_account_now,
            sync_control::set_downloads_paused,
            account_management::connect_account,
            account_management::cancel_connect_account,
            account_management::disconnect_account,
            account_management::remove_account,
            account_management::set_account_appearance,
            account_management::reorder_accounts,
            developer::bridge_ping,
            desktop_integration::desktop_settings,
            desktop_integration::set_launch_at_login,
            desktop_integration::open_notification_settings,
            desktop_integration::send_test_notification,
            desktop_integration::open_link,
            app_info::app_info,
            updater::update_snapshot,
            updater::update_channel,
            updater::set_update_channel,
            updater::check_for_updates,
            updater::download_update,
            updater::restart_to_update,
            update_restart::finish_update_prepare,
            developer::open_developer_tools,
            commands::inbox,
            commands::request_mail_sync,
            conversations::conversation_page,
            conversations::thread_messages,
            reminders::set_reminder,
            reminders::clear_reminder,
            reminders::restore_reminder,
            reminders::reminders,
            recipients::recipient_suggestions,
            signals::thread_signals,
            intelligence::ai_status,
            ai_inspector::ai_runs,
            ai_inspector::export_ai_runs,
            intelligence::analyze_thread,
            intelligence::check_ai_model,
            intelligence::thread_intent,
            unsubscribe::thread_unsubscribe,
            unsubscribe::unsubscribe,
            calendar::thread_invite,
            calendar::rsvp,
            clipboard::copy_sensitive_text,
            conversations::organize_thread,
            conversations::organize_threads,
            conversations::unread_counts,
            message::message,
            message::request_message_body,
            sender_logos::sender_logo,
            attachments::message_attachments,
            attachments::download_attachment,
            attachments::open_attachment,
            attachments::keep_attachment_offline,
            attachments::list_draft_attachments,
            attachments::add_draft_attachment,
            attachments::remove_draft_attachment,
            mailboxes::mailboxes,
            mailboxes::mailbox_page,
            folder_management::create_folder,
            folder_management::rename_folder,
            folder_management::delete_folder,
            organize::organize_message,
            outbox::mail_outbox,
            outbox::resolve_mail_operation,
            drafts::save_draft,
            drafts::list_drafts,
            drafts::get_draft,
            drafts::discard_draft,
            outgoing::send_draft,
            outgoing::outgoing_messages,
            outgoing::undo_send,
            outgoing::send_again,
            outgoing::mark_sent,
            outgoing::discard_outgoing,
            reply::draft_reply,
            quit_flush::set_quit_flush_ready,
            quit_flush::finish_quit,
            preference_storage::load_preferences,
            preference_storage::save_preferences,
            preference_storage::set_last_viewed_account,
            config_files::reload_config,
            config_files::reset_config_file,
            preference_storage::set_folder_expanded,
            search::search_mail,
            search::search_all_mail,
            search::rebuild_search_index,
            shortcuts::load_shortcuts,
            shortcuts::save_shortcuts,
            window_chrome::set_window_chrome,
            window_motion::window_ready
        ])
        .events(tauri_specta::collect_events![
            MailChanged,
            storage_events::StorageChanged,
            update_restart::UpdateRestartRequested,
            quit_flush::QuitRequested,
            desktop_integration::NotificationOpened
        ])
        .error_handling(tauri_specta::ErrorHandlingMode::Result)
}

/// An account's mail snapshot changed. No message content crosses this event.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct MailChanged {
    account_id: u32,
}

impl tauri_specta::Event for MailChanged {
    const NAME: &'static str = "mail-changed";
}

fn forward_mail_changes(app: tauri::AppHandle, engine: &hotkey_engine::Engine) {
    use tauri_specta::Event;
    let mut receiver = engine.subscribe_mail_changes();
    tauri::async_runtime::spawn(async move {
        let mut previous = receiver.borrow_and_update().clone();
        while receiver.changed().await.is_ok() {
            // Coalesce consecutive commits before asking the webview to refetch.
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            let current = receiver.borrow_and_update().clone();
            for (account, revision) in &current {
                if previous.get(account) != Some(revision) {
                    let _ = MailChanged {
                        account_id: account.0,
                    }
                    .emit(&app);
                }
            }
            previous = current;
        }
    });
}

/// Synthetic demo databases written by earlier development builds. They held only
/// generated content and are no longer used.
const RETIRED_FIXTURE_DIRECTORY: &str = "fixture-mail";

async fn start_accounts(
    data_directory: std::path::PathBuf,
    credentials: std::sync::Arc<dyn accounts::CredentialStore>,
    provider: std::sync::Arc<dyn accounts::IdentityProvider>,
    sync_settings: hotkey_engine::SyncSettings,
) -> Result<std::sync::Arc<MailRuntime>, hotkey_mail::StartupError> {
    let mail = MailRuntime::open(
        data_directory.clone(),
        credentials,
        provider,
        accounts::LifecycleConfig {
            sync_settings,
            ..accounts::LifecycleConfig::default()
        },
    )
    .await?;
    remove_retired_fixture_mail(&data_directory).await;
    Ok(std::sync::Arc::new(mail))
}

async fn remove_retired_fixture_mail(data_directory: &std::path::Path) {
    let directory = data_directory.join(RETIRED_FIXTURE_DIRECTORY);
    // Best effort: a leftover holds only synthetic content and is retried next launch.
    let _ = tokio::task::spawn_blocking(move || std::fs::remove_dir_all(directory)).await;
}

/// The window is created hidden so it never flashes with buttons, a material or the
/// wrong size before first-run setup styles it. It is styled here and shown with its
/// opening animation when the page reports it has rendered (`window_ready`); if that
/// never happens it is shown after `PAGE_LOAD_PATIENCE`. Styling is cosmetic and must not keep the
/// app invisible, so only a failure to show the window is an error.
fn prepare_setup_window(app: &tauri::App) {
    use tauri::Manager;
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let _ = window_chrome::apply(&window, window_chrome::WindowChrome::Setup);
    let app_handle = app.handle().clone();
    std::thread::spawn(move || {
        std::thread::sleep(window_motion::PAGE_LOAD_PATIENCE);
        open_main_window(&app_handle);
    });
}

fn open_main_window(app: &tauri::AppHandle) {
    use tauri::Manager;
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    // Showing can only fail if the window is already gone, and there is no one to tell.
    let _ = app.state::<window_motion::Opening>().open_once(&window);
}

fn provider_from_environment() -> std::sync::Arc<dyn accounts::IdentityProvider> {
    match accounts::GoogleProvider::from_environment() {
        Some(google) => std::sync::Arc::new(google),
        None => std::sync::Arc::new(accounts::UnavailableProvider),
    }
}

/// Set to `1` to make a debug build use the OS credential store anyway.
const DEVELOPMENT_KEYCHAIN_VARIABLE: &str = "HOTKEY_DEV_KEYCHAIN";

/// Where sign-in credentials live: the OS credential store in release builds.
/// Debug builds are unsigned, so the macOS Keychain would ask for the login
/// password after every rebuild; they use a private, unencrypted file store
/// instead unless `HOTKEY_DEV_KEYCHAIN=1` (see docs/development.md).
fn credential_store(
    data_directory: &std::path::Path,
    keychain_service: &str,
) -> std::sync::Arc<dyn accounts::CredentialStore> {
    let use_development_store = cfg!(all(debug_assertions, unix))
        && std::env::var(DEVELOPMENT_KEYCHAIN_VARIABLE).as_deref() != Ok("1");
    #[cfg(unix)]
    if use_development_store {
        return std::sync::Arc::new(accounts::DevelopmentCredentialStore::new(
            data_directory.join("development-credentials"),
        ));
    }
    #[cfg(not(unix))]
    let _ = (use_development_store, data_directory);
    std::sync::Arc::new(accounts::KeychainCredentialStore::new(keychain_service))
}

/// # Errors
/// Returns a sanitized startup error if storage setup or native startup fails.
pub fn run() -> Result<(), &'static str> {
    let event_bindings = bindings();
    let invoke_handler = event_bindings.invoke_handler();
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .app_name("dev.hotkey.desktop")
                .build(),
        )
        .manage(shortcuts::ShortcutStorage::default())
        .manage(window_motion::Opening::default())
        .manage(account_management::StatusWatchers::default())
        .manage(quit_flush::QuitFlush::default())
        .manage(update_restart::RestartSafety::default())
        .manage(std::sync::Arc::new(sender_logos::SenderLogos::new(
            std::sync::Arc::new(sender_logos::GlyphsSource::from_environment()),
            sender_logos::Policy::default(),
        )))
        .setup(move |app| {
            use tauri::Manager;
            event_bindings.mount_events(app);
            let data_directory = app.path().app_data_dir()?;
            // The settings a person edits live in a dotfiles-friendly directory; the
            // machine-local state stays with the application's own data. A development
            // build uses its own directory so it never rewrites a real dotfiles repository.
            let build = if cfg!(debug_assertions) {
                hotkey_dotfiles::paths::Build::Development
            } else {
                hotkey_dotfiles::paths::Build::Release
            };
            let config_directory = match hotkey_dotfiles::paths::config_dir(build) {
                Ok(directory) => directory,
                Err(hotkey_dotfiles::paths::PathError::NoBaseDirectory) => {
                    // Tauri can still resolve its private app directory in environments
                    // without HOME/XDG (for example, a GUI launch with a minimal
                    // environment). Keep the app usable without pretending this is a
                    // portable dotfiles location.
                    app.path()
                        .app_config_dir()?
                        .join(if cfg!(debug_assertions) {
                            "hotkey-dev"
                        } else {
                            "hotkey"
                        })
                }
                Err(error) => return Err(error.into()),
            };
            let preferences = std::sync::Arc::new(preference_storage::PreferencesStore::open(
                config_directory.join(hotkey_dotfiles::paths::CONFIG_FILE),
                app.path()
                    .app_config_dir()?
                    .join(hotkey_dotfiles::paths::STATE_FILE),
            ));
            preferences.create_missing();
            let shortcuts = std::sync::Arc::new(hotkey_dotfiles::shortcuts::ShortcutStore::open(
                config_directory.join(hotkey_dotfiles::paths::SHORTCUTS_FILE),
            ));
            shortcuts.create_missing();
            app.manage(shortcuts);
            app.manage(clipboard::guard(app.handle().clone()));
            attachments::remove_opened_copies(&app.path().app_cache_dir()?);
            let credentials = credential_store(&data_directory, &app.config().identifier);
            // Startup is the one place that waits for storage: the window needs the
            // account and mailbox snapshots, and opening plus migrating takes
            // milliseconds per database.
            let mail = tauri::async_runtime::block_on(start_accounts(
                data_directory,
                credentials,
                provider_from_environment(),
                // Running workers receive changed intervals when preferences are
                // saved; these are the settings they start with.
                preference_storage::sync_settings(&preferences.current()),
            ))?;
            let _ =
                tauri::async_runtime::block_on(intelligence::apply(&preferences, mail.engine()));
            forward_mail_changes(app.handle().clone(), mail.engine());
            storage_events::forward_storage_events(app.handle().clone(), mail.engine());
            let integration = std::sync::Arc::new(desktop_integration::DesktopIntegration::new());
            let notifications = desktop_integration::NotificationWorker::start(
                app.handle().clone(),
                std::sync::Arc::clone(&mail),
                std::sync::Arc::clone(&preferences),
                std::sync::Arc::clone(&integration),
            );
            app.manage(integration);
            app.manage(notifications);
            app.manage(updater::Updates::start(
                app.handle().clone(),
                std::sync::Arc::clone(&preferences),
            ));
            app.manage(preferences);
            app.manage(mail);
            prepare_setup_window(app);
            Ok(())
        })
        .invoke_handler(invoke_handler)
        .build(tauri::generate_context!())
        .map_err(|_| "desktop startup failed")?
        .run(handle_run_event);
    Ok(())
}

/// Closing the window or quitting waits for the page to save an unsaved draft (see
/// `quit_flush`); the engine is shut down once the app really exits.
fn handle_run_event(app: &tauri::AppHandle, event: tauri::RunEvent) {
    use tauri::Manager;
    if app
        .try_state::<update_restart::RestartSafety>()
        .is_some_and(|s| s.in_progress())
    {
        match &event {
            tauri::RunEvent::ExitRequested { api, code, .. }
                if *code != Some(tauri::RESTART_EXIT_CODE) =>
            {
                api.prevent_exit();
                return;
            }
            tauri::RunEvent::WindowEvent {
                event: tauri::WindowEvent::CloseRequested { api, .. },
                ..
            } => {
                api.prevent_close();
                return;
            }
            _ => {}
        }
    }
    match event {
        #[cfg(target_os = "macos")]
        tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::CloseRequested { api, .. },
            ..
        } if label == "main" => {
            api.prevent_close();
            if let Some(window) = app.get_webview_window(&label) {
                let _ = window.hide();
            }
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen {
            has_visible_windows: false,
            ..
        } => {
            if let Some(window) = app.get_webview_window("main")
                && window.show().is_ok()
            {
                let _ = window.set_focus();
            }
        }
        #[cfg(not(target_os = "macos"))]
        tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::CloseRequested { api, .. },
            ..
        } if label == "main" => {
            if let Some(quit_flush) = app.try_state::<quit_flush::QuitFlush>()
                && quit_flush::hold_for_page(app, &quit_flush)
            {
                api.prevent_close();
            }
        }
        // `code` is set when the app itself asked to exit, which must not wait again.
        tauri::RunEvent::ExitRequested {
            code: None, api, ..
        } => {
            if let Some(quit_flush) = app.try_state::<quit_flush::QuitFlush>()
                && quit_flush::hold_for_page(app, &quit_flush)
            {
                api.prevent_exit();
            }
        }
        tauri::RunEvent::Exit => {
            if let Some(guard) = app.try_state::<clipboard::Guard>() {
                guard.release();
            }
            shut_down_mail(app);
        }
        _ => {}
    }
}

/// How long workers get to finish a request before exit aborts them.
const SHUTDOWN_GRACE: std::time::Duration = std::time::Duration::from_secs(3);

/// Stops synchronization and closes every account's database on exit, so each
/// closed database is one self-contained file. Unfinished work is safe to abort:
/// see `Engine::shutdown`.
fn shut_down_mail(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(updates) = app.try_state::<updater::Updates>() {
        tauri::async_runtime::block_on(updates.shutdown());
    }
    if let Some(notifications) = app.try_state::<desktop_integration::NotificationWorker>() {
        tauri::async_runtime::block_on(notifications.shutdown());
    }
    if let Some(mail) = app.try_state::<std::sync::Arc<MailRuntime>>() {
        tauri::async_runtime::block_on(mail.shutdown(SHUTDOWN_GRACE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn startup_creates_account_storage_in_a_fresh_directory()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = std::env::temp_dir().join(format!("hotkey-startup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let retired = directory.join(RETIRED_FIXTURE_DIRECTORY).join("1");
        std::fs::create_dir_all(&retired)?;

        let mail = start_accounts(
            directory.clone(),
            credential_store(&directory, "dev.hotkey.desktop.test-startup"),
            std::sync::Arc::new(accounts::UnavailableProvider),
            hotkey_engine::SyncSettings::default(),
        )
        .await?;

        let snapshot = mail.accounts().status().snapshot();
        assert!(snapshot.accounts.is_empty());
        assert!(!snapshot.new_account_attempt_active);
        assert!(mail.engine().accounts().is_empty(), "no demo accounts");
        assert!(directory.join("app.sqlite").is_file());
        assert!(!directory.join(RETIRED_FIXTURE_DIRECTORY).exists());
        mail.shutdown(SHUTDOWN_GRACE).await;
        drop(mail);
        let _ = std::fs::remove_dir_all(&directory);
        Ok(())
    }
}
