CREATE INDEX IF NOT EXISTS journal_object_sequence ON l400_catalog.journal(object_id,sequence);
CREATE TABLE IF NOT EXISTS l400_catalog.journal_receivers (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    object_id bigint NOT NULL REFERENCES l400_catalog.objects(id) ON DELETE RESTRICT,
    name text NOT NULL CHECK (name ~ '^[A-Z][A-Z0-9_]{0,62}$'),
    captured_library text NOT NULL CHECK (captured_library ~ '^[A-Z][A-Z0-9_]{0,62}$'),
    captured_file text NOT NULL CHECK (captured_file ~ '^[A-Z][A-Z0-9_]{0,62}$'),
    entry_count bigint NOT NULL CHECK (entry_count BETWEEN 0 AND 4096),
    logical_bytes bigint NOT NULL CHECK (logical_bytes BETWEEN 0 AND 16777216),
    first_sequence bigint,
    last_sequence bigint,
    created_uid bigint NOT NULL CHECK (created_uid BETWEEN 0 AND 4294967294),
    created_job text NOT NULL CHECK (created_job ~ '^[0-9a-f]{32}$'),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp() CHECK (isfinite(created_at)),
    UNIQUE(object_id,name), UNIQUE(id,object_id),
    CHECK ((entry_count=0 AND first_sequence IS NULL AND last_sequence IS NULL) OR
           (entry_count>0 AND first_sequence IS NOT NULL AND last_sequence IS NOT NULL AND first_sequence>0 AND last_sequence>=first_sequence))
);
CREATE TABLE IF NOT EXISTS l400_catalog.journal_receiver_entries (
    receiver_id bigint NOT NULL,
    sequence bigint NOT NULL CHECK (sequence>0),
    object_id bigint NOT NULL,
    member text NOT NULL CHECK (member ~ '^[A-Z][A-Z0-9_]{0,62}$'),
    rrn bigint NOT NULL CHECK (rrn>0),
    operation text NOT NULL CHECK (operation IN ('INSERT','UPDATE','DELETE')),
    actor text NOT NULL CHECK (octet_length(actor) BETWEEN 1 AND 63 AND actor !~ '[[:cntrl:]]'),
    transaction_id xid8 NOT NULL,
    recorded_at timestamptz NOT NULL CHECK (isfinite(recorded_at)),
    before_image jsonb, after_image jsonb,
    PRIMARY KEY(receiver_id,sequence),
    FOREIGN KEY(receiver_id,object_id) REFERENCES l400_catalog.journal_receivers(id,object_id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS l400_catalog.journal_receiver_events (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    object_id bigint NOT NULL,
    receiver_id bigint NOT NULL,
    name text NOT NULL CHECK (name ~ '^[A-Z][A-Z0-9_]{0,62}$'),
    operation text NOT NULL CHECK (operation IN ('CREATE','DELETE')),
    entry_count bigint NOT NULL CHECK (entry_count BETWEEN 0 AND 4096),
    logical_bytes bigint NOT NULL CHECK (logical_bytes BETWEEN 0 AND 16777216),
    first_sequence bigint, last_sequence bigint,
    actor_uid bigint NOT NULL CHECK (actor_uid BETWEEN 0 AND 4294967294),
    actor_job text NOT NULL CHECK (actor_job ~ '^[0-9a-f]{32}$'),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp() CHECK (isfinite(recorded_at))
);
CREATE INDEX IF NOT EXISTS journal_receiver_event_object ON l400_catalog.journal_receiver_events(object_id,id);
REVOKE ALL ON l400_catalog.journal_receivers,l400_catalog.journal_receiver_entries,l400_catalog.journal_receiver_events FROM PUBLIC;
REVOKE ALL ON SEQUENCE l400_catalog.journal_receivers_id_seq,l400_catalog.journal_receiver_events_id_seq FROM PUBLIC;
UPDATE l400_catalog.version SET version=7 WHERE singleton;
