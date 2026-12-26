ALTER TABLE l400_catalog.objects ADD COLUMN text text NOT NULL DEFAULT '';
ALTER TABLE l400_catalog.objects ADD COLUMN created_at timestamptz;
ALTER TABLE l400_catalog.objects ALTER COLUMN created_at SET DEFAULT clock_timestamp();
ALTER TABLE l400_catalog.objects ADD COLUMN changed_at timestamptz;
ALTER TABLE l400_catalog.objects ALTER COLUMN changed_at SET DEFAULT clock_timestamp();
-- A permanent file deletion must not erase its committed record history.
ALTER TABLE l400_catalog.journal DROP CONSTRAINT journal_object_id_fkey;
CREATE TABLE l400_catalog.object_audit (
    sequence bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    object_id bigint NOT NULL,
    actor_uid bigint NOT NULL,
    job_id text NOT NULL,
    operation text NOT NULL,
    before_object jsonb NOT NULL,
    after_object jsonb,
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
REVOKE ALL ON l400_catalog.object_audit FROM PUBLIC;
UPDATE l400_catalog.version SET version=3 WHERE singleton;
