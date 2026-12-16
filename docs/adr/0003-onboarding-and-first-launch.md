# Onboarding and first launch

Date: 2026-11-18

Status: accepted

## Context

First launch needs a keyboard-complete path through setup before the mail shell loads. On a later launch, an existing account may be offline, disconnected, or waiting for reauthorization, so readiness to sync is an unreliable signal for whether setup is needed.

## Decision

- Check the saved account list at app entry. A saved account opens the mail shell regardless of connection or authorization state. A successful empty list starts onboarding, and a read failure uses the app's normal recovery flow. In-memory completion covers the handoff from the final step.
- Keep setup in its own route with its own step state. Setup covers account selection, appearance, and shortcut layout, with keyboard access throughout. The setup route can read and save shortcut preferences independently of the mail shell. A shortcut edit stays pending until the typed save command succeeds.
- Use a distinct, button-free native setup window appearance on macOS, with glass from the start and a solid surface under reduced transparency. Start with the window hidden until the frontend signals readiness. Use a fallback to show it if the signal fails to arrive. Desktop Rust applies native chrome, and the native appearance follows the selected app theme.
- Restore normal app chrome and prepare the mail route during the handoff. Gate the webview transition on motion preferences and retain ordinary navigation where the transition is unavailable.

## Consequences

Onboarding depends on whether an account is saved. A restart can enter the app even when the account needs recovery. Keeping setup independent of mail-shell data lets preference edits finish before the mail shell starts. The native appearance depends on the macOS window policy recorded in Desktop stack and shared UI.
