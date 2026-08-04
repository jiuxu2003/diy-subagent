CREATE TABLE IF NOT EXISTS project_roots (
  path TEXT PRIMARY KEY NOT NULL,
  is_current INTEGER NOT NULL DEFAULT 0 CHECK (is_current IN (0, 1)),
  last_used_at_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS ix_project_roots_last_used_at_ms
  ON project_roots(last_used_at_ms DESC);

PRAGMA user_version = 2;
