# Runtime/PG/PF: ensayo actual parcial y límites — 30/10/2026

El runtime generado por Cargo en **CL-workspace/dev** arrancó contra
PostgreSQL18.6 real con SCRAM y socket Unix privado. Pasaron **siete vectores
funcionales SQL/PF** y cinco controles de infraestructura. El ensayo conjunto
**no pasó G06**: se detuvo antes de compilar o llamar CL.
[Recibo](g06-current-partial-20261030.json).

## Lo ejecutado

Dos jobs autenticados distintos; SQL estructurado con NULL, separadores y
NUMERIC20,2 exacto por encima de2^53; WRTPFM→SQL con decimal y apóstrofo;
UPDATE SQL→DSPPFM; miembro SECOND separado de la vista SQL del miembro default.
Los cinco controles adicionales son identidad de imagen, reglas HBA SCRAM,
password_encryption SCRAM, versión18.6 y socket Unix. No se suman controles
repetidos entre intentos ni estos siete a los67 Rust SQL históricos.

Se conservan tres intentos secuenciales bajo el **mismo reloj original**:

1. PG/SCRAM pasó; el runtime rechazó la configuración TCP de loopback porque
   exige socket Unix local. Se corrigió sólo el transporte del fixture a socket
   privado con Docker `network none`; no el guard del runtime.
2. `pg_isready` aceptó el postmaster temporal de initdb antes de crear la base.
   El runner canónico ya exige PID1 postgres; se reutilizó ese contrato.
3. Con readiness correcto arrancó el runtime y pasaron los siete vectores.
   `CRTSRCPF FILE(QGPL/G06SRC)` retornó CPF0001 tras activar SQL/data.

La limpieza se completó en cada intento: container/tmpfs propio, imagen recién
adquirida ociosa sin force/prune y directorio privado con passwords sintéticas
admin/jobs. Readback sin imágenes, containers o volúmenes; /tmp volvió al valor
inicial. Logs persistidos redactados; no contraseñas en argv/Git/recibos. No se
crearon cuentas/configuración del host ni artefactos nativos nuevos.

## Guard y correcciones del fixture

`Session.resource_job` empieza vacío. Después del primer SQL, `Job.bound()`
incluye la fachada estacionada: `execute_request_inner` permite sólo las rutas
integradas de `allowed_while_bound`. CRTSRCPF/CRTCLPGM no están en esa lista;
la fachada debe conservar la propiedad exclusiva de SQL/cursores/transacción.
El rechazo se mantiene; no demuestra que CALL haya fallado, pues no se alcanzó.

La corrección de orden prevista publica/compila fuentes propias **antes del
primer SQL en el mismo job fresco**, sin cerrar/reabrir el job, soltar su SQL o
relajar permisos. La receta se corrigió, pero esa secuencia completa en vivo y
la admisión de CALL con fachada activa siguen **sin ejecutar**. Esta explicación
es una inferencia del código y del rechazo observado, no aceptación de CL.

Dos regresiones Python red→green:

- Readiness rechaza PID1 shell aun si pg_isready tiene éxito; exige el postmaster
  definitivo y readiness simultáneamente. Ese helper, comprobado también en el
  tercer intento real, se comparte con la rama canónica sin tmpfs-supervisor.
- Un modelo mínimo de fases exige publicación por el mismo job antes de SQL.
  Comprueba orden del harness, no compilación/admisión o semántica del producto.

```sh
python3 -m unittest discover -s scripts/test -p 'test_runtime_g06_*.py' -v
```

El [probe](../../scripts/test/runtime_g06_cl_probe.py) conserva las futuras
assertions CALL/cursor/COMMIT/ROLLBACK/SQLSTATE, aún no calificadas en vivo. La
versión exacta ejecutada antes de corregir orden está preservada por hash en la
evidencia privada. `test_runtime_database.py --help` exit0; runner integral,
crash/F09/C/COBOL, suite Rust global y Clippy no se repitieron. Su imagen canónica
no se reemplazó por la variante de este ensayo.

## Capacidad y continuación

Limpieza específica aprobada: sólo los dos ELF antiguos identificados;
ganancia neta df512.860.160B (4KiB menos que sus bloques por el recibo nuevo).
Fuentes y herramientas actuales conservadas; los ELF retirados eran únicos y
regenerables, no copias idénticas prometidas. Ninguna otra poda.

Cada adquisición exigió≥5,625GiB iniciales. Pico muestreado2.225.819.648B bajo
tope2,5GiB; mínimo3.856.363.520B por encima de stop3GiB y reserva2GiB. Final
6.082.039.808B (~5,66GiB), superior al mínimo5,5GiB. Cierre a398,865s del reloj
original de540s, incluyendo los intentos anteriores; no se reinició el reloj.

Verificados562 inputs del núcleo,13 locks,22 bundles, seis dependencias,
401 nodos y250 outputs Cargo; guards originales intactos. La selección RPG
alternativa70833 sigue ausente: no se atribuye root-default/release como PASS.
La aceptación CL/dev de Cargo anterior se conserva con el mismo runtime/hash.

Siguiente ejecución: receta Unix/readiness/fases corregida, luego cursor,
transacción y CALL con sus gates reales. Separar datos/transacciones de la
publicación para capturar cobertura independiente si CALL/admisión falla.
No nuevo ensayo fuera del plazo aprobado ni afirmación de preliminar completo,
CI remota PASS, merge o deploy.
