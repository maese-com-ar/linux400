# D07EC — herramientas del perfil prestado

El perfil local de servicios prestados de D07DY–D07EB tenía constructores internos
C, COBOL, RPG y Rust pero no una entrada de desarrollo común. `srv400c borrowed`
expone sus contratos existentes sin conectar instalación, catálogo ni runtime.
El modo estático anterior `srv400c --language cobol|rpg ...` conserva su interfaz.

## Configuración explícita

El archivo JSON tiene un único lenguaje y una versión explícita:

```json
{
  "config_version": 1,
  "construction": {
    "language": "rpg",
    "plan": { "descriptor": {}, "profile": {} }
  }
}
```

Los objetos vacíos del esquema deben reemplazarse por contratos completos válidos,
no son una configuración ejecutable. El descriptor es versión2 y cada export usa
`borrowed-imports-v1`; el perfil fija cada alias, servicio, OBJID, hash y firma
completa. No hay búsqueda de dependencias, globals implícitos, ciclos ni permisos
nuevos. La representación del `plan` reutiliza:

| Lenguaje | Plan |
| --- | --- |
| `c` | `CPlan`: descriptor, profile y state (`state_bytes`, `state_alignment`) |
| `cobol` | `CobolPlan` existente: descriptor, profile, bindings e imports ordenados |
| `rpg` | `native::Plan`: descriptor y profile, contrastados con fuente RPG-FREE1 al compilar |
| `rust` | `native::RustPlan`: plan descriptor/profile y tablas passing/import_passing |

Versión desconocida, lenguaje desconocido, campos extra, contexto ajeno, estado
inválido, firmas/tablas incompatibles y referencias incompletas se rechazan.
`check-config` valida metadata; no verifica el cuerpo fuente ni la disponibilidad
del compilador, del motor SQL o del runtime. No hay configuración SQL/DDS inferida.

## Recorridos de desarrollo

```sh
srv400c borrowed check-config --config service.json
srv400c borrowed compile --config service.json --input own.source --output own.pkg
srv400c borrowed compile --config service.json --input own.source --output own.image --emit image
srv400c borrowed inspect --input own.image
```

Los ejemplos de compilación requieren además las herramientas del lenguaje:
C usa el `cc`/`ld` existente y `-I` explícitos para headers; COBOL requiere
`--cobc /ruta/al/cobc` y admite `-I`. RPG/Rust requieren conjuntamente
`--rustc`, `--frontend-rlib`, `--frontend-dependencies` y `--frontend-sha256` del
frontend exacto compatible con unwind. Las opciones de otro lenguaje y conjuntos
parciales se rechazan, sin elegir herramientas de reemplazo.

`--emit package` produce el paquete canónico con módulo ET_REL. `--emit image`
compila desde la fuente y empaqueta paquete, imagen y recibo validados, con las
identidades distintas de cada productor. No acepta bytes arbitrarios como un
nuevo build aprobado. La inspección de paquete/bundle verifica límites, formato
canónico, contratos, hashes y ELF donde corresponde; emite JSON con descriptor,
perfil y recibo. No es aprobación de procedencia, autoridad ni compatibilidad de
un runtime residente; `provenance_verified` y `runtime_activated` son false.

Los destinos son nuevos, modo0600, con publicación sin reemplazo y sync. No se
catalogan ni reciben autoridades o manifiestos de instalación, independientemente
de `L400_TOOLCHAIN_ARTIFACT_ONLY`. Errores anteriores a publicación dejan el destino
sin crear; si el sync posterior falla, se informa que el artefacto ya existe para
preservarlo e inspeccionarlo. `inspect` no carga ELF ni ejecuta callbacks.

## Fixtures y límites

La preparación explícita
`borrowed::tests::prepare_own_borrowed_cli_sources` del test de `srv400c` genera
fuentes propias y planes completos para los cuatro lenguajes, sólo como datos.
`scripts/test/test_borrowed_service_cli.py` consume la CLI real: paquetes e imágenes,
validación e inspección, modos/argumentos inválidos, herramientas incompatibles,
fuentes incorrectas, enlaces simbólicos, corrupción y conservación de salidas.
No ejecuta los procedimientos de esas imágenes ni activa Worker/CALL/Session.

Preparación reproducible (destino privado nuevo; se requiere el toolchain ya
verificado y presupuesto de compilación disponible):

```sh
L400_BORROWED_CLI_FIXTURES=/tmp/own-borrowed-cli-fixtures \
  cargo test --offline --locked -p l400 --bin srv400c \
  borrowed::tests::prepare_own_borrowed_cli_sources -- --ignored --exact
srv400c borrowed check-config --config /tmp/own-borrowed-cli-fixtures/rpg.json
```

El generador no ejecuta nativos y emite planes completos para la plataforma de
compilación. La matriz usa `L400_SRV400C`, `L400_BORROWED_CLI_FIXTURES`, `RUSTC`,
`COBC`, `L400_IMAGE_FRONTEND` y `L400_IMAGE_FRONTEND_SHA256` explícitos. Verifica
también conservación de imports como datos sin resolver su target, salida0600 sin
atributos de catálogo y disponibilidad de la entrada estática anterior. Los
resultados y hashes de las ocho construcciones quedan en el recibo D07EC.

La gestión A3/E2 y el presupuesto son contratos transportados, no enforcement
instalado probado por una construcción. F09 y equivalentes quedan excluidos;
AUTL y registro17/sidecars no cambian. Contextos SQL/DDS necesitan contrato propio;
Db2 real sigue pendiente de SDK/términos. ISO/full, ARM64, musl y XML no quedan
calificados. SLS/TIMI excluidos; TN5250/Code for IBM i permanecen futuros.

Calificación final local: 8 tests Python sobre la CLI real; 23 casos Rust
(1 argumentos, 1 preparación explícita, 21 regresiones de imports/binder),
Clippy estricto, formato y compilación TUI PASS. Ningún procedimiento de las
imágenes producidas fue ejecutado. El fallo inicial de ruta del módulo de tests
se corrigió antes del cierre. Publicación suspendida por el401 previo, sin retry.
