# Entrada SSH a la terminal Linux/400

Actualización 23/10/2026: [R16/R17](../plan/client-compatibility-requirements-20261023.md) exigen 100% de Code for IBM i oficial y **TN5250 TCP/IP real**. La antigua exclusión de interoperabilidad no aplica a esos requisitos. Este documento describe el **perfil SSH interactivo existente**: su rechazo de exec/SFTP/shell sigue vigente. La extensión requiere esos canales y un cliente tn5250 remoto; hay una brecha de arquitectura/acceso que exige decisión y aprobación explícitas. No se relaja esta política ni se habilitan servicios por registrar el requisito. La evidencia SSH/TUI siguiente no prueba TN5250.

Decisión de Andrés, 2026-10-10T14:26:51.868Z: experiencia tipo5250 por SSH,
sin compatibilidad/interoperabilidad IBM ni salida a bash/sh en el flujo normal.

El template l400-session.sh identifica SSH_CONNECTION, SSH_CLIENT o comando
remoto antes de cargar perfiles, bootstrap o rescate local. Requiere terminal
en entrada y salida, rechaza argumentos/comandos remotos y recursión. Reemplaza
su proceso con os400-tui: UID existente, sin su/sudo ni selección de perfil.
Salida y fallo terminan la conexión; ejecutable ausente falla visiblemente.
No respawn ni selección de shell mediante L400_NO_TUI/boot-mode. La identidad
SSH sigue siendo autenticada por el servidor; estas variables son indicación
de contexto, nunca evidencia de autoridad ni sustituto de NSS/SO_PEERCRED.

Administración/mantenimiento usan comandos y diagnósticos del producto bajo
autoridades existentes del runtime. Este contrato no concede una shell externa
ni acceso de rescate por SSH, ni configura exec remoto/SFTP. Una vía externa
necesita decisión y autorización explícita separadas. El rescate de consola
preexistente no se activa por este camino.

Código de distribución, ocho fixtures PTY y E2E OpenSSH con TUI real en
contenedor descartable sin red externa ni puertos publicados. Servidor sólo
127.0.0.1:22222 dentro del contenedor; UID1001 y claves sintéticos eliminados
al terminar. Ningún sshd, cuenta, shell configurada, permiso ni acceso real
cambiado. Veintitrés comprobaciones: key auth, terminal 80x24/132x27, Sign On,
validación de entrada, UID, F3, desconexión, fallo SIGTERM y cierre/restauración
del cliente sin shell fallback. Exec remoto y ausencia de PTY denegados.

No certifica autenticación posterior de perfil/menú contra runtime, reconexión
de un job, ISO ni acceso SSH de producción listo. F04/F05/full siguen abiertos.
Ejecutar scripts/test/test_ssh_tui_e2e.py --evidence <archivo.json> con Docker,
imagen Ubuntu ya cacheada, OpenSSH local y target/debug/os400-tui disponible.
No descarga imágenes ni paquetes y no requiere modificar permisos/cuentas del
host. Copia artefactos a staging descartable; conserva libc/loader de la imagen
para evitar downgrades incompatibles. Regresiones de dependencias fallan antes
de arrancar si falta una biblioteca. Logs/capturas y hashes quedan en evidencia;
claves privadas nunca se incluyen.
