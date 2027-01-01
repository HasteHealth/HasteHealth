-- An address is unique in its tenant (`unique_email_idx`), whatever its
-- role, and one address may own several tenants.
DROP INDEX owner_unique_idx;

-- What an address has one of is the tenant it creates through sign-up,
-- however the address is cased: `signup_email` is that address, NULL for a
-- tenant no sign-up created (the system tenant, one an operator creates).
ALTER TABLE tenants
ADD COLUMN signup_email TEXT;

-- A tenant from before takes the address of an owner who has accepted. Of
-- several tenants with one address, the first created takes it.
UPDATE tenants
SET signup_email = owner.email
FROM (
    SELECT DISTINCT ON (lower(an_owner.email)) an_owner.tenant, an_owner.email
    FROM (
        SELECT DISTINCT ON (tenant) tenant, email
        FROM users
        WHERE role = 'owner' AND email_verified AND email IS NOT NULL
        ORDER BY tenant, updated_at, id
    ) AS an_owner
    JOIN tenants AS its_tenant ON its_tenant.id = an_owner.tenant
    ORDER BY lower(an_owner.email), its_tenant.created_at, its_tenant.id
) AS owner
WHERE tenants.id = owner.tenant;

CREATE UNIQUE INDEX tenant_signup_email_idx ON tenants USING btree (lower(signup_email));
