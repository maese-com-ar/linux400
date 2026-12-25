# D05BR — Recuperación de biblioteca con un área de datos

Parcial original F05/F09. D05BQ guardaba CHAR/LGL/DEC y exigía recuperar la
biblioteca por otra vía. Ahora un paquete de área puede reconstruir su biblioteca
privada ausente junto con el único objeto capturado. El circuito ya no necesita
una cola DTAQ auxiliar para recuperar un área independiente.

```sh
l400-dtaara-backup restore --root DESTINO --input ARCHIVO --sha256 SHA --restore-library
```

API Rust: `l400::data_area_backup::restore_with_library`. La opción es explícita:
sin ella sigue siendo obligatoria una biblioteca existente idéntica. Si ya existe,
ambas formas usan la restauración estricta anterior; no adoptan una biblioteca
divergente ni reemplazan un objeto. No hay un comando SAVLIB ni un inventario de
todos sus objetos. El formato JSON1, los valores CHAR/LGL/DEC1..3, CMD83, policy2.6
y el ABI C permanecen iguales. El SHA esperado comprueba integridad, no firma.

Se reutiliza la validación completa del paquete: archivo limitado, privado y
single-link, serialización canónica, tipos y payload exactos, metadata y grants
canónicos, identidad durable, perfil NSS/UID/GID/boot/plataforma actuales. La raíz
de destino debe ser privada0700 del operador, con runtime detenido y sin recovery
pendiente; se conserva su lease durante toda la operación. La biblioteca capturada
es700 y el carrier vacío del área600. No se crean usuarios, claves o remapeos.
QTEMP queda excluida del formato frío y una QSYS ausente requiere recuperación
independiente. Los IDs de biblioteca y área deben estar ausentes del catálogo.

En un directorio temporal privado dentro de la raíz se materializa solamente
`LIB/AREA`. Se aplican los atributos capturados a FDs propios, se sincronizan
carrier, biblioteca y staging y se fijan sus generaciones. Antes de publicar se
revalidan FDs/nombres, generaciones de ambos objetos, inventario exacto en los
dos niveles, codec/payload/grants, NSS, raíz, pending, IDs y ausencia del destino.
Un solo `renameat2(RENAME_NOREPLACE)` publica el subárbol completo. No queda una
biblioteca vacía publicada antes del área ni se importan objetos no capturados.

Una falla de publicación conserva el staging para inspección, incluidos intrusos,
payloads cambiados y nombres reemplazados. Una sincronización incierta posterior
al rename conserva el destino y exige inspección antes de reintentar. El lease y
la raíz privada son garantías cooperativas; no certifican un atacante del mismo
UID, powerloss físico o limpieza automática de staging huérfano.

Tres unidades nuevas cubren los tres tipos, los modos explícito/estricto,
compatibilidad con biblioteca existente, IDs duplicados, pending y QSYS. Siete
fallas sintéticas justo antes del rename cambian payload, inventario, destino,
pending, biblioteca, carrier o manifiesto; se comprueba ausencia de importación
parcial y preservación del material inesperado. No son cortes físicos.

La fixture nativa recupera cada tipo por separado y luego compone tres áreas en
una biblioteca compartida. Comprueba paquete/identidad/grants, opt-in, SHA,
metadata inválida con SHA autoconsistente, aliases y pending, no overwrite y no
adopción. Compila y ejecuta C con el header explícito y `l400_result_field` con
canary, y CL tipado con DEC mayor que2^53; usa read/CHKOBJINT, cambia los valores y
reinicia el daemon. No usa DTAQ como requisito. Conserva origen, paquetes y
programas ajenos a la biblioteca recuperada.

Verificación local21/10/2026: PASS1222Rust/125Python/fmt/build/Clippy/terminal,
32checks nuevos y264regresiones (42componenteDTAARA/79lifecycle/44DTAQLIB/
47DTAQcold/52MSGFLIB). RC compuesto9.267sPASS, reutilizando las307entradas Rust
actuales verificadas y ejecutando Rustdocs y las funciones RC restantes.
Fuente y26artefactos se conservan por incrementos verificables con sus bases;
la misma fixture se repite desde los nativos restaurados, sin sumar casos nuevos.

No se acepta ISO, ARM64/full, otro UID, PostgreSQL/Oracle, migración entre boots,
hardware o reinicio físico. Falta consistencia coordinada con catálogo completo,
DB/jobs/mensajes/spool/writers y las demás filas del inventario F05–F13. GitHub
sigue sin reintentos tras el GET PR17HTTP401; esta tanda se cierra localmente.
