# Derived mail HTML

Date: 2026-11-19

The engine derives HTML from stored raw MIME at read time using the approved
ammonia 4.2.5. Parsing/sanitizing runs in blocking work with two concurrent slots;
HTML larger than 4 MiB and missing raw copies retain the plain-text reader.
No sanitized copy is persisted. The desktop adds an opaque-origin sandboxed frame,
no script/origin/navigation grants, a no-referrer policy and a deny-network CSP.

This initial conservative policy removes links, image sources and styling.
An explicit remote-image loader and inline CID display remain unfinished;
do not claim the complete content-reading feature or native isolation acceptance.
Automated hostile-input and frame-policy tests cover the implemented boundary.
