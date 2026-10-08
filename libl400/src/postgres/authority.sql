-- Atomic catalog migration from version 1. Existing files remain owner-only.
CREATE TABLE l400_catalog.authorities (
    object_id bigint NOT NULL REFERENCES l400_catalog.objects(id) ON DELETE CASCADE,
    kind text NOT NULL CHECK (kind IN ('USER','GROUP','PUBLIC')),
    subject_id bigint NOT NULL CHECK (subject_id BETWEEN 0 AND 4294967295),
    subject_name text NOT NULL,
    authority smallint NOT NULL CHECK (authority BETWEEN 0 AND 3),
    CHECK (kind <> 'PUBLIC' OR subject_id = 0),
    PRIMARY KEY (object_id, kind, subject_id)
);
CREATE TABLE l400_catalog.authority_audit (
    sequence bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    object_id bigint NOT NULL,
    library text NOT NULL,
    name text NOT NULL,
    actor_uid bigint NOT NULL,
    job_id text NOT NULL,
    kind text NOT NULL,
    subject_id bigint NOT NULL,
    before_authority smallint,
    after_authority smallint,
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
REVOKE ALL ON l400_catalog.authorities,l400_catalog.authority_audit FROM PUBLIC;
UPDATE l400_catalog.version SET version=2 WHERE singleton;
