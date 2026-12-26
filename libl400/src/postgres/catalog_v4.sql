ALTER TABLE l400_catalog.objects ADD COLUMN dds_source text;
ALTER TABLE l400_catalog.objects ADD CONSTRAINT dds_source_size CHECK (octet_length(dds_source) <= 65536);
UPDATE l400_catalog.version SET version=4 WHERE singleton;
