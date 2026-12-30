-- An address is unique in its tenant (`unique_email_idx`), whatever its
-- role, and one address may own several tenants.
DROP INDEX owner_unique_idx;
