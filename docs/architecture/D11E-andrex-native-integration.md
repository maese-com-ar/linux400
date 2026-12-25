# D11E — Integración Andrex, 21–22/10/2026

Actualización22/10: [D11F](D11F-concurrency-batch-rc.md) resuelve el destino de
logs, RC, batch1s y concurrencia con pruebas reales. Este documento conserva el
estado histórico D11E y sus límites, no es el checkpoint actual.

D11B/C/D pasan de contratos preparados a un ensayo nativo de desarrollo. Esto no
cierra F11 ni los demás hitos F05–F13. Se conserva cada intento y su evidencia;
los resultados históricos no se suman como pruebas nuevas del candidato.

## Candidato y herramientas

Base D11D 9b20aafa677efde597ded81de244b573afd48343, WIP única/PR17 draft/develop.
Rust stable instalado 1.99.1, observado explícitamente, sin cambiar el default.
Actualizaciones compatibles oficiales cc1.9.0/libc0.2.191/serde_json1.0.154/
sha2 directa0.11.1/tokio1.54.1/Inkwell0.11.0 y ambos locks. Auditoría oficial
PASS con la excepción opcional LLVM22/llvm-sys221.1.0 frente a231.0.1: Inkwell
ya admite23, pero el host no tiene LLVM22/23. Esa excepción no es upgrade o gate.

GnuCOBOL3.2 se extrajo de paquetes Ubuntu3.2-4build1 en sysroot privado del
respaldo, con hashes APT preservados; no se instaló en el host. Config, copybooks,
includes y libcob/RPATH explícitos. No se verificó una firma GNU. PostgreSQL18.6
usa una imagen ya cacheada por digest, sin pull, red o puertos publicados, con
Unix socket y raíz/datos sintéticos nuevos. No se configura un servicio operativo.

Build userspace --locked, excluyendo l400-ebpf, jobs1. Las pruebas crean archivos
privados con umask0077 sólo en sus hijos. El primer intento l400 con umask0002
falló por fixtures que nacían accesibles a grupo; se preservó. No se cambian
permisos existentes ni guardas/assertions de privacidad.

## Correcciones y resultados

El probe COBOL confundía atributo CBL con formato ELF. Ahora exige ambos: atributo
CBL exacto y magic ELF real. WRKACTJOB recortaba CPU/RSS tras añadir prioridad:
la altura del detalle sigue sus líneas, acotada al área disponible, con regresión
80/132 columnas y diagnóstico completo del probe nativo.

El fixture PG optativo --order-close usa el mismo marcador sintético explícito
D11A, sólo en su nueva raíz privada, nunca creado por el instalador. Crea otros
SBSD/JOBQ con dos slots y libera explícitamente su nueva cola; QBATCH/quotas/
timeouts quedan intactos. --concurrency-jobq selecciona esa cola sin reconfigurarla.
Los intentos que faltaban marcador o dejaban ambos jobs Queued se conservaron
como FAIL, sin calificarlos como concurrencia. La liberación posterior tampoco
acreditó overlap: ambos permanecieron Starting durante la ventana observada.

| Control ejecutado | Resultado y alcance |
| --- | --- |
| Gate rápido | l400880, clc89, TUI307: 1276 casos Rust distintos; formato/stubs/Clippy l400 PASS. TUI incluye nueva regresión y Clippy all-targets PASS. No sumar las repeticiones. |
| Python offline | PASS210 métodos, incluidos44 del puente C simulado y41 del oráculo; no son controles PostgreSQL. |
| Primer bloque nativo | Compilación de servicio86, módulos COBOL70, DDS67 y D11A32 PASS. Ejecutados antes del último cambio TUI y del intento RC. |
| PostgreSQL acotado final | PASS70 controles del wrapper --cobol --call --order-close; blocked_checks vacío, UID1000. Sin --authorities, --batch ni --order-close-concurrency en este resultado. |
| D11C secuencial | PASS17: entradas reales PF/SQL, decimal COBOL, stock/intent, reintento, transacción exterior preservada, rollback por faltante, reparación explícita, input cambiado/ausente/cuarta fila y recibo cancelado. |
| Reaperturas D11 | PASS3 snapshots completos: cierre ordenado, SIGKILL del runtime propio y SIGKILL/restart del contenedor PG propio. PID peers436526→437680/437691/437980, UID/GID1000 iguales. Órdenes/stock/ledger/spool/control/IDs idénticos, sin replay. |
| Concurrencia | FAIL: cola retenida en primer intento; liberada, ambos Starting/POSTGRESQL sin PID durante1,5s. No se observó Running/PID/current. Causa del arranque pendiente de diagnóstico; no se afirma que aumentar tiempo lo arregle. |

La opción --order-close-concurrency exige el caso concurrente de forma explícita;
un fallo sigue siendo FAIL, sin degradación automática a secuencial. El PASS de
reaperturas se obtuvo en otro fixture nuevo sin ese caso, no acredita persistencia
de jobs concurrentes. Se prepara captura de terminales/logs/snapshot después de
liberar el lock antes de afirmar el fallo de overlap; esa rama diagnóstica nueva
aún no fue ejecutada. Sigue faltando una barrera de arranque que respete el
lock_timeout existente, y demostrar el efecto único bajo solapamiento real.

El intento RC parcial recompiló algunos binarios normales antes de detenerse;
no se afirma un SDK congelado único para todos los bloques. Se conservan el
manifiesto inicial y la comparación final. Compiladores C/CL/COBOL y libl400.a
mantienen hash; runtime/CLI/importador/TUI/probes cambiaron de hash. El PG final
se ejecutó después de ese intento y del build TUI; los tests TUI finales sólo
recompilaron os400-tui. El respaldo captura los12 binarios/biblioteca esenciales
finales y sus hashes, no una imagen instalada ni todos los artifacts de target.

Regresión combinada PG anterior: fallo del caso deadline TIMEOUT1, que esperaba
el primer efecto SQL41. No se observó esa condición; no se declara causa cierta
ni se cambia el timeout. El fixture ahora retiene estado terminal, joblog y SQL
antes de las aserciones para el siguiente diagnóstico; esa mejora aún no fue
ejercitada por el caso fallido. El caso batch normal sí pasó, con CPU/RSS en
80/132 columnas. El ensayo D11 independiente no sustituye la regresión combinada.

## Límites y continuación

RC all fue detenido por el propio agente antes del paso eBPF que crea output/,
destino previamente bloqueado. No se reintentó ni redirigió. Se conserva guard
para no crear logs cuando falta bpf-linker, pero aquí existe bpf-linker y ese
paso sigue pendiente. Auto-review rechazó revertir ese guard dentro de un comando
combinado; dicho comando no se ejecutó. La integración PG independiente posterior
sí fue aprobada. No se usa otro LOG_DIR para eludir el destino ni se modifica
seguridad/montajes. Se pidió aclaración/autorización concreta para el destino
original, aún pendiente; no se presupone por silencio. Publicación pendiente
por RC incompleto, regresión batch y concurrencia sin calificar.

Persisten cortes reales dentro de carga/COMMIT/spool/recibo, incertidumbre de
transporte y checkpoint/backup/replay coordinados. Caídas después del cierre no
prueban esas fronteras ni powerloss. Tampoco clientes/artículos/cabecera-detalle-
stock generales, RPG/DSPF/PRTF/ILE, cgroups/retención/registry operacionales.
Sin ISO instalada/IPL, ARM64 protegido, full/BPF/ZFS/cgroups, Oracle o LLVM opcional.
Las observaciones de autoridad de la suite PG no son aceptación multiUID global.

## Continuación reproducible

Con SDK y sysroot GnuCOBOL explícitos (variables COBC/COB_CONFIG_DIR/COB_COPY_DIR/
COB_CFLAGS/COB_LIBS/LD_LIBRARY_PATH registradas), la fase PG aprobada usa:

```sh
python3 scripts/test/test_runtime_database.py --bin-dir "$BIN" \
  --cobol --call --order-close --evidence "$NEW_EVIDENCE"
```

Para el caso aún no aprobado añadir --order-close-concurrency en otro fixture
nuevo y conservar todos los resultados. No ejecutarlo sobre datos operativos.
Primero diagnosticar arranque/terminales y deadline1s; después corregir barrera
y ensayar concurrencia, cortes reales y regresión combinada. RC completo y
publicación WIP requieren resolver su destino/controles, sin CI sustituto.

Evidencia conservada en integration-9b20aaf dentro del punto recuperable D11B:
order-close-pg-recovery.json y cuatro reportes order-close-pg-recovery-order-close-*,
los FAIL anteriores runtime-database-initial/retry1/retry2 y targeted/targeted2/
targeted3, quick-gate-private, test-tui-final, clippy-tui-final y auditoría oficial.
El cierre externo registra commit/bundle/fsck/hashes y archivos finales; no se
sobrescriben bundles/evidencia D11B/C/D. Franja pesada liberada22/10 a00:17UTC;
no se lanzan nuevos builds o suites pesadas mientras RENT la usa.
