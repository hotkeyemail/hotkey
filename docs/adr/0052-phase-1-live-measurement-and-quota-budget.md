# Phase 1 live measurement and quota budget

Date: 2026-11-19

The fresh-sign-in baseline reached the initial header checkpoint at the 405-second
sample (650 stored messages, 989 requests, 16,317 estimated units, four rate-limit
responses, 38.8 seconds of retry backoff). A normal Hotkey process overlapped part
of that run, so it could not determine the quota in isolation.

The user closed the normal app. A separate fresh-sign-in, read-only observation
then waited 61 seconds and used at most four concurrent metadata reads. It stopped
on a rate-limit response after 304 requests / 6,080 estimated units in 33 seconds.
Retain the plan’s 6,000-unit budget; do not rely on the console’s previous 15,000
allowance. This observes throttling near the documented limit, not Google’s exact
server configuration. The helper is opt-in, keeps credentials in memory, and makes
no provider writes or local mail database.

Local checks and both live tests passed. No pre-change live baseline was captured;
no before/after elapsed-time speedup is claimed. On 2026-11-19 the user explicitly
accepted closing Phase 1 with this comparison limitation documented. Phase 1 is
closed as stable within its accepted scope. Five-minute first-run timing,
quota budgeting and concurrency acceptance remain Phase 2 work. See
the evidence record.
