-- no-transaction
-- The rows of one slot of a project, in the order written: what the reader of
-- a split project's slot asks for (`get_sequence` with a slot). Without it a
-- slot's read walks every row of the project and discards 63 of 64.
--
-- Built without blocking writes to `resources`, which is why this migration
-- runs outside a transaction and holds one statement. A build that fails
-- leaves an invalid index of this name behind: drop it
-- (`DROP INDEX resources_slot_sequence_idx`) and migrate again.
CREATE INDEX CONCURRENTLY resources_slot_sequence_idx ON resources (tenant, project, resource_slot (resource_type, id), sequence);
