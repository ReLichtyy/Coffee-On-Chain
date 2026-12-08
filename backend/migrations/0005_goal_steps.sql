-- Hardening of the goals module (docs/decisiones/0011, "Idempotencia").

-- Engagement id sent to Trustless Work when the draft was prepared. The
-- backend compares it with the deployed escrow before activating the goal.
-- NULL for drafts prepared before this column existed.
ALTER TABLE goals ADD COLUMN engagement_id TEXT;

-- Backoff of the platform steps: consecutive failures of the goal's last
-- platform step and when the worker may try again (NULL: now). Reset when a
-- step is recorded or the goal changes state.
ALTER TABLE goals ADD COLUMN step_failures INTEGER NOT NULL DEFAULT 0;
ALTER TABLE goals ADD COLUMN retry_at INTEGER;

-- A goal that is refunding no longer blocks the creator's next goal: the
-- refund is the platform's cleanup, and an expired goal that receives a late
-- contribution must be able to move to refunding even if the creator already
-- started another one.
DROP INDEX goals_one_live_per_creator;
CREATE UNIQUE INDEX goals_one_live_per_creator ON goals (handle)
    WHERE status IN ('active', 'completed');

-- Platform transactions (approve, release, dispute, resolve), stored signed
-- right before they are sent. If the backend stops before recording the
-- step, the next attempt asks the RPC for this hash (and re-sends this same
-- transaction while it can still land) instead of building a second one.
CREATE TABLE goal_platform_txs (
    tx_hash      TEXT    PRIMARY KEY NOT NULL,
    goal_id      INTEGER NOT NULL REFERENCES goals (id),
    step         TEXT    NOT NULL CHECK (step IN ('approve', 'release', 'dispute', 'resolve')),
    signed_xdr   TEXT    NOT NULL,
    created_at   INTEGER NOT NULL,
    -- Set when the step is recorded on the goal.
    confirmed_at INTEGER
);

CREATE INDEX goal_platform_txs_open ON goal_platform_txs (goal_id, step) WHERE confirmed_at IS NULL;

-- The worker checks every prepared transaction that was never applied (a
-- wallet may have sent it to the network without coming back).
CREATE INDEX goal_transactions_open ON goal_transactions (kind) WHERE applied_at IS NULL;
