# Artifact-only resource CLI fixtures

Configs target the existing reviewed project sources:

- C: `libl400/src/compiler/service/resources/fixture.c`
- RPG: `libl400/src/service/activation/binder/rpg/resources/program.rpgle`
- COBOL: `libl400/src/service/activation/binder/image/resources/cobol/program.cob`

The a/b digests and object IDs are synthetic placeholders. Compile/build/inspect
never resolve them or connect to SQL/display resources. These are reproducible
construction examples, not installable runtime approvals or catalog activation.
Tests use private temporary output roots and explicit existing compilers only.
