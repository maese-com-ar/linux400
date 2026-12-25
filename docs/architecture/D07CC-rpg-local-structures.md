# D07CC — estructuras calificadas locales de procedimientos RPG

Actualización posterior: [D07CD](D07CD-rpg-local-record-buffers.md) incorpora operandos DS locales al adaptador de registros en memoria mediante schema/ámbito explícitos. La restricción global-only de D07CC es histórica; no implica PF/LF persistente o aceptación instalada.

23/10/2026. Base `748014217728669b2c4d00e1b646893c6854118a` (D07CB), mismo
linux400 Codex Cloud. Retoma **R09/F07 originales**: estructuras, procedimientos
y tipos exactos. Code for IBM i/TN5250 continúan [diferidos](../plan/future-client-features.md).
No implementa ni ejecuta el circuito F09 o una ruta equivalente.

## Brecha y contrato

El frontend ya admitía DCL-DS QUALIFIED global y DCL-S local, pero rechazaba
el primero dentro de DCL-PROC. Reproducción previa: el programa de prueba falla
en línea16, columna5, con `Local data structures are not supported`. Una primera
compilación del test detectó uso incorrecto de SqlInstruction como SqlPlan; se
corrigió el test antes de conservar la reproducción del defecto del producto.

Ahora un procedimiento puede declarar estructuras locales calificadas antes
del cuerpo, intercaladas con DCL-S. Reutiliza el contrato del subconjunto global
y los locales automáticos de [D07BB](D07BB-rpg-typed-procedures.md): campos planos
CHAR/PACKED/INT(5)/IND, INZ literal, conversiones exactas y nombres explícitos.
No se afirma semántica IBM completa ni se añade una ABI packed externa.

```text
dcl-proc Line;
    dcl-pi *n packed(10:2);
        Quantity int(5) value;
    end-pi;
    dcl-ds Detail qualified;
        Price packed(8:2) inz(12.50);
        Qty int(5);
    end-ds;
    Detail.Qty=Quantity;
    return Detail.Price*Detail.Qty;
end-proc;
```

Cada llamada inicializa sus propios campos; recursión y procedimientos distintos
pueden reutilizar el mismo nombre de estructura sin compartir almacenamiento.
Los subcampos participan en expresiones, asignaciones, REF/CONST/VALUE y retornos
escalares mediante los mecanismos existentes. Un callee no ve los locales de su
caller; los campos tampoco aparecen en inputs/outputs, records o headers globales.

Se conservan límites de32 estructuras visibles,128 subcampos por estructura,
256 variables/subcampos visibles y65.536 bytes CHAR del parser, más los budgets
existentes de fuente, sentencias, pasos y profundidad. Duplicados, conflicto con
escalar/parámetro/estructura global, nombre de procedimiento o DCL-F se rechazan.
No se añade shadowing de estructuras globales, anidamiento, arrays, STATIC,
paso/retorno de una estructura completa ni binding instalado.

## Reutilización e integración en proceso

El parser conserva metadata de estructuras por procedimiento y restaura la tabla
global al salir de cada declaración. Los subcampos ya usan los slots tipados de
locales, con inicialización y referencias vivas; no fue necesario crear otro
intérprete, almacenamiento o circuito de ejecución. El backend Rust existente
genera celdas locales y código nativo que utiliza esos mismos contratos de tipos.

El índice R08 registra estructura/campos con identidad `(procedimiento,nombre)`;
la navegación source_tools filtra y salta a su ubicación real del buffer sin
mezclar Detail de procedimientos diferentes. El debugger puro muestra los campos
locales y los aliases REF/CONST en la activación actual, sin copiarlos a globales.

Los hosts SQL calificados locales se enlazan al scope vivo existente y dejan de
ser utilizables después del RETURN. Se probó tanto cuerpo interpretado como
módulo realmente generado y compilado. El dispatcher recibió/resolvió valores
sintéticos: **no es prueba de motor SQL/Db2**. Los operandos completos de I/O por
registro siguen requiriendo una estructura **global**; el parser rechaza usar una
local como buffer, sin dejar que llegue a un binding incompatible.

## Ejemplos y evidencia

- [local_structures.rpgle](../../rpg_frontend/examples/local_structures.rpgle):
  cálculo de líneas, inicialización por llamada, recursión y referencias/CONST;
  mismos nombres de DS en tres procedimientos. Entradas negativas/límite comparan
  intérprete y nativo, incluidos errores con posición exacta.
- [local_structure_sql.rpgle](../../rpg_frontend/examples/local_structure_sql.rpgle):
  host local7→8, resultado global8 y rechazo de un scope capturado ya vencido.
- Frontend: **213 Rust** (8 nuevos); ejemplo nativo: **52** (2 nuevos); navegador
  afectado: **21** (1 nuevo). Total **286 PASS /11 nuevos /0 FAIL /0 ignored**.
- Clippy all-targets `-D warnings` y formato de los tres manifests, con locks
  existentes y compilación `--locked --offline`. Sin nuevas dependencias ni
  ejecución del root runtime. La clausura de dependencias del frontend son cinco
  crates locales; el resto de consumidores continúa fuera de libl400.

La evidencia mínima y los hashes se conservan en el cierre D07CC. La recuperación
se verifica desde los blobs publicados en Git, sin bundles/backups repetidos.
No se repiten suites de código no afectado ni se suman sus resultados históricos.

R09/R08/G07 generales siguen parciales: ABI/ILE/prototipos externos, driver/editor
y autoridad/revisión instalados, debug nativo/SQL/I/O y aceptación de aplicación
catalogada siguen pendientes. ISO/full/ARM64, Db2 y multiusuario/reinicio no
ejecutados; XML conserva su warning histórico y no se recalifica. F09/cinco
archivos intactos, fuentes denegadas sin reintento y SLS/TIMI excluidos. Sin
Code for IBM i/TN5250, cambios de acceso/host, PR edits, merge, tags o Actions.
