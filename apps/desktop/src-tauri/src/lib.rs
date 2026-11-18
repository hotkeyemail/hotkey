//! Thin Tauri transport adapter. Application behavior belongs to hotkey-engine.
mod account_management;
mod accounts;
mod commands;
mod developer;
mod organize;
mod persistence;
mod session;
mod shortcut_config;
mod shortcuts;
mod window_chrome;
mod window_motion;

/// One registry drives runtime dispatch and generated command bindings.
pub fn bindings() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::new()
        .commands(tauri_specta::collect_commands![
            commands::accounts,
            account_management::account_status,
            account_management::watch_account_status,
            account_management::connect_account,
            account_management::cancel_connect_account,
            account_management::disconnect_account,
            account_management::remove_account,
            developer::bridge_ping,
            developer::developer_tools_available,
            developer::open_developer_tools,
            commands::inbox,
            organize::organize_message,
            session::session,
            session::toggle_star,
            session::update_draft,
            session::discard_draft,
            session::prepare_reply,
            shortcuts::load_shortcuts,
            shortcuts::save_shortcuts,
            window_chrome::set_window_chrome,
            window_motion::window_ready
        ])
        .error_handling(tauri_specta::ErrorHandlingMode::Result)
}

/// Opens account storage and starts the lifecycle, repairing interrupted work.
///
/// Credentials go to the OS credential store under `credential_service`. Google
/// sign-in needs an OAuth client in the environment (see development.md); without
/// one the provider reports itself unavailable and no account can be connected.
async fn start_accounts(
    data_directory: std::path::PathBuf,
    credentials: std::sync::Arc<dyn accounts::CredentialStore>,
    provider: std::sync::Arc<dyn accounts::IdentityProvider>,
) -> Result<accounts::AccountLifecycle, Box<dyn std::error::Error>> {
    let persistence = std::sync::Arc::new(persistence::Persistence::open(&data_directory).await?);
    let lifecycle = accounts::AccountLifecycle::start(
        persistence,
        accounts::Credentials::new(credentials),
        provider,
        accounts::LifecycleConfig::default(),
    )
    .await?;
    Ok(lifecycle)
}

/// Opens a durable mail database for each demo account and registers it.
///
/// Fixture databases live apart from real accounts' data because a fixture's
/// account ID can equal a real account's ID.
async fn start_mail(
    data_directory: &std::path::Path,
) -> Result<hotkey_engine::Engine, Box<dyn std::error::Error>> {
    use hotkey_engine::{MessageId, synthetic};

    let mut engine = hotkey_engine::Engine::default();
    for account in synthetic::DEMO_ACCOUNTS {
        let directory = data_directory
            .join("fixture-mail")
            .join(account.id.0.to_string());
        let store = persistence::MailStore::open(&directory, account.label.into()).await?;
        let messages = (0..account.message_count)
            .map(MessageId)
            .map(|id| (id, synthetic::initial_state(id)));
        store.add_messages(messages).await?;
        engine.register(account.id, account.label.into(), "Synthetic".into(), store)?;
    }
    Ok(engine)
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

/// # Errors
/// Returns a sanitized startup error if fixture setup or native startup fails.
pub fn run() -> Result<(), &'static str> {
    tauri::Builder::default()
        .manage(shortcuts::ShortcutStorage::default())
        .manage(window_motion::Opening::default())
        .setup(|app| {
            use tauri::Manager;
            let data_directory = app.path().app_data_dir()?;
            // Startup is the one place that waits for storage: the window needs the
            // account and mailbox snapshots, and opening plus migrating takes
            // milliseconds.
            let engine = tauri::async_runtime::block_on(start_mail(&data_directory))?;
            app.manage(engine);
            let credentials = std::sync::Arc::new(accounts::KeychainCredentialStore::new(
                app.config().identifier.clone(),
            ));
            let lifecycle = tauri::async_runtime::block_on(start_accounts(
                data_directory,
                credentials,
                provider_from_environment(),
            ))?;
            app.manage(lifecycle);
            prepare_setup_window(app);
            Ok(())
        })
        .invoke_handler(bindings().invoke_handler())
        .run(tauri::generate_context!())
        .map_err(|_| "desktop startup failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn startup_creates_account_storage_in_a_fresh_directory()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = std::env::temp_dir().join(format!("hotkey-startup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);

        let lifecycle = start_accounts(
            directory.clone(),
            std::sync::Arc::new(accounts::KeychainCredentialStore::new(format!(
                "dev.hotkey.desktop.test-startup-{}",
                std::process::id()
            ))),
            std::sync::Arc::new(accounts::UnavailableProvider),
        )
        .await?;

        let snapshot = lifecycle.status().snapshot();
        assert!(snapshot.accounts.is_empty());
        assert!(!snapshot.new_account_attempt_active);
        assert!(directory.join(persistence::DATABASE_FILE).is_file());
        let _ = std::fs::remove_dir_all(&directory);
        Ok(())
    }
    #[tokio::test]
    async fn startup_serves_demo_mail_from_fresh_databases()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("hotkey-startup-mail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);

        let engine = start_mail(&directory).await?;
        let page = engine
            .inbox(
                hotkey_engine::AccountId(2),
                hotkey_engine::PageRequest::new(0, 1)?,
            )
            .await?;
        assert_eq!(page.total, 125);
        let _ = std::fs::remove_dir_all(&directory);
        Ok(())
    }
}
