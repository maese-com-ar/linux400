# D07BM — referencias de formatos en la construcción RPG

23/10/2026, linux400 Codex Cloud, base
`ee95e142a1180d4b283875cbfe2661a9c1533fcd` (D07BL). R08/F07 exige referencias
de programas. D07AP/AQ/AR dejaban explícitamente pendiente su metadata recargable:
FormatReference sólo vivía en memoria. D07AC/D07U ya muestran fuentes/módulos
capturados en el servicio; esta implementación no los duplica. Cierra el enlace
de construcción independiente para los registros del adaptador C/COBOL→RPG.

## Flujo utilizable

1. Los DDS reales producen CompiledFile y FormatReference, como en D07AP.
2. `record_build::RecordBuild::compile` captura nombre lógico LIB/PGM, fuente RPG
   exacta y dos asociaciones DS→LIB/FILE/FORMAT (entrada y salida). Compila el
   perfil RPG-FREE1 y valida ambos DS contra los RecordBinding reales.
3. `manifest` produce una descripción de construcción. `from_manifest` exige
   catálogo candidato explícito: revalida referencias, recompila fuente, vuelve
   a enlazar tipos y requiere bytes canónicos antes de entregar el modelo.
4. El modelo cargado genera juntos `header(prefix)` y `rust_module(prefix)` para
   la ABI existente. No se acepta una descripción como layout o código compilado.

El build nativo existente ahora usa este flujo para producir records.rs,
ordline.h y ordline_records.h. Guarda la descripción y los dos manifiestos DDS
en OUT_DIR como productos regenerables. No es otra demo paralela: el módulo y
header del recorrido C/COBOL→RPG se construyen desde la descripción recargada.
La ABI L400RPGCALL1/L400TXT1 y la lógica RPG no cambian.

Una entrada/salida es el límite real del adaptador nativo actual. Ambas pueden
referir a cualquier atributo soportado estructuralmente; no se infiere permiso
por uso de campo ni operación de pantalla/impresora por su posición de entrada o
salida. Los nombres DS se normalizan como el frontend; nombres de objeto son
exactos A-Z/0-9/_, primera letra, hasta10, sin *LIBL/*CURLIB/QTEMP implícitos.
Más referencias/otros perfiles de lenguaje no se anuncian por este formato.

## Formatos de construcción

`L400FMTREF1` contiene nombre de *FILE, atributo DSPF/PRTF, formato, bytes de
registro y la firma estructural L400TXT1 completa. `Catalog::reference_from_manifest`
sólo devuelve una referencia después de resolverla contra el modelo real del
catálogo candidato y comprobar sus bytes canónicos. No interpreta offsets de la
entrada ni reduce el contrato a un hash. Cambiar escala/usage invalida el binding;
un cambio de coordenadas compatible conserva los datos y usa el modelo nuevo.

`L400RPGRECORD1` contiene PROGRAM LIB NAME, TYPE *PGM como etiqueta lógica,
PROFILE RPG-FREE1-RECORDS1, SOURCE con longitud en bytes y la fuente exacta,
INPUT/OUTPUT con nombre DS y longitud de su L400FMTREF1, y END. La fuente y los
payloads se delimitan por longitud; CRLF, ausencia de LF final y palabras como
END/INPUT dentro de comentarios no se reinterpretan como metadata.

Son descripciones de inputs compilables, no manifiestos del *PGM instalado ni
snapshots de un ejecutable publicado. Nombre y TYPE no asignan identidad,
versión, autoridad o confianza; no hay firma criptográfica/procedencia ni
versión del compilador capturada. Editar fuente y recompilar es explícito. Una
referencia no concede acceso a un objeto ni identifica una generación publicada.
El usuario debe elegir los DDS candidatos que quiere comprobar; no se abren
rutas inferidas del contenido ni se busca un catálogo del servicio.

Límites: fuente64KiB; descripción/referencia/CompiledFile hasta256KiB cada una;
la biblioteca conserva los límites DDS/RPG existentes. La CLI recibe hasta256
manifiestos DDS y8MiB agregados; rechaza entradas mayores antes de emitir salida.
No versiones/perfiles nuevos, extensiones/trailing bytes, metadata no canónica,
fuente inválida, DS/tipos incompatibles o dependencia ausente con salida parcial.
Cambiar el compilador puede cambiar la generación; no se promete un ELF idéntico
ni se repara automáticamente una referencia incompatible.

## CLI

`rpg-record-build capture|check|emit` opera sobre rutas explícitas y sólo escribe
stdout después de validar todo. No crea/reemplaza archivos por sí misma.
`--help` enumera argumentos y límites; opciones desconocidas/repetidas se rechazan.
Para una reproducción que también prepara los manifiestos DDS:

```sh
# Requiere CARGO_TARGET_DIR privado y GnuCOBOL existente; sólo preparación local.
cargo run --manifest-path rpg_frontend/native_example/Cargo.toml --offline \
  --example cobol_records -- prepare "$CARGO_TARGET_DIR/reference-demo"
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-record-build -- \
  capture --program ORDAPP/ORDLINE --source rpg_frontend/examples/line_amount.rpgle \
  --input Item=ORDAPP/ORDDSP/ITEM --output Detail=ORDAPP/ORDPRT/DETAIL \
  --file "$CARGO_TARGET_DIR/reference-demo/orddsp.format-file" \
  --file "$CARGO_TARGET_DIR/reference-demo/ordprt.format-file" > "$CARGO_TARGET_DIR/line.build"
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-record-build -- \
  check --manifest "$CARGO_TARGET_DIR/line.build" \
  --file "$CARGO_TARGET_DIR/reference-demo/orddsp.format-file" \
  --file "$CARGO_TARGET_DIR/reference-demo/ordprt.format-file"
```

`emit` recibe esos mismos --manifest/--file, más --prefix ordline y
--part header|rust. Usar el mismo prefijo, versión de crate, toolchain y target
para ambos outputs. La fixture COBOL ejecuta capture/check/emit, compara headers,
compila con el header validado y llama la lógica nativa generada desde el modelo.
`prepare` exige un directorio nuevo; no es un backup ni una instalación.

## Verificación y límites

PASS292Rust:22format_file,150frontend,55sesión,65nativo;12 nuevos
(4referencias,8programa/CLI). Clippy all-targets -D warnings y formato de cuatro
crates, sesión sin features y script C/COBOL nativo PASS. Dos PG live ignorados.
El primer test nuevo usó un método de render inexistente y un import sobrante;
se corrigió a la API real, con fallo inicial conservado y regresión final PASS.

Los ensayos prueban fuente exacta y recarga canónica, mismos módulos/headers,
dependencia ausente, tipo/escala/DS incompatibles, metadata alterada/truncada,
versiones/perfiles y tamaños, CLI sin stdout parcial, cambios de layout compatibles
y uso de los modelos reales para registro e informe0.20. El recorrido compilado
C/GnuCOBOL→RPG y SDK produce registros idénticos byte por byte al intérprete,
13 controles C y dos páginas DSPF/PRTF con QTY10000000001 y NET9999999899000000.21.
Datos sintéticos en memoria; cálculo, compilación y renderizadores reales.

No se ejecuta servicio, catálogo instalado, CALL con job/historial, SQL nuevo,
persistencia PF/LF, journaling/restore, terminal/spool o F09. La regresión SQL
sigue usando protocolo sintético, sin motor PostgreSQL real. D04D mantiene
PostgreSQL como backend vigente; Db2 es opcional futuro, no prerrequisito del
backlog. XML/libxml212/209, ARM64/ISO/full e integración instalada sin calificar.
Los cinco archivos F09 permanecen intactos, sin ensayos ni operación equivalente.
Sólo dependencia local format_file ya existente, sin nuevas crates de terceros,
bibliotecas/configuración del host, accesos, credenciales, backups, merge, tags
o Actions. R08/R09/R10/F07 generales y los demás requisitos siguen parciales.
