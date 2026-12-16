# Onboarding on restart

Date: 2026-11-18

On app entry, the route checks for accounts already saved by the desktop
lifecycle. A saved account opens the app even when offline, disconnected, or
waiting for reauthorization. A successful empty result starts onboarding. An
account-list error follows the app’s normal recovery flow. The in-memory
completion flag still covers the handoff from the final setup step.
