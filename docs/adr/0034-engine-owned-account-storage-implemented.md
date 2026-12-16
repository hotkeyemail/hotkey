# Engine-owned account storage implemented

Date: 2026-11-18

Build step 1 of the [email engine design](../engine/README.md#build-order):

- The engine owns per-account mail storage (`accounts/<id>/mail.sqlite`) and the
  database opener with the shared durability settings, which the desktop's
  `app.sqlite` now also uses. SQLx 0.9.0 and Tokio 1.54.1 are engine dependencies
  with the approved versions; no new crate was added.
- The account lifecycle opens every kept account's mail at startup and on
  connect (also when disconnected, so local mail stays readable), and deletes the
  mail after deleting the record. Removal needs no pending flag: the record is the
  authority, and a startup sweep deletes mail without a record. An account whose
  database cannot open stays listed with its mail reported unavailable.
- The demo accounts, the `Mailbox` seam and the `fixture-mail/` databases are
  removed; startup deletes the retired directory. Connected accounts start empty
  until synchronization exists.
- Sign-in requests `openid email https://mail.google.com/`. A sign-in where the
  user does not grant Gmail access is declined and its token revoked, so no
  half-usable account is stored.
- The onboarding account step runs the real sign-in for Gmail; IMAP and Outlook
  are listed as not available yet. Outcomes are numbered per attempt so a
  cancelled attempt's late result cannot affect a newer one.
- SQLx's `Migrator::run` future cannot be proven `Send` inside Tauri commands, so
  migrations use SQLx's `run_direct`, which exists for this problem but is hidden
  from its documentation; recheck it when upgrading SQLx. The storage probe's
  tables gained a `probe_` prefix so they no longer collide with engine tables in
  the shared SQLx scratch database.
- Deferred to their first consumer (build step 3): sync workers and their
  start/pause, the access-token interface and the synchronization status
  dimension. There is still no account-removal UI to show `Engine::unsent_work`.
