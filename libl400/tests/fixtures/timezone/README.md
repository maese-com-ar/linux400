# Time zone fixtures

**Waimanu Linux® distribution**

These TZif files were captured from the installed IANA-derived time zone
database. [provenance.json](provenance.json) records the source, dataset
version and SHA-256 of each file. The time zone data is public domain.
See the [IANA time zone database](https://data.iana.org/time-zones/tz-link.html).

Scheduler tests use these inputs for repeatable offset and daylight saving
checks. The production resolver reads protected files under
`/usr/share/zoneinfo` and rejects writable inputs.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
