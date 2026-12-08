-- Contract whose events this database holds (owned by indexer::store).
-- Single row, written on the first start. The backend refuses to start when
-- CONTRACT_ID differs, so events of two contracts never mix in one database.
-- Separate migration (not an edit of 0001) so databases created with 0001
-- keep migrating: sqlx rejects a changed migration that was already applied.
CREATE TABLE indexed_contract (
    id          INTEGER PRIMARY KEY CHECK (id = 1),
    contract_id TEXT    NOT NULL
);
