# Durable message state ahead of the storage gate

Date: 2026-11-18

The user chose to build per-account SQLite mail storage before the
[measurement gate](../engine/storage.md#experiment-and-decision-gate) is satisfied,
limited to the smallest schema the organizing commands need. Consequences:

- Each account's `mail.sqlite` holds only message state (folder, unread) and
  pending changes. Message headers, bodies, raw MIME, attachments and FTS are not
  stored; the gate still applies to them, to backfill and to search.
- Fixture accounts use these databases under `fixture-mail/<id>/`, apart from real
  accounts' data. Their content stays synthetic; their state survives restarts.
- The engine's `Mailbox` seam is asynchronous (boxed std futures, no runtime in
  the engine), because the approved SQLite wrapper is async. A recorded change and
  its pending row commit in one transaction under the shared durability settings.
- Pending changes store the value they set, never a toggle, so a later
  synchronizer can replay them safely. Nothing reads or synchronizes them yet.
- The command interface is still under evaluation, not adopted, and is not yet
  exposed over IPC.
