-- Off-chain creator profile (owned by modules::creators, docs/decisiones/0010).
-- Written only through PUT /api/creators/{handle}/profile with a SEP-53
-- signature from the handle's owner. Never on-chain: names, bios and photos
-- are personal data (docs/idea.md, section 6).
-- Empty fields are stored as NULL.
CREATE TABLE profiles (
    handle       TEXT    PRIMARY KEY NOT NULL REFERENCES creators (handle),
    display_name TEXT,
    bio          TEXT,
    avatar_url   TEXT,
    -- Unix seconds of the signed timestamp of the saved update. A new update
    -- must carry a newer one, so a captured request cannot be replayed.
    updated_at   INTEGER NOT NULL
);
