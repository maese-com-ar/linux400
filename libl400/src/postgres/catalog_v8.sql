-- V8. Preserve private grants and all existing roles. Lists are empty on
-- upgrade. An attached file cannot be deleted without explicit detachment.
CREATE TABLE l400_catalog.authorization_lists (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text UNIQUE NOT NULL CHECK (name ~ '^[A-Z][A-Z0-9_]{0,62}$'),
    revision bigint NOT NULL DEFAULT 1 CHECK (revision > 0),
    owner_uid bigint NOT NULL CHECK (owner_uid BETWEEN 0 AND 4294967294)
);
CREATE TABLE l400_catalog.list_users (
    list_id bigint NOT NULL REFERENCES l400_catalog.authorization_lists(id) ON DELETE CASCADE,
    uid bigint NOT NULL CHECK (uid BETWEEN 0 AND 4294967294),
    profile text NOT NULL CHECK (profile <> ''),
    authority smallint NOT NULL CHECK (authority BETWEEN 0 AND 2),
    PRIMARY KEY(list_id,uid),
    UNIQUE(list_id,profile)
);
CREATE TABLE l400_catalog.list_objects (
    object_id bigint PRIMARY KEY REFERENCES l400_catalog.objects(id) ON DELETE RESTRICT,
    list_id bigint NOT NULL REFERENCES l400_catalog.authorization_lists(id) ON DELETE RESTRICT
);
CREATE INDEX list_objects_by_list ON l400_catalog.list_objects(list_id,object_id);
CREATE TABLE l400_catalog.list_audit (
    sequence bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    list_id bigint NOT NULL,
    name text NOT NULL,
    revision bigint NOT NULL,
    operation text NOT NULL,
    actor_uid bigint NOT NULL,
    actor_job text NOT NULL,
    object_id bigint,
    subject_uid bigint,
    before_authority smallint,
    after_authority smallint,
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
REVOKE ALL ON l400_catalog.authorization_lists, l400_catalog.list_users,
    l400_catalog.list_objects, l400_catalog.list_audit FROM PUBLIC;
REVOKE ALL ON SEQUENCE l400_catalog.authorization_lists_id_seq,
    l400_catalog.list_audit_sequence_seq FROM PUBLIC;
UPDATE l400_catalog.version SET version=8 WHERE singleton;
