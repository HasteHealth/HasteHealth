-- A busy project can be split into slots, so that as many workers as it has
-- slots index it at once: a slot is a stream of the project's rows with a
-- cursor and a lease of its own.
--
-- A resource's slot is fixed by its type and id, so every version of a
-- resource is in one slot and reaches a consumer in the order written. It is
-- the low four bits of the first byte of the SHA-256 of `<type>/<id>`: the same
-- on every Postgres version and machine, which Postgres's own hash functions
-- do not promise. A slot is held in an index (the next migration) and named by
-- the cursors below, so one that changed would have a consumer skip rows.
--
-- `decode(replace(...), 'escape')` is the text as its bytes. `convert_to` is
-- not immutable, which an index expression has to be.
CREATE FUNCTION resource_slot (resource_type TEXT, id TEXT) RETURNS INTEGER LANGUAGE sql IMMUTABLE PARALLEL SAFE
RETURN get_byte(sha256(decode(replace(resource_type || '/' || id, '\', '\\'), 'escape')), 0) & 15;

-- `slot` is -1 on the cursor of a whole project, which every project has for
-- each consumer, and 0 to 15 on the cursor of one slot of a project that is
-- split.
--
-- A split project keeps its whole-project cursor, marked `split`, and does not
-- use it: no worker claims it and its position does not move while the project
-- is split. The project is indexed through its slots' cursors alone. The row
-- stays as the mark that the project is split and as the cursor a merge puts
-- the position back into, after which it is claimed again.
ALTER TABLE feed_cursors
ADD COLUMN slot SMALLINT NOT NULL DEFAULT -1,
ADD COLUMN split BOOLEAN NOT NULL DEFAULT FALSE,
DROP CONSTRAINT feed_cursors_pkey,
ADD PRIMARY KEY (tenant, project, consumer, slot);
