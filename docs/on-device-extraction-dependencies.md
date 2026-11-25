# On-device extraction: dependency proposal

Status: **proposal, awaiting approval.** Nothing here is built or added. It follows the
[2026-11-24 decision](decisions.md#context-aware-palette-reminders-and-on-device-suggestions--2026-11-24),
and it follows the user's request that extraction use Apple's native APIs so it works in many
languages. Apple API facts below come from memory and must be checked against Apple's
documentation before approval.

## Need

The plain-code extractors read English, Spanish, Catalan, Italian, French and German. Dates in
other languages, relative phrases ("el próximo martes") and meaning ("this is an invitation")
need language support the app cannot hand-write.

## Two layers, approved separately

**1. `NSDataDetector` (Foundation).** Finds dates, links, phone numbers and addresses in text
for the user's locales. No model, no download, no setting, available on every supported macOS.
It adds no crate beyond `objc2-foundation`, already approved for the
[clipboard guard](clipboard-dependencies.md), with further feature flags. Their exact names are
not yet known: `objc2-foundation` 0.3.2 has no `NSDataDetector` feature, so they are read from
the crate's manifest when the dependency is proposed for approval. Calls are safe in `objc2`, so the
crate keeps `forbid(unsafe_code)`. It gives dates: it does not give meaning, so "Remind me" is
offered for a found date and nothing more.

**2. Apple's on-device model (Foundation Models).** Reads a message and names an intent and a
phrase (invitation, deadline, receipt) in the languages the model supports. Apple documents an
unsupported-language error, so a message in another language gets no suggestion. Its API is Swift-only, so it needs a
small Swift package behind a C interface, built by `build.rs` only when the SDK has the
framework and replaced by a stub otherwise. Unsafe code stays in that one crate with each
invariant documented and checked by a platform test. It needs macOS 26 or later and Apple
Intelligence enabled, so it is never the only path for a feature.

## Scope and cost

| Item | Version/source | Scope | License |
| --- | --- | --- | --- |
| `objc2-foundation` extra features | `=0.3.2`, already locked | new macOS-only crate `crates/detect` | MIT |
| Swift package and C shim | written in this repository | `crates/model`, built only with a macOS 26 SDK | repository license |

No third-party crate or vendored code is added. Build cost: the Swift step needs Xcode's
toolchain with the macOS 26 SDK on the machines that build it; other builds use the stub.
Runtime cost is local: the system model runs on device, one request at a time, cancelled when
the selection moves, with a two-second budget. Message text never leaves the device and never
reaches logs.

## Alternatives

- A Rust date parser crate: English-centric, grows with every language, a new dependency.
- A bundled open model: large download, a new inference stack, not Apple's system model.
- A cloud model: rejected by the decision, message text would leave the device.

## Verification

Layer 1 is tested with synthetic messages in each supported language and a fixed clock. Layer 2
is tested through the stub in ordinary runs and, where the OS provides it, with an opt-in
platform check, with the working indicator and the setting that turns it off.

## Decision needed

Approve layer 1 now (it unlocks "Remind me at <date>" in every language) and decide whether to
start layer 2 after reminders ship.
