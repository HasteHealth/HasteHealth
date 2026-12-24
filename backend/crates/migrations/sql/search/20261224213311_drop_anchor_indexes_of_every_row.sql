-- Written by hand. The anchor's parameter indexes are now declared over the
-- rows that are resources (`WHERE deleted_at IS NULL`, named `_live`), which
-- the migration before this one created: a row that remembers a delete is in
-- none of them. These are the indexes they replace, which held every row. A
-- search names `deleted_at IS NULL` and so reads the new ones.
DROP INDEX IF EXISTS idx_r4_resource_idx__lastupdated_end;
DROP INDEX IF EXISTS idx_r4_resource_idx__lastupdated_start;
DROP INDEX IF EXISTS idx_r4_resource_idx__source;
DROP INDEX IF EXISTS idx_r5_resource_idx__in_id;
DROP INDEX IF EXISTS idx_r5_resource_idx__language_code;
DROP INDEX IF EXISTS idx_r5_resource_idx__lastupdated_end;
DROP INDEX IF EXISTS idx_r5_resource_idx__lastupdated_start;
DROP INDEX IF EXISTS idx_r5_resource_idx__source;
