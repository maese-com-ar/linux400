# D07BT — validación multilenguaje antes de cerrar CF

R09/R10/F07 requieren pantallas conducidas por programas, con validaciones.
D07BS tenía respuestas tipadas en RPG/C/COBOL pero la devolución de errores a
Session::function_with sólo admitía una función Rust. Este incremento conecta
validadores reales C, GnuCOBOL y RPG interpretado/compilado al modelo DSPF, sin
runtime instalado, terminal, catálogo, jobs, historial, spool o persistencia.
No ejecuta ni reformula F09. Fuente de alcance: implementation_plan §2 R09/R10,
§6 F07 y siguiente objetivo explícito D07BS; no nueva semántica IBM supuesta.

## Flujo y contrato

ValidationBinding::function_with comprueba plan, nombres/tipos/usos de campos,
capacidad y tabla completa de teclas contra la Session. La validación de tipos
existente ocurre primero. Si hay un borrador inválido no llama al programa.
CA descarta borradores y devuelve su respuesta sin datos, sin llamar al validador.
CF prepara un candidato L4DRSP1 completo e inmutable: principal, todas las filas
y selección. Invoca una vez el contexto principal65535 y después cada fila con
índice cero-basado, incluyendo las que no están en página. Los IDs proceden del
candidato; ningún programa puede enviar otro ID ni cambiar el formulario.

Cada invocación devuelve un registro CHECKV1 con la codificación L400TXT1 existente:

| Campo | Tipo | Contrato |
| --- | --- | --- |
| REJECT | char(1) | '0' acepta /'1' devuelve un error; otro valor falla. |
| FIELD | char(10) | Nombre exacto y padding de espacios. |
| FIELDLEN | decimal(2,0) | Longitud explícita0..10, canónica. |
| MESSAGE1/MESSAGE2 | char(128) cada uno | Mensaje concatenado, padding de espacios. |
| MSGLEN | decimal(3,0) | Longitud explícita0..256, canónica. |

Aceptación exige longitudes cero y campos/mensaje en blanco. Rechazo exige campo
editable existente en el contexto y mensaje ASCII imprimible de1..256bytes. El
mensaje conserva espacios finales gracias a su longitud. Dos campos128 reutilizan
los límites actuales de tipos DDS; no se amplía el parser para simular char256.
Un buffer vacío, sólo inicializado o truncado nunca equivale a aceptación.

Subconjunto explícito: un error por contexto, elegido por el programa; puede
acumular errores del principal y varias filas. No es una lista arbitraria de
múltiples campos de la misma fila ni validación completa de IBM i. Cada
invocación RPG parte de sus declaraciones nuevas; no arrastra flags de otra fila.
El programa puede leer el candidato completo para reglas cruzadas, pero su
veredicto sólo puede señalar un campo de su contexto actual.

Se prepara toda la colección antes de aplicar errores. Rechazo conserva valores
y sesión abierta, enfoca el primer error y selecciona su página/fila; al corregir
y reenviar sin errores se cierra CF con los datos íntegros. Un error de programa,
estado o protocolo, incluso posterior a otros rechazos, devuelve DisplayError
con tecla/contexto y conserva formulario, errores anteriores, foco y página.
No hay escrituras parciales al formulario ni aceptación o reintentos implícitos.
Los validadores deben ser puros: no se promete deshacer efectos externos del caller.

## Bindings y build

ValidationBinding::verdict proporciona el RecordBinding exacto para generar
header C y COPY COBOL mediante los generadores existentes. El header común
format_bindings/include/l400_dspf_validation_v1.h declara NativeValidator: siete
argumentos (candidato, longitud, contexto de fila, salida, capacidad, written,
contexto del caller), escalares uint32_t por referencia, aptos para BINARY-LONG
UNSIGNED. Contexto del caller prestado, opcional sólo si el callback lo admite;
GnuCOBOL del ejemplo requiere su contador válido. Spans válidos/disjuntos, callback
síncrono, sin retención de punteros. La función unsafe exige ese contrato nativo;
no aísla memoria extranjera ni ejecuta programas instalados. Estado0 más written
exactamente igual al tamaño tipado son necesarios; después se valida el registro
completo. Estado desconocido o longitud incorrecta falla sin alterar la Session.

Program/NativeProgram::bind_validation enlaza ResponseAdapter y DS de veredicto
con tipos exactos y distinta de control/principal/fila. validate_function conecta
el programa puro al mismo ValidationBinding; no añade sintaxis RPG ni EXFMT/*IN.
ResponseAdapter reutiliza una decodificación completa para todos los contextos.
El build nativo de la fixture emite el módulo Rust del RPG real y lo compila; C
usa header de respuesta y veredicto generado, COBOL usa sus COPY sin offsets a mano.

Ejemplos reproducibles:

```sh
cargo test --locked --offline --manifest-path format_bindings/Cargo.toml
cargo test --locked --offline --manifest-path rpg_frontend/Cargo.toml
cargo test --locked --offline --manifest-path dspf_compiler/Cargo.toml
# Requiere C11, ar y GnuCOBOL/libcob existentes; no instala ni cambia el host.
# L400_COBOL_COMPILER y L400_COBOL_LIBDIR permiten elegir el toolchain disponible.
cargo test --locked --offline --manifest-path format_bindings/native_validation/Cargo.toml
```

Para un sysroot privado configurar COB_CONFIG_DIR, COB_CFLAGS de include/PIC y
LD_LIBRARY_PATH según ese toolchain. Elegir CARGO_TARGET_DIR propio y comprobar
presupuesto; la fixture tiene workspace/lock separado, sólo cinco dependencias
locales, sin libl400 ni servicio. Su build requiere GnuCOBOL explícitamente; las
crates de producto no adquieren esa dependencia. Fuentes: dds_validation.rpgle,
native_validation/fixtures/validator.c y validator.cob. Sin nuevos comandos CLI.

## Evidencia y límites

PASS298Rust:53SDK,190frontend,52DSPF y3pruebas de integración nativa;17nuevas.
Clippy all-targets -D warnings y formato de los cuatro workspaces PASS. Metadatos
Cargo offline: sólo rutas locales, sin l400/libl400. Primeros fallos fueron de
fixtures (decimal no canónico rechazado antes de decode, concatenación Rust y
operador RPG '/' no soportado); se corrigieron los tests sin ampliar el lenguaje
ni debilitar validaciones. Fallo de programa final usa overflow decimal existente.

Mismo recorrido real con C, GnuCOBOL, RPG interpretado y RPG compilado: AMOUNT-1.00
y QTY-1 en A3 producen dos errores; corregir AMOUNT0.00 deja uno y enfoca A3/página3;
corregir QTY4 permite cerrar. Las filas A1/A2 siguen intactas. C/COBOL acreditan12
invocaciones por recorrido (4contextos×3intentos), cero por tipos inválidos/CA;
entrada/contexto inválidos y capacidad corta preservan output/written. RPG nativo
también rechaza destino output y overflow después del error principal, sin
aplicación parcial. Tests verifican snapshot completo de borradores, errores,
foco y página, mensajes256 con espacio final, metadatos/tipos/capacidad distintos,
veredictos malformados y estados/longitudes nativas inválidas.

Son programas/compiladores reales con datos sintéticos en proceso. No se han
probado objetos instalados, terminal/EXFMT/WRITE, SQL/Db2 real, rootfs/GnuCOBOL,
ARM64, reinicio, ISO/full, multiusuario o capacidad/rendimiento máximo4096filas.
Sigue la advertencia GnuCOBOL libxml212/209; XML no calificado, host intacto.
F09/cinco archivos intactos y excluidos sin equivalente. SLS/TIMI excluidos;
Db2 objetivo pendiente, PostgreSQL soporte actual. Ningún gate general cerrado.

## Siguiente objetivo original

R10 sigue parcial: condicionamiento de campos/opciones por indicadores y modelo
SFLCTL/protocolo de pantalla más amplio faltan en el modelo independiente. Antes
de implementarlos hace falta fijar contrato verificable del subconjunto: no se
supone semántica de las páginas IBM denegadas ni se reintentan. Esto es desarrollo
faltante, distinto de aceptación instalada. Referencias SQL/I/O/multilenguaje e
ILE/ABI generales de R08/R09 también conservan brechas propias y no están todas
bloqueadas por F09. La integración instalada de pantallas/programas, PDM/SEU y
persistencia/recuperación que use el circuito detenido permanece excluida; no se
extrae otra ruta. Ver scope-cut-20261023 para el mapa por requisitos.
