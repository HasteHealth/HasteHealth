-- The latest time step whose code a TOTP credential accepted. A code is
-- accepted once (RFC 6238, section 5.2): a later code must be of a later step.
ALTER TABLE user_mfa_credential ADD COLUMN last_used_step BIGINT;
