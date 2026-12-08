-- Read model built from the CoffeeOnChain contract events.
-- Amounts are i128 token units stored as decimal TEXT (SQLite integers are
-- 64-bit). Never SUM them in SQL: aggregate in Rust.
-- Event ids come from Stellar RPC as "<19-digit toid>-<10-digit index>",
-- zero padded, so ordering them as text is chronological.

-- One row per `register` event (owned by modules::creators).
CREATE TABLE creators (
    owner             TEXT    PRIMARY KEY NOT NULL,
    handle            TEXT    NOT NULL UNIQUE,
    -- Price at registration. `set_price` emits no event, so this can be stale.
    price             TEXT    NOT NULL,
    event_id          TEXT    NOT NULL UNIQUE,
    registered_ledger INTEGER NOT NULL,
    registered_at     TEXT    NOT NULL
);

-- One row per `tip` event (owned by modules::tips).
CREATE TABLE tips (
    event_id   TEXT    PRIMARY KEY NOT NULL,
    creator    TEXT    NOT NULL,
    supporter  TEXT    NOT NULL,
    amount     TEXT    NOT NULL,
    coffees    INTEGER NOT NULL,
    message    TEXT    NOT NULL,
    ledger     INTEGER NOT NULL,
    closed_at  TEXT    NOT NULL,
    tx_hash    TEXT    NOT NULL
);

CREATE INDEX tips_by_creator ON tips (creator, event_id DESC);
CREATE INDEX tips_by_creator_supporter ON tips (creator, supporter);

-- Where the indexer resumes (owned by indexer::store). Single row.
CREATE TABLE indexer_state (
    id         INTEGER PRIMARY KEY CHECK (id = 1),
    cursor     TEXT    NOT NULL,
    updated_at TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
