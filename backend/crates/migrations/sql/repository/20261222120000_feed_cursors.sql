-- `search_index_locks` becomes `feed_cursors`: a consumer's place in each
-- project's rows of `resources`, and the lease of the worker reading from it.
--
-- A worker used to hold a cursor's row lock, and so a transaction and a
-- connection, from before it read a batch until the search index had taken
-- it. It now leases the cursor instead: `owner` holds it until
-- `lease_expires_at`, renewed while the batch is in flight, and the cursor
-- moves only for the lease that read from it (`owner` and `epoch` still
-- match). No transaction is open during a batch, and one statement finds and
-- claims the cursors that have rows to read.
--
-- `backend` becomes `consumer`, as text: the two search backends keep their
-- names, and a consumer that is not a search backend can be added without a
-- row for every project.

-- A worker of the old version holds a row lock here while it indexes a
-- batch. Waiting for it keeps the copy below from reading a position it is
-- about to move.
LOCK TABLE search_index_locks IN ACCESS EXCLUSIVE MODE;

CREATE TABLE
    feed_cursors (
        tenant TEXT NOT NULL,
        project TEXT NOT NULL,
        consumer TEXT NOT NULL,
        -- Every row of the project at or below this sequence has been consumed.
        position BIGINT NOT NULL DEFAULT 0,
        -- The worker that holds the lease until `lease_expires_at`, if any.
        owner TEXT,
        lease_expires_at TIMESTAMPTZ,
        -- Set at every claim from `feed_cursors_epoch_seq`, so a later lease
        -- of any cursor has a higher epoch than an earlier one.
        epoch BIGINT NOT NULL DEFAULT 0,
        created_at TIMESTAMPTZ NOT NULL DEFAULT now (),
        updated_at TIMESTAMPTZ NOT NULL DEFAULT now (),
        PRIMARY KEY (tenant, project, consumer),
        FOREIGN KEY (tenant) REFERENCES tenants (id) ON DELETE CASCADE,
        FOREIGN KEY (tenant, project) REFERENCES projects (tenant, id) ON DELETE CASCADE
    );

CREATE SEQUENCE feed_cursors_epoch_seq;

INSERT INTO
    feed_cursors (tenant, project, consumer, position, created_at, updated_at)
SELECT
    tenant,
    project,
    backend::TEXT,
    index_sequence_position,
    created_at,
    updated_at
FROM
    search_index_locks;

CREATE TRIGGER update_modified_time BEFORE
UPDATE ON feed_cursors FOR EACH ROW EXECUTE PROCEDURE update_modified_column ();

DROP TRIGGER create_search_index_locks ON projects;

DROP FUNCTION create_search_index_locks_for_project ();

DROP TABLE search_index_locks;

DROP TYPE search_index_backend;

-- A new project gets a cursor for each search backend, at the start of its
-- rows, whichever backend its workers index into.
CREATE FUNCTION create_feed_cursors_for_project () RETURNS TRIGGER AS $$
BEGIN
    INSERT INTO feed_cursors (tenant, project, consumer)
    VALUES (NEW.tenant, NEW.id, 'elasticsearch'), (NEW.tenant, NEW.id, 'postgres');
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER create_feed_cursors
AFTER INSERT ON projects FOR EACH ROW
EXECUTE PROCEDURE create_feed_cursors_for_project ();
