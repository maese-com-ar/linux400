# Entrada SSH a la terminal Linux/400

## Instalación con operadores locales y remotos

En la instalación de disco, QSECOFR define una clave para la consola.
El asistente muestra la hora UTC. Enter conserva el reloj. Un cambio
requiere escribir `UTC` antes de ajustar el reloj del sistema y el RTC.
El campo de perfil admite de una a diez letras o dígitos, con una letra
inicial. Enter sin nombre termina el alta. Cada operador recibe un UID,
una clave local y acceso al socket del servicio mediante `l400users`.
El grupo de aplicación se puede compartir entre operadores creados
durante la misma instalación. Los grupos preexistentes quedan reservados.

La consola principal muestra el ingreso de QSECOFR. Un operador local
puede ingresar por las consolas virtuales tty2 a tty6. Para autorizar la
terminal remota de un operador, pegue únicamente su clave pública
`ssh-ed25519` y compruebe la huella. Elija una interfaz con MAC única,
una IPv4 con prefijo y, si hace falta, la puerta de enlace. La confirmación
`SSH` habilita el puerto 22 de esa dirección en el siguiente IPL. Anote la
huella y la clave pública del equipo que muestra el instalador. Verifique
esa identidad antes de aceptar la conexión desde el cliente.

El supervisor prepara el acceso remoto después de validar la base y
publicar el socket del servicio. Si faltan la interfaz o la configuración,
la consola local sigue disponible. El SSH del producto requiere clave de
un perfil admitido y una PTY. El comando forzado lleva a la terminal del
producto y rechaza comandos del cliente. El perfil se obtiene del UID ya
autenticado, nunca del texto de la conexión. El servicio verifica a su vez
las credenciales del proceso. La barra muestra perfil, biblioteca, prefijo
del trabajo y estado efectivo. `SIGNOFF` cierra la conexión. Cada ingreso
inicia otro trabajo. Ninguna cuenta remota obtiene UID 0.

El ensayo `scripts/test/test_ci_iso_install.py --terminal-pair` agrega dos
sesiones simultáneas desde un segundo invitado sin disco. Sólo los invitados
comparten un par de sockets anónimos. No hay interfaces TAP, reenvío al
host ni servidor externo. El invitado instalado arranca desde UEFI y el
cliente carga claves efímeras en memoria. Los registros de ambos arranques
identifican la clave pública del equipo, dimensiones y trabajos.

## Antecedentes y alcance

Actualización 23/10/2026: [R16/R17 fueron diferidos por el usuario](../plan/future-client-features.md). El100% de Code for IBM i oficial y TN5250 TCP/IP real son features futuros, fuera del cierre de la versión actual. Este documento conserva el **perfil SSH interactivo vigente**, con rechazo de exec/SFTP/shell. La futura extensión exige otros canales y cliente tn5250; esas decisiones de arquitectura/acceso siguen abiertas y no se activan ahora. La evidencia SSH/TUI siguiente no prueba TN5250.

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
