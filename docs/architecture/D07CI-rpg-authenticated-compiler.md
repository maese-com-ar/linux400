# D07CI: integración del productor RPG con el compilador autenticado

Base D07CH: `44ee46647c2cc44e39ea80d98aad6d0c02fed8f0`, 23/10/2026.
Requisito original R08/R09/F07: compilar miembros RPGLE desde PDM/SEU hacia el
contrato nativo existente. Este incremento integra **código**, configuración,
metadata y despacho. No activa configuración, catálogo, worker ni programa.

## Contrato y configuración

El [descriptor compartido](../../libl400/src/compiler/rpg_descriptor.rs) conserva
L400RPGARGV1 de D07CH. Es sólo datos y límites: no carga el frontend ni interpreta
RPG en el daemon. SourceTools/EntrySpec reutiliza los mismos bytes y agrega allí
el parsing/validación de campos del lenguaje. No se añadió una dependencia del
servicio hacia SourceTools, ratatui o el frontend RPG.

El toolchain existente admite un campo `rpg` opcional; omitirlo conserva las
configuraciones anteriores. Su esquema cerrado requiere estos ocho campos:

```json
{
  "compiler": "/administrative/toolchain/rpg400c",
  "rustc": "/administrative/toolchain/rustc",
  "frontend_rlib": "/administrative/toolchain/libl400_rpg_frontend.rlib",
  "frontend_dependencies": "/administrative/toolchain/frontend-deps",
  "frontend_sha256": "<64 lowercase hex digits>",
  "runtime_rlib": "/administrative/toolchain/libl400.rlib",
  "runtime_dependencies": "/administrative/toolchain/runtime-deps",
  "runtime_sha256": "<64 lowercase hex digits>"
}
```

Los paths son ilustrativos: **no se instaló ese árbol**. La carga aplica a los
seis paths el mismo `trusted` del servicio: tipos correctos, canonicalización y
control administrativo de ancestros en despliegues privilegiados. No se relaja
esa política para aceptar cachés Cloud. Los pins son canónicos; rpg400c comprueba
los bytes de cada rlib antes de ligar. No se acredita cierre criptográfico de
los directorios de dependencias. Rustc/frontend/runtime deben ser compatibles;
una biblioteca incompatible sigue siendo un error, sin fallback o shims.

## Comando y despacho

Metadata compartida **88**, nivel parcial y autoridad existente `*CHANGE`:

```text
CRTRPGPGM PGM(QGPL/INVOICE) SRCFILE(QGPL/QRPGLESRC) SRCMBR(INVOICE.RPGLE)
          SRCFMT(*FREE) PARMVAR(PRICE QTY) RESULTVAR(TOTAL) REPLACE(*NO)
```

Admite PGM/SRCFILE/SRCMBR, REPLACE/TEXT, OUTPUT/OUTQ del compilador existente y:

| Parámetro | Contrato |
| --- | --- |
| SRCFMT | `*FREE` por defecto o `*COLUMN`; subconjuntos existentes, no RPG fijo tradicional |
| PARMVAR | `*NONE` o hasta64 nombres distintos ordenados, argumentos de texto |
| RESULTVAR | `*NONE` o hasta64 nombres distintos ordenados, mensajes de resultado |

Los nombres se normalizan a mayúsculas. El productor valida que sean globales
o campos calificados del programa real. Includes, MODULE, ENTRY, sintaxis fija
tradicional, SQL/I/O/contextos externos sin implementación nativa suficiente se
rechazan; no se simula soporte. PARMVAR/RESULTVAR se rechazan en otros lenguajes.

PDM y SEU usan el mismo selector para miembros **RPGLE** y el mismo formulario
de opciones con revisión vinculada. No se adivina perfil por contenido/extensión:
`*COLUMN` se pide explícitamente. RPG/SQLRPGLE no se anuncian como compilables por
este productor. El cliente de comandos exige el runtime para CRTRPGPGM; no se
agregó compilación directa alternativa. La sesión TUI recoge los diagnósticos
RPG por el canal ya existente.

## Worker y autoridades

La integración en [compile.rs](../../libl400/src/service/compile.rs) captura el
SHA256 de los bytes del miembro autenticado y las opciones antes de iniciar el
worker. El parsing RPG ocurre en rpg400c, no en el proceso del servicio.
`entry.bindings` se añade al staging privado del mismo worker con el mismo
tratamiento de ownership de las entradas actuales. Los paths y pins viajan por
argv separado, sin shell ni variables de entorno nuevas. El contrato base sigue
siendo `--input source.rpgle --output program`.

No se modificaron identidad, reducción de privilegios, límites, entorno,
colección del ELF o publicación existente. El nuevo comando entra al mismo
despacho exclusivo y exige definición catalogada vigente antes de compilar y
otra vez antes de publicar. Se reutilizan las comprobaciones de fuente,
identidad/versión del miembro, librería, reemplazo e identidad/autoridad del
destino. La procedencia añade schema, perfil y SHA256 del descriptor al manifest
de inputs; el descriptor no concede autoridad. El nuevo schema requiere revisión
y bootstrap administrativo del catálogo existente; **no se ejecutó aquí**.

## Verificación y frontera

PASS: **114 tests Rust** (7 Root puros,4 despacho TUI,103 SourceTools),
**17 comprobaciones reales de transporte/enlace** y **14 de regresión del
productor**, build Root/TUI/productor,Clippy y formato. Dos fallos iniciales
corregidos: aserción de fixture sobre quoting CL y prefijo fijo incompatible
con el frontend, detectado por el productor real. Sin fallos finales pendientes.

Pruebas puras del contrato, schema/argv/política de paths y despacho PDM/SEU;
regresión SourceTools; compilación Root/TUI y lint/formato. Las pruebas de paths
comprueban que se llama a la política suministrada y se propagan rechazos: no
certifican un despliegue privilegiado ni cambian permisos del host.

[Fixture de transporte](../../libl400/tests/rpg_worker_transport/check.py): el
planner enlaza la biblioteca actual y llama sólo a funciones de datos reales.
Su descriptor y argv alimentan el productor real con frontend/runtime reales;
se inspeccionan ELF y símbolos. Rechazos: opciones no soportadas, cambios de
fuente de igual longitud, pins y output existente. **No invoca Toolchain::run,
servicio, ELF final, instalación, publicación de objetos o CALL.** La política
administrativa no se activa usando esos paths de fixture.

Pendiente del hito instalado: empaquetar/provisionar el productor y artefactos
compatibles, revisar configuración/catálogo vigentes y calificar compilación
autenticada/PDM/SEU/CALL con contexto real donde esté permitido. No se atribuye
ese circuito a los tests puros o al enlace local. El ensayo F09 y sus cinco
archivos permanecen excluidos; no se ejecutan ni se implementa una ruta de
recuperación equivalente. ISO/full/ARM64, Db2 y persistencia PF/LF conservan sus
gates pendientes. SLS/TIMI excluidos; Code for IBM i/TN5250 siguen futuros.
