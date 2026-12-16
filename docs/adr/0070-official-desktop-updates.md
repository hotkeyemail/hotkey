# Official desktop updates

Date: 2026-11-22

The user's settled release design supersedes the 2026-11-21 update policy where
it differs: plain MAJOR.MINOR.PATCH from 0.1.0, one stable/nightly sequence,
72-hour nightly eligibility checked daily, stable promotion of the exact tested
signed nightly artifact, and a self-signed macOS identity subject to a real
signing/Keychain/update spike. Versioning and pipeline work belong to other
threads. No distribution acceptance or Apple notarization is claimed here.

The desktop embeds `https://update.hotkey.email/v1/{channel}/{target}/{arch}/{current_version}`,
a public updater key in official builds. The update channel is installation-owned
state.json data, defaults to stable and persists across artifact promotion.
Debug, unsupported-platform and source builds without public build inputs never
contact that endpoint. Runtime preferences cannot change the trust root or endpoint. Channel changes
are serialized with update operations, persist before acknowledgment, and discard
the previous offer and downloaded bytes.
`hotkey-dotfiles` owns `automaticUpdateDownloads`, default true, in config.toml.
Desktop Rust maps that setting to one update worker. Launch checks wait ten
seconds; daily checks use wall time and a minute wake probe. With downloads off,
only launch and explicit checks run and download requires an explicit action.
Failures back off to at most one hour; the worker has one pending action and
cancellable networking. React only caches/presents Rust's shared snapshot.

Downloads require HTTPS, a newer plain version, and a signature binding that
version. Verified bytes survive rechecks of an identical offer during the session;
relaunch downloads again. Installation requires explicit Restart to update,
a fresh identical offer, acknowledged draft persistence and no unresolved sends
or unavailable storage. New send submissions are held out during preparation.
A thirty-second preparation timeout blocks restart, preserving the app and showing
recovery. Ordinary quit never installs an update. Release notes render as text.

The user resolved the promotion/channel conflict in favor of exact-artifact
promotion: the installation retains its selected channel independently of the
installed artifact. This supersedes the earlier fixed compiled channel requirement.

**Server contract mismatch remains:** current server docs use
`updates.hotkey.email`, separate channel keys and prerelease
nightlies. The server thread owns reconciliation with the latest design and
private artifact access. This thread does not change server implementation.
Native signing/Keychain/update continuity and the first manual official nightly
remain distribution gates; do not publish based on synthetic checks.
