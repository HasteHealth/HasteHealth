-- A worker splits a project whose run is far behind (the worker's
-- `split_lag_rows`), and a project split that way is merged again by a worker
-- once it is quiet: its cursor is marked `merges_when_quiet` for as long as it
-- is split. A project that `admin index split` split is not marked, and stays
-- split until `admin index merge` merges it.
ALTER TABLE feed_cursors
ADD COLUMN merges_when_quiet BOOLEAN NOT NULL DEFAULT FALSE;
