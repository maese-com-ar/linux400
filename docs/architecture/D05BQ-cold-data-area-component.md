# D05BQ — Componente frío de un área de datos tipada

Parcial original F05/F09. `l400-dtaara-backup` completa capture→verify→restore de
un objeto *DTAARA, con las formas CHAR/LGL/DEC ya implementadas. No agrega tipos,
ABI, backend, SAVLIB/SAVSYS ni una raíz instalada o un checkpoint coordinado.

```
l400-dtaara-backup capture --root ROOT --area AREAS/AMOUNT --output ARCHIVO
l400-dtaara-backup verify --input ARCHIVO --sha256 SHA
l400-dtaara-backup restore --root DESTINO --input ARCHIVO --sha256 SHA
```

API Rust público `l400::data_area_backup::{capture,verify,restore}`. El resumen
JSON da SHA, nombre, tipo, bytes de valor y precisión/escala cuando corresponde;
no muestra el valor. El archivo sí contiene los bytes y metadata capturados.
No es firmado: SHA esperado aporta integridad, no autenticidad o confianza PTF.

Se exige raíz/parent privados0700 del operador, área regular vacía0600 y sin
hardlinks, UID/GID físicos actuales y biblioteca privada0700 coincidente. Sólo
atributos user.l400 acotados; IDs durables32hex minúsculos y distintos. El runtime
debe estar detenido; se retiene el lease de raíz y se rechaza recovery pendiente
sin repararlo. Captura y restore requieren *ALL actual en biblioteca y área, con
NSS real y contexto interno del eUID, no identidad enviada por parámetros/env.
Se validan también los manifiestos/proyecciones canónicos de ambas autoridades:
ser owner con *ALL no certifica por sí solo esos bytes persistidos.

El paquete JSON canónico versión1 (máximo1MiB) guarda dos entradas: biblioteca
como referencia y área con carrier vacío acreditado, payload xattr exacto, IDs,
fechas lógicas/atributos/autoridades/modos y dominio NSS/UID/GID/boot/plataforma.
La lectura exige archivo privado0600/single-link y SHA lowercase correcto;
rechaza duplicados/whitespace/formas ambiguas por reserialización canónica y
campos desconocidos, además de límites/identidades/formato. No hay remap/chown,
adopción automática ni migración entre boots/hosts/versiones.

Se reutilizan `Area::decode/encode` y `catalog::snapshot`: CHAR ASCII L4A1,
LGL L4A2 y decimal canónico L4A3 mantienen sus límites, escala y exactitud;
corrupto no significa vacío ni se normaliza/repara. Verify materializa sólo una
copia privada temporal y vuelve a usar el snapshot/autoridades existentes, sin
abrir runtime ni modificar origen. Capture relee catálogo/generación/identidad
y pending antes de publicar el archivo exclusivo; no reemplaza un backup.

Restore exige que la biblioteca ya esté reconstruida y coincida exactamente.
No crea la biblioteca ni importa otros objetos. Revisa IDs en el catálogo
acotado, sin seguir enlaces; la biblioteca se permite sólo en su ruta esperada,
y el ID del área debe estar ausente. El helper se comparte con DTAQ sin cambiar
su forma persistida. En staging privado crea sólo el carrier vacío y aplica los
atributos capturados. Tras validación y callback de prueba revalida payload,
metadata, manifiestos, FDs/nombres, inventario, identidad/NSS, root, biblioteca,
pending y ausencia del destino. Una renameat2 NOREPLACE publica el área.

Una falla en esa frontera conserva staging para inspección, incluso valores
cambiados, intrusos o nombres temporales reemplazados; no borra material
inesperado ni reintenta. Si el rename fue confirmado y el fsync del padre falla,
informa publicación/sincronización incierta y conserva el destino. Lease/raíz
privada son garantía cooperativa; no certifican un atacante con el mismo UID,
powerloss físico ni recuperación automática de staging huérfano.

La fixture de UID propio usa el restore DTAQ real para reconstruir una biblioteca
compartida con su cola, después restaura los tres componentes DTAARA separados,
conserva/consume los bytes de la cola y prueba C/CL reales, los tres tipos, decimal mayor
que2^53, read/CHKOBJINT, edición aislada/reinicio de daemon, SHA/JSON/metadata/
autoridades inválidas, alias, pending y no overwrite. No equivale a aceptar
SAVLIB, backup coordinado FS/SQL/jobs/mensajes/spool/writers, multiusuario real,
transacciones/locks generales, migración, ARM64/full/PG/Oracle/ISO ni reinicio de
máquina. CMD83/policy2.6/ABI C/formatos de valores1..3 no cambian.

Verificación local21/10/2026:PASS1219Rust/125Python/fmt/build/Clippy/terminal,
cuatro unidades nuevas ycinco fallas sintéticas de frontera.42checks nativos y
222regresiones(79lifecycleDTAARA/44DTAQLIB/47DTAQcold/52MSGFLIB). RC compuesto
9.517sPASS,reutilizando core actual307entradas verificadas y ejecutando
Rustdocs/restantes RC. La negativa con SHA autoconsistente detectó que owner
*ALL permitía verificar un manifiesto de biblioteca corrupto:se agregó la
revalidación explícita de proyección canónica para biblioteca yárea,y se extendió
la unidad. El fallo ylos gates posteriores quedan conservados;no se atribuye a
cuota. Otros fallos corregidos:préstamo de Path enfixture/imports,Clippy y nombre
incorrecto de API C (se usa el header real `l400_result_field`).

Cierre externo conserva26nativos restaurados por bytes/modos/SHA y vuelve a
correr la misma suite42desde ese destino;no suma42casos distintos. Fuente por
fullae4+bundle Git,clone/fsck/blobs/modos/SHA y35tests desde checkout independiente.
Sin nuevo raw completo intermedio. GitHub PR17/patch permanecen bloqueados por
401 previo;esta tanda se cierra localmente,sin nuevos intentos,con borrador previo
preservado. No confundirla con push514c ya confirmado antes deesa denegación.

Builduserspace/rootfs incluyen el CLI y su enlace instalado. El checker de
toolchain instalado exige el archivo ejecutable y prueba --help;la barrera de
archivo ausente se verifica con los125tests Python actualizados. Sin construir
rootfs/ISO ni descargar paquetes o ejecutar CI:estos checks no aceptan imagen.
