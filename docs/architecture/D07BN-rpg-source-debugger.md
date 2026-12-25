# D07BN — depuración cooperativa de fuentes RPG

23/10/2026, linux400 Codex Cloud. Base
`d7df3dad798133605fffe35777ce3d843c6cd253` (D07BM). R08/F07 exige breakpoints,
paso y variables. El árbol revisado no tenía debugger; los listados/opciones de
compilación previos no lo implementaban. Este incremento permite inspeccionar
la ejecución real del intérprete puro, sin runtime instalado o manipular procesos.

## API y semántica

`Program::debug_sites()` enumera posiciones físicas ejecutables y procedimiento.
`Program::debug(inputs, options, handler)` usa el mismo Engine, valores, alias,
control de flujo y presupuesto que execute. Al detenerse entrega `Stop` con
posición/tipo de operación, motivo, stack, variables visibles y globales.
CHAR/PACKED/INT/IND se representan como texto tipado exacto, sin float.

- Entrada antes de la primera operación, opcional mediante stop_at_entry.
- Hasta128 breakpoints de línea o línea/columna. Una línea con varias sentencias
  cubre todas; una columna exacta selecciona una. Declaraciones/posiciones sin
  operación se rechazan antes de ejecutar; un breakpoint válido puede no alcanzarse.
- `StepInto` alcanza el siguiente punto de ejecución, también dentro de llamadas.
- `StepOver` alcanza la siguiente operación en la misma invocación o un ancestro.
- `StepOut` alcanza la siguiente operación de un ancestro aún vivo; desde MAIN
  continúa hasta un breakpoint o el final. Breakpoints explícitos siempre tienen
  prioridad sobre next/out, incluso en una llamada más profunda.
- IDs de invocación distinguen recursión y llamadas hermanas: igual profundidad
  no implica el mismo frame. No representan jobs, procesos o activation groups.
- Paradas antes de asignación, condición IF, CALL, RETURN, LEAVE/ITER y de cada
  test de bucle. DOW prueba antes del cuerpo, DOU después; no agrega una segunda
  ejecución de la condición ni evalúa expresiones para inspeccionarlas.

El handler es síncrono y recibe texto copiado, no referencias mutables o storage
que sobreviva al frame. Expone nombres locales/globales, CONST y grupos de alias;
una variable local que oculta una global no borra la vista global separada.
Las inspecciones no mutan variables, cambian CONST ni consumen más instrucciones
RPG. La aplicación del presupuesto conserva el orden previo de validación y los
mismos pasos/profundidad de execute, sin costo adicional por cada inspección.
El handler controla su propio tiempo/memoria; no hay timeout del callback.

`Report.status` distingue Completed, Stopped por comando, Failed con Diagnostic;
Report.globals contiene los globales finales/parciales efectivamente alcanzados.
Un error de configuración/input devuelve Err antes de ejecutar. Stop abandona
sólo esta invocación del intérprete. No reejecuta operaciones ni guarda una
continuación reanudable: los valores inspeccionables no son un checkpoint o
mecanismo de persistencia/recuperación.

Sólo perfiles puros RPG-FREE1 y RPG-COLUMN1 ya admitidos. No instrumenta SQL,
I/O por archivos, runtime, procesos nativos, servicios, jobs/historial o F09.
Las otras rutas de Engine conservan el observador desconectado; no se añade un
canal de inspección al servicio ni se altera su autoridad. Esto no es debugger
instalado/IBM/ILE ni depuración de un ELF compilado.

## CLI y ejemplo útil

```sh
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-debug -- \
  --source rpg_frontend/examples/debug_values.rpgle --break 12
```

Se detiene antes de `Total=Compute(N)`. En stdin:

```text
print N
step
where
locals
print Arg
global N
next
print N
continue
```

El ejemplo muestra parámetro por referencia Arg/N, Price local
9007199254740992.03 y resultado9007199254740992.05; N termina3. `--fixed` selecciona
RPG-COLUMN1, `--input NAME=VALUE` provee iniciales y --steps/--depth limitan la
misma ejecución (1–100000/1–32). No detección automática de formato ni SQL.

Comandos: step, next, out, continue, print NAME (visible), global NAME,
locals, globals, where, quit y help. Desconocidos no avanzan; no admite
asignaciones/evaluación de expresiones. EOF y quit dejan Stopped antes de la
operación actual. Comandos hasta256bytes. Exit0 completo,1 error de programa,
2 uso/configuración/IO,3 detenido sin completar. --source admite hasta65536bytes.
No terminal/raw mode, señales, attach, ptrace, PIDs externos o permisos.

## Verificación y alcance restante

PASS285Rust:164frontend,55sesión,66nativo;15 nuevos (14frontend/CLI y1paridad
con RPG realmente compilado). Clippy all-targets -D warnings/formato de tres
crates y sesión sin features PASS. Dos PG live ignorados. La suite de format_file
sin cambios no se repitió; su PASS22 de D07BM conserva su alcance propio.

Las pruebas cubren breakpoints físicos/columnas, pasos/ancestros/recursión,
llamadas hermanas, alias/ref/CONST y shadowing, snapshots sin referencias vivas,
DOW/DOU y presupuestos idénticos, efectos realmente alcanzados antes de stop/error,
CLI/EOF/entradas inválidas. La prueba nativa compara globales/diagnósticos con el
mismo fuente RPG compilado; no se presenta como depuración nativa. Resultados
SQL de regresión sintéticos, no motor real. Rustcheck inicial detectó un préstamo
del hook atado al dispatch; se separaron lifetimes. Se conservaron fallos iniciales,
se corrigieron llamadas de helper y warnings de tests; gates finales PASS.

Restan debugger instalado/PDM/SEU, ABI y depuración de ejecutables, autoridad de
sesiones reales y adaptación de SQL/I/O; R08/F07 general permanece parcial.
No integración instalada/ISO/full, raíz GnuCOBOL ni motor real calificados. La
advertencia preexistente libxml212/209 continúa en la regresión COBOL, XML no
validado. F09/cinco archivos y ensayos permanecen intactos, sin operación equivalente.
Sin dependencias nuevas, host/credenciales/seguridad, backups, merge, tags o Actions.

La [revisión de fuente Db2](../plan/db2-decision-source-review-20261023.md) registra
la cita exacta de D04D y que la conversación primaria no está disponible aquí.
Se conserva PostgreSQL como soporte actual y Db2 Community no productivo como
objetivo pendiente hasta confirmar la instrucción posterior; este debugger no
depende de ninguna de las dos decisiones de motor.
