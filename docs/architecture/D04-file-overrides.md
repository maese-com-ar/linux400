# D04 — Overrides de archivos

OVRDBF sustituye el archivo, miembro o posición utilizados al abrir un cursor del servicio PostgreSQL. FILE identifica el nombre empleado por el programa. El destino se resuelve y autoriza en cada apertura.

## Operación

```text
OVRDBF FILE(ENTRADA) TOFILE(QGPL/VENTAS) MBR(OCTUBRE) OVRSCOPE(*CALLLVL)
CALL PGM(QGPL/CIERRE)
DSPOVR FILE(ENTRADA) LVL(*) MRGOVR(*YES)
DLTOVR FILE(ENTRADA) LVL(*)
```

| Comando | Parámetros admitidos |
| --- | --- |
| OVRDBF | FILE, TOFILE (`*FILE`), MBR, OVRSCOPE (`*CALLLVL`, `*JOB`), POSITION (`*NONE`, `*START`, `*END`). |
| DLTOVR | FILE (nombre, lista o `*ALL`), LVL (`*`, `*JOB`). |
| DSPOVR | FILE (nombre o `*ALL`), LVL (`*`, `*JOB` o nivel activo), MRGOVR (`*NO`, `*YES`). |

OVRSCOPE y LVL son obligatorios. Los ámbitos de activation group y los parámetros no admitidos se rechazan. TOFILE acepta nombre simple, biblioteca calificada, `*LIBL` y `*CURLIB`. MBR acepta un miembro exacto o `*FIRST`. POSITION(`*END`) permite iniciar la lectura con READP.

## Ámbitos y aplicación

La consola ocupa el nivel 1. Cada CALL crea un nivel; sus overrides afectan al programa y a las llamadas descendientes. El retorno normal o por error retira únicamente las entradas de ese nivel. Los overrides de job permanecen hasta DLTOVR o el cierre de la sesión.

La apertura procesa el nivel actual, sus antecesores y finalmente el ámbito de job. Cada entrada sustituye los valores que indica. Un cambio de TOFILE determina el nombre que se busca en los niveles siguientes; no se vuelve a recorrer el mismo nivel. Los atributos omitidos conservan el valor recibido de niveles anteriores. POSITION(`*NONE`) y `*START` retiran una posición `*END` heredada.

DSPOVR con LVL(*) presenta los niveles activos y el ámbito de job. Un nivel numérico selecciona ese nivel; MRGOVR(`*YES`) presenta el resultado aplicable desde ese nivel hasta el ámbito de job. La salida identifica archivo, destino, miembro, ámbito, posición y nivel. DLTOVR con LVL(*) sólo elimina entradas del nivel actual; no retira las de sus llamadores.

Se admiten hasta 128 entradas por job, sumando todos los ámbitos. Registrar el mismo FILE en el mismo ámbito reemplaza su entrada. DLTOVR valida todos los nombres antes de modificar el estado.

## Consistencia y límites

Los cursores abiertos conservan su vínculo cuando cambia o desaparece un override. Las aperturas posteriores comprueban destino, miembro y autoridades. COMMIT y ROLLBACK no modifican overrides. SQL y los comandos que nombran directamente un archivo conservan su destino explícito.

La sustitución está integrada con `L400RCD OP(OPEN)` y la API C/COBOL. Requiere una sesión persistente. Permanecen pendientes activation groups, comprobación de formatos, miembros múltiples, opciones adicionales e integración automática con las sentencias de archivo de cada lenguaje.

## Verificación

`test_runtime_database.py --records --authorities --cobol --call` verifica aperturas, miembros, QTEMP, permisos, transacciones, límites y aislamiento. Ejecuta llamadas nativas anidadas para comprobar fusión, redirección, eliminación local, conservación de entradas del llamador y limpieza al retornar por error.

El orden de aplicación sigue la [referencia de procesamiento de overrides de IBM](https://www.ibm.com/docs/en/i/7.5.0?topic=overrides-scenario-how-system-processes). El ámbito admitido por Linux/400 es el descrito aquí; no implica compatibilidad general con IBM i.
