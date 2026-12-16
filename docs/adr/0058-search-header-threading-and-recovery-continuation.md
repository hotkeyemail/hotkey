# Search, header threading and recovery continuation

Date: 2026-11-19

Search accepts literal sender/recipient substring filters, UTC calendar-day bounds,
mailbox names and attachment metadata predicates. Text remains escaped FTS phrases.
All predicates apply to one matching message. Conversation search chooses the newest
matching message before applying the cursor, so older matches in the same thread do
not reappear on later pages. Empty text plus filters is valid; unknown mailbox names
produce no matches. Typed filters support mailbox IDs and optional message grouping.
Cross-account search merges by arrival, account and message identity and returns
coverage for every participating account. Role-based unified conversation lists omit
accounts without that role. The desktop still exposes only unified Inbox navigation;
the other unified operations are engine APIs.

For providers without thread identities, RFC Message-ID, References and In-Reply-To
connect durable account-local placeholders, including missing parents and messages
that bridge existing threads. Merges share the message transaction and preserve the
oldest local thread. Provider-supplied grouping stays authoritative. Parent deletion
must retain referenced placeholders; the full sync suite exposed an attempted thread
deletion violating that foreign key, now covered by a late-reply regression. Existing
providerless mail is seeded by Message-ID on migration; historical references are not
reparsed in bulk. Cross-folder deduplication remains second-adapter work.

Repeated restarts with a lost send response and delayed Sent visibility must produce
one send attempt. Credential rejection followed by expired-history reconciliation
must retain queued offline intent on both label and folder providers. These cases
extend the existing crash/disk-full, draft and outbox recovery tests. The behavioral
[provider contract](../engine/provider-contract.md) maps these obligations to evidence.
Daily use, real-token recovery, native HTML isolation and performance acceptance are
separate gates and remain open.
