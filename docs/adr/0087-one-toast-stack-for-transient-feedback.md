# One toast stack for transient feedback

Date: 2026-11-25

Floating feedback shares one stack from `@hotkey/ui`: mail actions, shortcut messages and key
sequence hints, delivery of a queued message and configuration reloads. Event handlers post
these to the app's toast manager. A notice that lasts as long as a condition, such as an
unusable configuration file, renders a `ToastCard` inside the same stack instead. Setup keeps
those file notices inline, above the choices they affect. Messages that belong to a form or
list stay inline. Motion is CSS only and follows both reduced-motion settings.
