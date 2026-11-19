fn main() {
    // `sqlx::migrate!` embeds the migration files at compile time.
    println!("cargo:rerun-if-changed=migrations");
    if tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "accounts",
            "account_status",
            "watch_account_status",
            "connect_account",
            "cancel_connect_account",
            "disconnect_account",
            "remove_account",
            "bridge_ping",
            "developer_tools_available",
            "open_developer_tools",
            "inbox",
            "message",
            "request_message_body",
            "mailboxes",
            "mailbox_page",
            "organize_message",
            "mail_outbox",
            "resolve_mail_operation",
            "request_mail_sync",
            "save_draft",
            "list_drafts",
            "get_draft",
            "discard_draft",
            "send_draft",
            "outgoing_messages",
            "undo_send",
            "send_again",
            "mark_sent",
            "discard_outgoing",
            "draft_reply",
            "load_shortcuts",
            "save_shortcuts",
            "set_window_chrome",
            "window_ready",
        ]),
    ))
    .is_err()
    {
        eprintln!("desktop configuration or build environment is invalid");
        std::process::exit(1);
    }
}
