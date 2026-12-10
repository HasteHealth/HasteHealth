-- The secret of a TOTP credential is in tenant_secret. The columns that held
-- it before are dropped here: no server reads them since the one that came
-- with 20261202120000_copy_user_mfa_secrets_again, and a server from before
-- that one names them, so none of those may still be running.

-- No credential is written between the check and the drop.
LOCK TABLE user_mfa_credential IN ACCESS EXCLUSIVE MODE;

-- A secret that is only in a row would be lost with the columns. The copies
-- left it there when the key that security.aes_key names does not decrypt it,
-- so no server could use it either.
DO $$
DECLARE
    only_in_a_row bigint;
BEGIN
    SELECT count(*) INTO only_in_a_row
    FROM user_mfa_credential credential
    WHERE credential.secret_ciphertext IS NOT NULL
        AND NOT EXISTS (
            SELECT 1 FROM tenant_secret secret
            WHERE secret.tenant = credential.tenant
                AND secret.kind = 'mfa_totp'
                AND secret.owner = credential.id::text
        );

    IF only_in_a_row > 0 THEN
        RAISE EXCEPTION '% MFA credential(s) have their secret only in user_mfa_credential.secret_ciphertext, with no mfa_totp secret in tenant_secret. No server reads it there, and dropping the column would delete it. Delete those credentials (their users enrol again), then migrate again.', only_in_a_row;
    END IF;
END
$$;

ALTER TABLE user_mfa_credential
DROP CONSTRAINT user_mfa_credential_own_secret,
DROP COLUMN secret_ciphertext,
DROP COLUMN secret_nonce,
DROP COLUMN key_id;
