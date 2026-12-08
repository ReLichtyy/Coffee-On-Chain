-- Funding goals held in Trustless Work escrows (owned by modules::goals,
-- docs/decisiones/0011). The money lives in the escrow contract on-chain;
-- these tables record which escrow belongs to which creator, who contributed
-- how much (to refund them), and which platform steps already ran.
-- Amounts are i128 token units as decimal TEXT, like 0001: never SUM them in
-- SQL, aggregate in Rust. Times are unix seconds.

CREATE TABLE goals (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    handle      TEXT    NOT NULL REFERENCES creators (handle),
    -- Creator's wallet when the goal was created: the escrow's service
    -- provider and receiver.
    creator     TEXT    NOT NULL,
    title       TEXT    NOT NULL,
    description TEXT    NOT NULL,
    target      TEXT    NOT NULL,
    deadline    INTEGER NOT NULL,
    -- draft: escrow deploy prepared, not signed yet. Several drafts per
    -- creator may exist; only one goal may be live (see the index below).
    status      TEXT    NOT NULL CHECK (status IN
                    ('draft', 'active', 'completed', 'released', 'refunding', 'refunded', 'expired')),
    escrow_id   TEXT,
    -- What the creator attached when marking the goal completed.
    evidence    TEXT,
    -- Hashes of the on-chain steps, set once each step succeeded. The worker
    -- uses them to resume a goal where it stopped.
    deploy_tx   TEXT,
    complete_tx TEXT,
    approve_tx  TEXT,
    release_tx  TEXT,
    dispute_tx  TEXT,
    resolve_tx  TEXT,
    -- Last failure of a platform step (approve, release, dispute, resolve);
    -- cleared when the goal moves on. Never shown to the browser.
    last_error  TEXT,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

-- One live goal per creator (docs/decisiones/0011).
CREATE UNIQUE INDEX goals_one_live_per_creator ON goals (handle)
    WHERE status IN ('active', 'completed', 'refunding');
CREATE UNIQUE INDEX goals_by_escrow ON goals (escrow_id) WHERE escrow_id IS NOT NULL;
CREATE INDEX goals_by_status ON goals (status, deadline);
CREATE INDEX goals_by_handle ON goals (handle, id DESC);

-- One row per confirmed `fund_escrow` transaction sent through the backend.
-- What the refund pays back, per contributor.
CREATE TABLE goal_contributions (
    tx_hash     TEXT    PRIMARY KEY NOT NULL,
    goal_id     INTEGER NOT NULL REFERENCES goals (id),
    contributor TEXT    NOT NULL,
    amount      TEXT    NOT NULL,
    created_at  INTEGER NOT NULL
);

CREATE INDEX goal_contributions_by_goal ON goal_contributions (goal_id, created_at DESC);

-- Transactions the backend prepared for a wallet to sign (deploy by the
-- creator, fund by a contributor, complete by the creator). The signed copy
-- must be this exact transaction; it is sent once and then marked applied.
CREATE TABLE goal_transactions (
    id           TEXT    PRIMARY KEY NOT NULL,
    goal_id      INTEGER NOT NULL REFERENCES goals (id),
    kind         TEXT    NOT NULL CHECK (kind IN ('deploy', 'fund', 'complete')),
    signer       TEXT    NOT NULL,
    -- fund only: token units the contributor sends.
    amount       TEXT,
    -- complete only: evidence the creator attached.
    evidence     TEXT,
    unsigned_xdr TEXT    NOT NULL,
    tx_hash      TEXT    NOT NULL,
    applied_at   INTEGER,
    created_at   INTEGER NOT NULL
);

CREATE INDEX goal_transactions_by_goal ON goal_transactions (goal_id);
