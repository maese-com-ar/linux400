# D05DA — trasladar una salida pendiente a otra OUTQ

24/10/2026. R11/F05, CMD98. Desarrollo ordinario independiente del historial/crash
F09, de Db2 y de recursos físicos. No instala, inicia ni ejecuta writers.

## Flujo y límites

```text
CHGSPLFA SPLF(123) OUTQ(QGPL/REPORTQ)
```

Requiere exactamente una acción: OUTQ explícito LIB/OUTQ o el STATUS previo
(*READY/*HELD). Mezclarlos o no especificar ninguno falla antes de efectos.
Sólo un archivo Ready/Held puede trasladarse; Writing, Interrupted, Delivered y
Cancelled se rechazan. No se reimprime una salida final ni se resuelve una salida
incierta mediante cambio de cola. No se añade movimiento en lote o ruta física.

Número, productor UID/perfil/sesión/job, nombre, clave original, payload/digest,
receipt y hold individual permanecen sin cambios. Sólo cambia `queue`; la
`admission_queue` original conserva el dominio de deduplicación. Dos archivos
admitidos con la misma clave en OUTQ diferentes siguen siendo distintos, aunque
terminen en la misma cola. Repetir la clave original no crea ni mueve una salida.

El hold lógico de la OUTQ destino existente se conserva. El default de admisión
de una OUTQ no cambia el hold de un archivo trasladado: Ready/Held se conserva.
No hay claim/envío/writer automático. La operación usa la misma decisión atómica
de `Store::change`, sin nuevo formato, archivo de historial, journal paralelo,
protocolo de recuperación o reintento automático. Se conserva el comportamiento
existente de bloquear el store ante persistencia incierta.

## Autoridad e identidad vigentes

El servicio conserva su contexto y controles existentes: NSS actual, guard si
existe, lectura de catálogo y lock de store. La OUTQ origen actual exige *CHANGE
para el productor o *ALL para otro productor. La destino exige *CHANGE. Se
comprueban biblioteca/tipo/ID/nombre actuales; un ID rebindeado a otro nombre no
puede adoptarse. No hay parámetro owner, actor, ruta Linux o permiso nuevo.

WRKSPLF/WRKOUTQ/DSPSPLF muestran la ubicación actual con su autoridad vigente.
Una confirmación por clave de admisión original puede referir ahora a otra OUTQ:
antes de devolverla se exige *USE actual sobre esa ubicación. Revocarlo no causa
otra admisión ni revela la nueva cola. Consumidores que exigen un recibo de ruta
original deben tratar una ruta distinta como resultado a revisar, no reenviar.

F4 describe OUTQ y STATUS mutuamente excluyentes. STATUS y STATE no se rellenan
simultáneamente por default. STATE/FILE siguen siendo sólo del modo local legado;
ese modo rechaza OUTQ explícitamente antes de tocar un archivo. El runtime
configurado sigue siendo autoritativo y no cae al modo local tras un error.
CMD98 necesita la actualización normal de metadata al instalar; no se activa aquí.

## Verificación y límites de aceptación

Fixtures usan los handlers reales y roots privados con catálogo/autoridades
actuales. No invocan `execute_request`, el historiador, `filesystem::recover`,
Worker/CALL, un writer, terminal real, host ni cambios de identidad del proceso.
La prueba de guard de estados usa datos sintéticos en memoria, sin ejecutar
claims, fabricar recibos ni reabrir una salida en curso. La persistencia se
comprueba sólo tras una operación completada y cierre normal.

Este bloque cierra routing pendiente por comando/F4 dentro del subconjunto.
No cierra R11: retención, destinos/impresión física, writers operacionales e
integración instalada siguen parciales o sin aceptar. F09 y cinco archivos
permanecen intactos. Véase el [corte reconciliado](../plan/development-cut-20261024.md).

Calificación Cloud:13 tests Rust distintos PASS,8 nuevos; Clippy estricto core,
rustfmt y check del binario TUI PASS. Se prueban las rutas de datos/autoridad y
la admisión de informes afectada; no se repiten productores nativos sin cambios.
La consola instalada, F4 en terminal real y el transporte FFI instalado no se
ejecutan ni se declaran aceptados por estos fixtures.
