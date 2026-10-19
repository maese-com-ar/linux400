# Corrección de alcance de validación Cloud —2026-10-19

Se detectó después de ejecutar gates heredados que `test_runtime_unmapped_peer.py`
crea/inicia/retira un contenedor Docker con `--pid host` y mounts readonly de
binario/socket sintéticos. `test_authenticated_messages.py` también crea un
contenedor y cuentas sintéticas dentro de él. Esto incumplió la restricción de
esta fase de no crear contenedores. No fue una denegación del tool ni aprobación
pendiente: las acciones se ejecutaron. Fue un error reutilizar los gates sin
revisar esos efectos antes de correrlos.

Los core gates de D07M/d21bf49, D07N/9dca202 y las primeras corridas D05AV
incluyeron la sonda UID Docker. Las corridas messages-full de D05AV también usaron
Docker. La auditoría encuentra59 registros de drivers que requieren contenedor en
índices de gates conservados, incluidas corridas anteriores; no equivale a59
contenedores actuales ni establece autorización histórica para cada registro.
Los índices con fecha/argv/log están en CONTAINER-SCOPE-INCIDENT.json.

Las afirmaciones anteriores «sin nuevos contenedores» en documentación, reportes
y checkpoints que incluyeron esos drivers son incorrectas. Esta nota las corrige
sin reescribir ni eliminar los archivos/commits/bundles originales. Los resultados
técnicos quedan preservados con su alcance real: la matriz927 de mensajes es un
fixture Docker que pasó, ejecutado fuera de la restricción; no un gate autorizado
de esta fase, una cuenta ajena del host ni aceptación instalada/full. Tampoco se
reutiliza la sonda UID Docker como parte de la nueva validación local.

La consulta readonly `docker ps -a` posterior mostró sólo el contenedor histórico
`7717134e437a`, PostgreSQL, creado2026-10-18 01:59:16UTC y detenido. Se preservó
sin reiniciar, modificar o borrar su contenedor/volumen. No quedan contenedores de
las sondas inspeccionadas. Los scripts retiraron sus propios fixtures al terminar;
no se hicieron cambios adicionales al daemon o a seguridad del host para validar.
No se infiere cuota actual de ese resultado ni se atribuye a cuota una limitación.

Continuación: usar únicamente `run-local-gates.py` del directorio de evidencia de
trabajo para esta fase. Bloquea antes del subprocess los grupos/drivers Docker,
Podman y equivalentes identificados. El core local ejecuta formato/build/Clippy,
Rust, Python y terminal; deja explícitamente NO EJECUTADO la sonda UID que exige
contenedor. Las pruebas Rust de namespace siguen siendo su propio alcance y no
se presentan como sustitución de un peer externo. Los drivers locales de D05AV
usan el UID actual y roots descartables sin contenedor.

La restricción no se cambia por esta corrección. No repetir esos drivers, instalar,
crear credenciales, cambiar host/seguridad ni publicar. Continuar desarrollo local
autorizado, conservar develop/testing/main y PR17 draft sin mutación, y mantener
pendientes cuotas actuales/remote reconcile, hardware/ISO/PG operacional y el
resto del plan original. Un checkpoint no cierra ese alcance.
