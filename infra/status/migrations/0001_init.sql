CREATE TABLE results (
  id INTEGER PRIMARY KEY,
  monitor_id TEXT NOT NULL,
  location TEXT NOT NULL,
  checked_at INTEGER NOT NULL,
  outcome TEXT NOT NULL CHECK (outcome IN ('up', 'degraded', 'down')),
  latency_ms INTEGER
);

CREATE INDEX results_monitor_checked ON results (monitor_id, checked_at);

CREATE TABLE rollups (
  monitor_id TEXT NOT NULL,
  location TEXT NOT NULL,
  bucket_start INTEGER NOT NULL,
  up INTEGER NOT NULL,
  degraded INTEGER NOT NULL,
  down INTEGER NOT NULL,
  p50_ms INTEGER,
  p95_ms INTEGER,
  PRIMARY KEY (monitor_id, location, bucket_start)
) WITHOUT ROWID;

CREATE TABLE monitor_state (
  monitor_id TEXT PRIMARY KEY,
  state TEXT NOT NULL CHECK (state IN ('up', 'degraded', 'down')),
  consecutive_failures INTEGER NOT NULL,
  consecutive_successes INTEGER NOT NULL,
  changed_at INTEGER NOT NULL,
  last_checked_at INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE incidents (
  id INTEGER PRIMARY KEY,
  monitor_id TEXT NOT NULL,
  opened_at INTEGER NOT NULL,
  closed_at INTEGER
);

CREATE INDEX incidents_monitor_opened ON incidents (monitor_id, opened_at);

CREATE TABLE webhook_deliveries (
  id INTEGER PRIMARY KEY,
  incident_id INTEGER REFERENCES incidents (id),
  monitor_id TEXT NOT NULL,
  attempt INTEGER NOT NULL,
  attempted_at INTEGER NOT NULL,
  status_code INTEGER,
  failure TEXT
);

CREATE TABLE cron_runs (
  kind TEXT PRIMARY KEY CHECK (kind IN ('check', 'prune')),
  completed_at INTEGER NOT NULL
) WITHOUT ROWID;
