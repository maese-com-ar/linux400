CREATE SCHEMA IF NOT EXISTS l400_catalog;
CREATE SCHEMA IF NOT EXISTS l400_data;
REVOKE ALL ON SCHEMA l400_catalog, l400_data FROM PUBLIC;
CREATE TABLE IF NOT EXISTS l400_catalog.version (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    version integer NOT NULL
);
INSERT INTO l400_catalog.version VALUES (true, 1) ON CONFLICT DO NOTHING;
CREATE TABLE IF NOT EXISTS l400_catalog.objects (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    scope text NOT NULL DEFAULT '',
    library text NOT NULL,
    name text NOT NULL,
    objtype text NOT NULL DEFAULT '*FILE' CHECK (objtype = '*FILE'),
    attribute text NOT NULL CHECK (attribute IN ('PF', 'LF')),
    owner_uid bigint NOT NULL,
    sql_schema text NOT NULL,
    fields_json text NOT NULL,
    keys_json text NOT NULL,
    unique_keys boolean NOT NULL DEFAULT false,
    base_id bigint REFERENCES l400_catalog.objects(id),
    UNIQUE(scope, library, name, objtype)
);
CREATE TABLE IF NOT EXISTS l400_catalog.members (
    object_id bigint NOT NULL REFERENCES l400_catalog.objects(id) ON DELETE CASCADE,
    name text NOT NULL,
    next_rrn bigint NOT NULL DEFAULT 1 CHECK (next_rrn > 0),
    PRIMARY KEY(object_id, name)
);
CREATE TABLE IF NOT EXISTS l400_catalog.journal (
    sequence bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    object_id bigint NOT NULL REFERENCES l400_catalog.objects(id) ON DELETE CASCADE,
    member text NOT NULL,
    rrn bigint NOT NULL,
    operation text NOT NULL,
    actor text NOT NULL,
    transaction_id xid8 NOT NULL DEFAULT pg_current_xact_id(),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    before_image jsonb,
    after_image jsonb
);
ALTER TABLE l400_catalog.journal ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS journal_actor ON l400_catalog.journal;
CREATE POLICY journal_actor ON l400_catalog.journal FOR SELECT USING (actor = current_user);
CREATE OR REPLACE FUNCTION l400_catalog.assign_rrn() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, l400_catalog AS $$
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF NEW._rrn IS DISTINCT FROM OLD._rrn OR NEW._member IS DISTINCT FROM OLD._member THEN
            RAISE EXCEPTION 'Record identity cannot be changed';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW._rrn IS NOT NULL THEN
        RAISE EXCEPTION 'RRN is assigned by the runtime';
    END IF;
    UPDATE l400_catalog.members SET next_rrn = next_rrn + 1
      WHERE object_id = TG_ARGV[0]::bigint AND name = NEW._member
      RETURNING next_rrn - 1 INTO NEW._rrn;
    IF NOT FOUND THEN RAISE EXCEPTION 'Member does not exist'; END IF;
    RETURN NEW;
END;
$$;
CREATE OR REPLACE FUNCTION l400_catalog.capture_record() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, l400_catalog AS $$
BEGIN
    INSERT INTO l400_catalog.journal(object_id, member, rrn, operation, actor, before_image, after_image)
      VALUES(TG_ARGV[0]::bigint, COALESCE(NEW._member,OLD._member), COALESCE(NEW._rrn,OLD._rrn),
        TG_OP, session_user, to_jsonb(OLD), to_jsonb(NEW));
    RETURN NULL;
END;
$$;
REVOKE ALL ON ALL TABLES IN SCHEMA l400_catalog FROM PUBLIC;
REVOKE ALL ON ALL SEQUENCES IN SCHEMA l400_catalog FROM PUBLIC;
REVOKE ALL ON ALL FUNCTIONS IN SCHEMA l400_catalog FROM PUBLIC;
