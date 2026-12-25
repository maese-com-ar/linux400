# D07AP — Archivos compilados y referencias de formatos

Parcial F07/R08/R09/R10 y D07/D08 del plan original. Los modelos DSPF/PRTF y
bindings anteriores trabajaban con formatos sueltos. El nuevo crate aislado
`format_file/l400-format-file` los reúne en una descripción de archivo utilizable
por una futura catalogación. No duplica el catálogo de servicio ni registra
comandos CRTDSPF/CRTPRTF; no ejecuta runtime o código F09.

## Modelo funcional

`FileName` identifica una biblioteca/objeto exactos. El subconjunto explícito
admite 1–10 caracteres A-Z/0-9/_, empezando por letra, sin normalización implícita.
No resuelve *LIBL, *CURLIB, rutas o contexto de QTEMP. Un nombre literal no asigna
identidad persistente, ownership ni autoridades.

`CompiledFile::compile` usa los parsers reales para crear el modelo completo
DisplayFile/PrinterFile y RecordBinding de cada formato. Conserva la fuente
exacta y permite acceder a esos modelos y contratos de sólo lectura. El tipo es
*FILE y su atributo es DSPF o PRTF, conforme al modelo de objetos existente; no se
añade un nuevo tipo de objeto. Las constantes/PAGNBR siguen siendo parte del
layout, sin inventar slots de datos de programa.

`CompiledFile::reference(format)` genera una dependencia con archivo, atributo,
formato, tamaño y firma estructural L400TXT1 completa. `Catalog::new` construye un
catálogo candidato aislado: biblioteca/nombre comparten namespace *FILE, por lo
que no pueden coexistir DSPF y PRTF con el mismo nombre calificado. Archivos
homónimos de bibliotecas distintas sí pueden coexistir.

`Catalog::resolve/preflight` comprueba las dependencias en orden y entrega el
modelo/record reales. Distingue archivo ausente, atributo incorrecto, formato
ausente e incompatibilidad de registro. Preflight informa el índice de la primera
dependencia fallida sin devolver resultados parciales ni modificar el catálogo.
Cambios de escala o Usage invalidan el contrato incluso si el tamaño permanece
igual; cambiar coordenadas conserva la interfaz de datos y actualiza el layout.
Se comparan los bytes completos de la firma, sin reducirla a un hash.

Las referencias son objetos Rust derivados de una compilación válida, con getters
para una futura metadata de dependencias. Su persistencia dentro del manifiesto
de un *PGM todavía no se integra; no se afirma binding instalado o identidad de
una versión publicada.

## Manifiesto L400FMTFILE1

`CompiledFile::manifest` produce bytes canónicos, sin escribir archivos:

```text
L400FMTFILE1
FILE <biblioteca> <objeto>
TYPE *FILE
ATTRIBUTE <DSPF|PRTF>
PROFILE L400TXT1
SOURCE <cantidad de bytes>
<fuente exacta, delimitada por longitud>
FORMATS <cantidad>
FORMAT <nombre> <alto> <ancho> <bytes de registro> <bytes de firma>
<firma L400TXT1 completa>
...otros formatos...
END
```

Después de los bytes de fuente se añade un LF separador, aunque la propia fuente
ya termine en LF. Los formatos se ordenan por nombre; los campos dentro de cada
firma mantienen el orden DDS. La fuente conserva CRLF, espacios finales y ausencia
de newline final. Contener palabras como END/SOURCE en una constante no termina
el contenido delimitado por longitud.

`from_manifest` limita el tamaño, lee nombre/atributo/perfil y la fuente delimitada,
la recompila y exige igualdad byte a byte con el manifiesto regenerado completo.
No confía en offsets, tamaños, dimensiones o formatos declarados por la entrada.
Rechaza versiones/perfiles desconocidos, extensiones, metadata incoherente,
truncado y encabezados no canónicos. No deserializa un ejecutable ni acepta
plugins. La fuente es parte de la descripción y puede editarse/recompilarse;
este formato no certifica procedencia, autoridad o integridad criptográfica.

Límites: fuente 65536 bytes, manifiesto 262144 bytes, 256 archivos candidatos y
256 referencias por preflight. Aplican también los límites existentes de los
parsers DDS y registros L400TXT1. No hay acceso al filesystem, journal, jobs,
historial, procesos, terminal, spool, base de datos o red en esta biblioteca.

## Verificación en Cloud

```sh
cargo test --manifest-path format_file/Cargo.toml --offline
cargo clippy --manifest-path format_file/Cargo.toml --offline --all-targets -- -D warnings
cargo fmt --manifest-path format_file/Cargo.toml --check
cargo run --manifest-path format_file/Cargo.toml --offline --example catalog_preview
```

Rust 1.99.1: 18 tests nuevos PASS, Clippy all-targets con warnings rechazados,
formato y ejemplo PASS. Prueban ida/vuelta de manifiestos de ambos atributos,
fuente exacta, rechazos de entrada y límites, namespace *FILE, referencias válidas
e incompatibles y fallo sin resultados parciales. La integración en proceso
carga manifiestos, resuelve dependencias, codifica/decodifica registros reales,
renderiza una pantalla DSPF y genera un PRTF con NETSUM=0.20 y QTYSUM=2.

Ejemplo: dos manifiestos cargados; ITEM 222 bytes/5 campos, DETAIL 245/5,
TOTAL 105/2. El catálogo incompleto rechaza referencia 1 ORDAPP/ORDPRT.
No se repitieron suites cerradas DSPF/PRTF/bindings/C: sus fuentes no cambiaron.
No se ejecutó ni calificó servicio, F09, CALL/c400c, catálogo instalado, spool,
terminal, ARM64 o ISO/full.

## Continuidad

Independientes: adaptar eventos/imágenes de pantalla; declaraciones de otros
lenguajes según sus subconjuntos; almacenar referencias en metadata de programa
sin ejecutar el servicio. Este incremento entrega el modelo/manifiesto de archivo
y su preflight, no una catalogación persistente ya operativa.

Integraciones pendientes: CRTDSPF/CRTPRTF y consulta del catálogo por servicio;
CALL con contexto de job/historial; aplicación persistente y spool/terminal
instalados. El CALL con historial toca el circuito excluido. El ensayo específico
F09 de interrupción/recuperación del historial permanece detenido, sin reintento,
modificación de sus cinco archivos ni rutas equivalentes. Los otros pendientes
no se atribuyen automáticamente a ese bloqueo.
