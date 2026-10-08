ALTER TABLE l400_catalog.objects ADD COLUMN descending_json text NOT NULL DEFAULT '[]';
UPDATE l400_catalog.version SET version=5 WHERE singleton;
