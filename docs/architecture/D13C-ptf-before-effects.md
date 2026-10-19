# D13C — Rechazar mantenimiento PTF antes de efectos sin confianza

Base `1390b16bdb12e3fd504e961d92fdd14138d905bf`. La auditoría de `ptf.rs`
encontró ID usado como path, scripts anteriores a verificación, errores de copia
ignorados y rollback que registraba éxito sin restaurar. Los siete tests previos
incluían Result ignorado/no-panic; el checker ausente evitaba llegar al efecto.
No demostraban aplicación, rollback, precheck o rechazo real de downgrade.
Se conserva fuente/SHA y auditoría; no se ejecutó el baseline inseguro.

Las firmas públicas `apply_ptf`, `rollback_ptf`, `check_ptf` se conservan. Validan
ID ASCII de1..128 bytes, un componente opaco sin slash/control/espacios ni `.`/`..`.
Apply y rollback exigen confirmación explícita. Aun con confirmación y un ID
válido, retornan error que identifica los requisitos todavía ausentes: confianza
firmada, inventario instalado revisado y operación recuperable. Check tampoco
declara un paquete listo ni ejecuta precheck como sustituto de confianza.

La barrera es una función sin efectos: no consulta host/cache/historia/auditoría,
no invoca upgrade-check/shell/scripts y no modifica archivos. Se retiró el camino
inseguro, sus helpers y la escritura de éxitos ficticios. Las lecturas históricas
y listado existentes permanecen separadas; no se califican aquí. El inspector
sin firma D13B sólo acredita integridad del staging y nunca habilita esta barrera.

Esto es una corrección deliberada del prototipo: **aplicar o revertir PTF sigue
sin estar disponible**, con error observable antes de cualquier efecto. No se
implementó una operación exitosa artificial ni se trasladó mantenimiento a v2.
El contrato firmado y recuperable sigue siendo una obligación original R14/F09.
La futura implementación deberá reemplazar la barrera con verificación completa,
autoridad, revisión, inventario, recuperación y pruebas antes de habilitar efectos.

Cuatro pruebas del núcleo reemplazan los siete tests sin aserciones funcionales.
El conteo total baja tres por esa sustitución; no se oculta como pérdida de tests
de aceptación existentes. El ejemplo `ptf_maintenance_guard_probe` es un consumidor
enlazado real de las APIs públicas. `test_ptf_effect_barrier.py` ejercita errores
y concurrencia con inputs sintéticos, scripts/manifest/sentinel privados y
canarios PATH que sólo escribirían un marcador privado y terminarían con91 ante
una invocación accidental. No se ejecuta baseline ni contenido del paquete.
Se comprueban bytes/modos/mtime/ctime conservados y ausencia del marcador/destino.

Sin deps/lock/protocolo/metadata nuevos ni comandos PTF operacionales inventados.
No host/seguridad/instalación/claves/credenciales/contenedores/red/remotos.
Servidor prototipo y firma/trust/revocación, inventario/dependencias/versiones,
apply/rollback/recovery y aceptación instalada permanecen pendientes. No se
certifican cuotas, PG actual, ISO, ARM64 protegido, full, cgroups, UID ajena real,
persistencia/reboot u Oracle. Continúa la corrección de alcance Cloud anterior.
