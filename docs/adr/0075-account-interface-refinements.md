# Account interface refinements

Date: 2026-11-23

The user explicitly removed the Mail changes section from the app. Remove its
settings navigation, screen and links; durable engine queues and the safeguards
against retrying uncertain sends remain. Delivery notices direct users to check
the provider's Sent mailbox before retrying. This supersedes earlier decisions
that put organizing and outgoing recovery controls in Mail changes. A persistent
replacement for those controls is not part of this UI request.

Parent folder rows toggle their children; leaf rows navigate. Account settings
show status beside the address, with no expandable facts or statistics. The icon
picker keeps its grid visible and anchors color choices above the selected icon.
