-- What is stored of a code (an authorization code, a refresh token, a password
-- reset or invitation link, a SMART launch) is its SHA-256 in lowercase hex,
-- and no longer the code. The codes already stored are hashed where they are,
-- so each still answers to whoever holds it.
UPDATE authorization_code
SET code = encode(sha256(convert_to(code, 'UTF8')), 'hex');

ALTER TABLE authorization_code RENAME COLUMN code TO code_hash;
