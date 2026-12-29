-- When a tenant key was last wrapped: when it was created, or when
-- `admin keys rewrap` moved it under another platform key. wrapped_by names
-- the platform key; this is the date of the change.
ALTER TABLE tenant_key
ADD COLUMN wrapped_at TIMESTAMPTZ NOT NULL DEFAULT now ();

-- A key that exists was wrapped when it was created.
UPDATE tenant_key
SET
    wrapped_at = created_at;
