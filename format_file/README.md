# Archivos DSPF/PRTF compilados

`l400-format-file` conserva nombre calificado, atributo, fuente, modelos reales y
contratos de todos los formatos. Serializa manifiestos deterministas y comprueba
referencias contra un catálogo candidato en memoria. No registra objetos ni
conecta un servicio Linux/400.

```sh
cargo test --manifest-path format_file/Cargo.toml --offline
cargo clippy --manifest-path format_file/Cargo.toml --offline --all-targets -- -D warnings
cargo run --manifest-path format_file/Cargo.toml --offline --example catalog_preview
```

El ejemplo carga dos manifiestos ORDAPP, resuelve tres referencias y muestra el
rechazo esperado de un catálogo incompleto. Los tests también conducen los
modelos DSPF/PRTF reales después de cargar sus manifiestos, con total exacto 0.20.
Sólo usa dependencias locales DSPF, PRTF y bindings; no enlaza libl400.

[Formato del manifiesto, API y límites](../docs/architecture/D07AP-compiled-format-files.md).

[Caso nativo COBOL](tests/cobol/README.md): genera bindings desde los registros
compilados, transforma datos con COMP-3 y carga/renderiza sus resultados mediante
los modelos DSPF/PRTF. No usa catálogo instalado, jobs o historial.

`FormatReference::manifest` y `Catalog::reference_from_manifest` (D07BM)
permiten capturar referencias y recargarlas sólo contra un catálogo candidato
real. El resultado valida el contrato completo antes de ser usado; no representa
identidad, autoridad o generación de un objeto instalado. [Construcción RPG y
CLI con referencias](../docs/architecture/D07BM-rpg-format-build-references.md).
