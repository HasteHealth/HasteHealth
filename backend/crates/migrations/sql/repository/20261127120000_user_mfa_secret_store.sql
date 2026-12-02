-- The secret of a TOTP credential is stored in tenant_secret, encrypted under
-- the tenant's own key: the mfa_totp secret whose owner is the credential's
-- id. A credential no longer holds it in its own row.
--
-- The columns that held it stay for the credentials created before, whose
-- secret is read from them until it has been copied to tenant_secret. A new
-- credential leaves them empty.
ALTER TABLE user_mfa_credential
ALTER COLUMN secret_ciphertext
DROP NOT NULL,
ALTER COLUMN secret_nonce
DROP NOT NULL,
ALTER COLUMN key_id
DROP NOT NULL,
-- A credential has all three or none of them.
ADD CONSTRAINT user_mfa_credential_own_secret CHECK (
    (secret_ciphertext IS NULL) = (secret_nonce IS NULL)
    AND (secret_ciphertext IS NULL) = (key_id IS NULL)
);

-- A credential's secret goes with the credential, however the credential
-- goes: deleted on its own, or with its user.
CREATE FUNCTION delete_user_mfa_credential_secret () RETURNS trigger AS $$
BEGIN
    DELETE FROM tenant_secret
    WHERE tenant = OLD.tenant AND kind = 'mfa_totp' AND owner = OLD.id::text;
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER delete_secret
AFTER DELETE ON user_mfa_credential FOR EACH ROW
EXECUTE FUNCTION delete_user_mfa_credential_secret ();
