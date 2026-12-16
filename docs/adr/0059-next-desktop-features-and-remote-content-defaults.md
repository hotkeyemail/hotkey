# Next desktop features and remote-content defaults

Date: 2026-11-19

The user requested HTML in the message preview, sender logos / BIMI in the header,
a fix for archive/send toasts that never disappear, push notifications, open on
start, unified Labs tooling with graphical UI and IPC performance monitors,
remote-content controls and updated About branding/copy. These are recorded as
unchecked work in the [next desktop backlog](../roadmap.md#next-desktop-work--requested-2026-11-19).
The request does not establish implementation or production acceptance.

**Remote content policy changes:** the user explicitly requested remote images
and styles to load by default, with settings to enable or disable them. This
supersedes the older block-by-default product policy and the corresponding default
in the repository working rules for this feature. Separate persisted controls
belong in Privacy & Security. Remote loading can expose network metadata and
trigger tracking requests; the settings must explain that effect. Disabling a
resource class must govern actual requests, including resources referenced by CSS.
Email scripting remains disabled and message content remains isolated from app
commands. This policy does not authorize relaxing those boundaries.

The existing sanitizer and deny-network frame remain the implementation until
the rendering and preference work is complete. Native network/isolation checks
are still required; changing the product default does not prove safe rendering.

**Scope still to resolve:** "open on start" is interpreted as launch at OS login;
foreground versus background launch remains open. Push notifications are native
mail alerts, separate from provider change hints and the optional Gmail relay;
delivery while the app is quit needs an explicit scope decision. Logo sourcing
and BIMI validation/trust remain undecided, with a monogram fallback. Reintroducing
the removed Google favicon service is not implied. Labs unification keeps the
current debug-only boundary unless a later decision changes it. External
dependencies and services still require explicit approval with the normal proposal.
