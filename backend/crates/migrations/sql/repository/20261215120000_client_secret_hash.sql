-- The hash of each client's secret. The server never reads a client secret
-- back: it checks the secret a client presents against the hash. So this
-- table holds hashes and needs no key.
CREATE TABLE
    client_secret_hash (
        tenant text NOT NULL,
        project text NOT NULL,
        -- The id of the ClientApplication the secret belongs to.
        client_id text NOT NULL,
        -- The Argon2id hash in the PHC string format, which carries its salt
        -- and its parameters.
        hash text NOT NULL,
        -- When the secret was last set.
        set_at TIMESTAMPTZ NOT NULL DEFAULT now (),
        CONSTRAINT client_secret_hash_pkey PRIMARY KEY (tenant, project, client_id),
        CONSTRAINT fk_tenant FOREIGN KEY (tenant) REFERENCES tenants (id) ON DELETE CASCADE,
        CONSTRAINT fk_project FOREIGN KEY (tenant, project) REFERENCES projects (tenant, id) ON DELETE CASCADE,
        -- Only a hash is stored here, never the secret itself.
        CONSTRAINT client_secret_hash_argon2id CHECK (hash LIKE '$argon2id$%')
    );
