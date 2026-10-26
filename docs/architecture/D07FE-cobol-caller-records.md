# D07FE — COBREC1: COBOL SELECT/FD sobre archivos del caller

## Capacidad y frontera

El productor genérico `cob400c --module --record-config CONFIG` traduce un
SELECT/FD explícito y las operaciones de registros al contexto prestado por el
caller. GnuCOBOL compila y ejecuta el control de flujo COBOL real. El adaptador
Rust envía L400RCD por la misma `Session<JobDriver<...>>` que utiliza SQL; no abre
otra conexión, no selecciona motor ni crea un job. La configuración declara el
objetivo, miembro y esquema; la resolución de overrides y las autoridades siguen
perteneciendo al backend existente. Un hash o manifiesto no concede autoridad.

Este bloque produce módulos relocatable inspeccionados, no programas instalados.
El embedding de prueba presta la sesión explícitamente y conserva libcob vivo.
Faltan la entrada de programa/worker instalada para este nuevo perfil y la
composición de COBREC1 con EXEC SQL dentro del mismo cuerpo COBOL. El caller sí
puede ejecutar SQL antes/después del módulo sobre su sesión retenida. No se
atribuye soporte Db2, persistencia real ni aceptación instalada a esta prueba.

## Contrato finito

- Una unidad free-format, un PROGRAM-ID sin mangling **IS INITIAL PROGRAM** (estado
  WORKING-STORAGE reiniciado en cada invocación, sin globals entre callers) y un SELECT/FD plano. Un
  objetivo biblioteca/archivo y miembro explícitos; INDEXED, ACCESS DYNAMIC o
  SEQUENTIAL, una RECORD KEY completa no nullable y FILE STATUS de dos caracteres.
- Campos CHAR ASCII `PIC X(n)` y DECIMAL `PIC S9(p-s)V9(s) SIGN TRAILING SEPARATE`
  (sin V para escala cero). Tipos y orden deben coincidir con la definición
  declarada y la metadata de OPEN. No packed, binarios, sobreimpresión de signo,
  claves compuestas/alternativas, redefiniciones, OCCURS ni COPY en este perfil.
- OPEN INPUT/I-O, READ NEXT, READ por clave en DYNAMIC, WRITE, REWRITE y CLOSE.
  READ/WRITE/REWRITE requieren END-READ/END-WRITE/END-REWRITE; el programa consulta
  FILE STATUS. No AT END/INVALID KEY/INTO/FROM en este primer perfil. OPEN OUTPUT
  o EXTEND, truncado, creación de archivo, START/DELETE y locks implícitos nuevos
  se rechazan. GnuCOBOL sigue validando el resto del cuerpo ordinario.
- El precompilador elimina FILE-CONTROL y convierte el FD validado en un buffer
  WORKING-STORAGE: nunca deja un ASSIGN a archivos del sistema como fallback.
  La entrada recibe la dirección de un puntero al contexto COBREC1 ABI1. El shim
  comprueba versión, contrato completo fuente/configuración, operación y tamaños.
  ABI2 de servicios y el carrier resource3 no se alteran.
- NULL usa indicadores WORKING-STORAGE explícitos `PIC S9(4) SIGN TRAILING SEPARATE`:
  sólo -1 y 0. Lectura NULL conserva el campo anterior y cambia el indicador;
  escritura envía None real. Lecturas validan y preparan todos los campos antes
  de copy-out; escrituras validan buffers completos antes de L400RCD. Ningún dato
  usa float, truncado silencioso ni NUMVAL para aceptar entrada malformada.
- El caller debe iniciar explícitamente compromiso para OPEN I-O/mutaciones.
  CLOSE no libera locks de TX; return y Drop no hacen COMMIT/ROLLBACK/CLOSE. El
  backend conserva la autoridad sobre posición, versión y locks. Incertidumbre
  invalida la sesión retenida; no se recrea, reenvía ni compensa una operación.
- El contexto es síncrono, prestado, de un hilo: buffers vivos no solapados, sin
  retención, reentrada ni unwind nativo. El caller inicializa/finaliza libcob.
  El contrato compara identidad, no demuestra procedencia ni seguridad de C.

## Cierre nativo verificable

GnuCOBOL 3.2 genera para INITIAL un cierre que resetea RETURN-CODE antes del
`return` C. Esto se reprodujo con el programa real y se confirmó inspeccionando
su C generado, sin modificar compilador ni libcob. Por eso el código entero
extranjero `Report.returned` no representa por sí solo el resultado del módulo.
Cada GOBACK (RETURNING literal i32 no negativo, o 0 sin RETURNING) se traduce a
una única confirmación tipada en el contexto **antes** de retornar. Los fallos
fatales confirman 1. `Report.program_return` conserva el resultado de la fuente;
`succeeded()` exige confirmación 0 y ausencia de fallos fatales. La confirmación
faltante o repetida falla; no se infiere éxito del cero crudo ni se ejecutan
operaciones después de confirmar. Este cierre no hace replay, compensación ni
acciones sobre TX/handles; tampoco representa una autorización de ejecución.

## FILE STATUS y diagnóstico

00 éxito; 10 EOF; 21 clave cambiada en REWRITE; 22 duplicado; 23 clave ausente; 35 objeto/miembro ausente;
37 autoridad; 39 incompatibilidad de esquema; 41 ya abierto; 42 no abierto;
43 falta READ/current válido; 44 representación inválida; 46 lectura después de
EOF/sin reposición; 48 salida en INPUT; 49 I-O/compromiso no disponible. Los errores
inesperados, cancelación y resultado incierto terminan la invocación con 30 y
conservan el diagnóstico SQLSTATE/effect original en el informe. Si el backend
indica transacción fallida tras un error, la invocación se detiene aunque el
FILE STATUS sea conocido; el caller debe decidir el rollback explícito. No se equipara
30 a rollback ni se inventa una equivalencia CPF. Un acuse malformado conserva el
handle que pudo abrirse y pone la sesión en cuarentena, sin replay/cleanup.

Las categorías de FILE STATUS y representación DISPLAY se contrastaron con
las fuentes primarias **instaladas** de GnuCOBOL 3.2.0:
`usr/include/libcob/common.h` (COB_STATUS_*, FCD) y
`usr/share/info/gnucobol.info.gz`. La traducción a L400RCD/SQLSTATE es contrato
local del proyecto, no una afirmación de ABI de archivos ni CCSID de IBM i.
Se reutiliza la validación de metadata de D07FA–D07FD y los contratos de
[D04](D04-record-cursors.md) y [lenguajes](D07-languages-abi.md).

## Reproducción permitida

Con GnuCOBOL/libcob ya configurados y sin activar catálogo:

```sh
L400_TOOLCHAIN_ARTIFACT_ONLY=1 cob400c --module \
  --input cob400_compiler/tests/record_programs/scanrec.cob \
  --record-config cob400_compiler/tests/record_programs/scanrec.json \
  --output /ruta/privada/nueva/scanrec.o
cargo test --offline --locked -p l400 --lib --features native-cobol-record-tests \
  cobol_records -- --test-threads=1
```

SCANREC recorre el LF y suma exactamente; EDITREC usa el PF, clave ausente,
duplicado, NULL, lectura y REWRITE dentro de la transacción del caller. Son dos
fuentes distintas compiladas realmente; almacenamiento/SQL/locks/recibos de
compromiso de sus fixtures son sintéticos. Los ensayos no arrancan servicios,
no usan sockets, motor, JobSession/Worker/CALL instalados, espera humana, señales,
historial, recuperación o F09. Tampoco ejecutan main de programas instalados.
EOF, cancelación y desconocimiento de resultado son respuestas finitas de la
interfaz del fixture, no caídas inducidas ni recuperación del proceso.

Calificación: 312 pruebas Rust PASS, con frontend completo290 y runtime
focalizado22 (nueve nuevas de COBOL, trece regresiones de registros RPG). La CLI
construye/inspecciona dos módulos y rechaza nueve casos sin sobreescritura ni
salidas parciales. Clippy estricto frontend/core/productor, formato focalizado y
compilación TUI PASS. Las primeras corridas detectaron la representación decimal
con ceros iniciales y el retorno borrado de INITIAL; ambos se corrigieron y se
calificó nuevamente el recorrido completo. Continúa el aviso de libcob/libxml
212/209: XML no fue validado ni se cambiaron bibliotecas del host.

No se ejecutó la suite completa del sistema, runtime instalado, main positivo,
F09, motor real/Db2, ISO/full, ARM64 o musl. Próximo desarrollo de este frente:
componer COBREC1 con COBSQL2 dentro del mismo cuerpo y conectar el embedding
instalado (entrada/contexto, configuración revisada y despacho del compilador),
antes de su aceptación externa. Claves compuestas, otros tipos/organizaciones y
sintaxis fuera de este perfil siguen ausentes, no se presentan como simples
pruebas pendientes.

El cierre conserva un único delta fuente nuevo, con reconstrucción independiente
sobre la base exacta y las 27 piezas previas. No hay limpieza en este bloque:
reserva256MiB, F09 y la biblioteca .a comprimida permanecen intactos.
