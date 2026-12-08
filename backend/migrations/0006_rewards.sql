-- Supporter rewards with ACTA (docs/decisiones/0012).

-- What a creator asks of a supporter and what it unlocks (owned by
-- modules::creators, like the profile). Written only through
-- PUT /api/creators/{handle}/rewards with a SEP-53 signature from the
-- handle's owner. Never on-chain: the exclusive text and link are only for
-- holders of the creator's supporter credential. A creator without a row
-- asks for the default threshold and unlocks nothing.
CREATE TABLE creator_rewards (
    handle         TEXT    PRIMARY KEY NOT NULL REFERENCES creators (handle),
    -- Tips (not coffees, not amount) a wallet must have given the creator.
    threshold      INTEGER NOT NULL CHECK (threshold BETWEEN 1 AND 1000),
    -- NULL when empty.
    exclusive_text TEXT,
    exclusive_url  TEXT,
    -- Unix seconds of the signed timestamp of the saved update. A new update
    -- must carry a newer one, so a captured request cannot be replayed.
    updated_at     INTEGER NOT NULL
);

-- Supporter credentials issued by the platform (owned by modules::rewards).
-- This table, not the vault, says who holds a credential: anyone can issue
-- into an ACTA vault, so only a row whose issue transaction the backend
-- built, checked, signed and saw confirmed counts. The chain is read only to
-- honor a revocation by the holder. Times are unix seconds.
CREATE TABLE supporter_credentials (
    -- Creator's wallet (G...), the one in the `tips` table.
    creator      TEXT    NOT NULL REFERENCES creators (owner),
    -- Supporter's wallet (G...): owner of the vault.
    supporter    TEXT    NOT NULL,
    vc_id        TEXT    NOT NULL,
    -- The supporter's ACTA vault (C...), derived from the factory and the wallet.
    vault        TEXT    NOT NULL,
    -- pending: issuing, or its transaction was sent and is not confirmed
    -- yet; issued: confirmed on-chain; failed: the last attempt failed (a new
    -- claim retries); revoked: the holder revoked it in their vault.
    status       TEXT    NOT NULL CHECK (status IN ('pending', 'issued', 'failed', 'revoked')),
    -- The signed issue transaction of the current attempt, stored right
    -- before it is sent so a later claim checks (or sends again) that same
    -- transaction instead of building a second one. Hash in hex; expires_at
    -- is its maxTime.
    tx_hash      TEXT,
    signed_xdr   TEXT,
    expires_at   INTEGER,
    -- Last failure, for the logs and operators. Never shown to the browser.
    error        TEXT,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL,
    issued_at    INTEGER,
    -- Last time the vault was asked whether the holder revoked it.
    checked_at   INTEGER,
    PRIMARY KEY (creator, supporter)
);
