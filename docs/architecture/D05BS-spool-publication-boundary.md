# D05BS — Frontera de publicación del backup de spool y writers

Parcial original F05/F09: confiabilidad del backup frío de spool/writers. Una
prueba nativa con UID real y datos sintéticos mostró que `l400-spool-backup capture`
publicaba un paquete aunque había recuperación de catálogo pendiente. El FAIL,
el SHA del binario anterior y las operaciones quedaron conservados en la evidencia.

Capture y restore ahora consultan el guard de catálogo pendiente después de
tomar el lease de raíz y de nuevo antes de publicar. No reparan el catálogo ni
reconcilian claims. Continúa siendo obligatorio detener todos los writers y
resolver su incertidumbre, y recuperar el catálogo OUTQ/bibliotecas por separado.
No se crea un SAVLIB, otro comando, una política de autorización o un checkpoint
coordinado. JSON1, CMD83, policy2.6 y ABI C siguen iguales; SHA no es firma.

Las lecturas privadas comprueban inode/dev, tipo, UID/GID/modo, links, longitud y
mtime/ctime antes y después, además de la correspondencia con el nombre. Se
mantienen los límites existentes y se rechazan archivos sustituidos o cambiados.
La validación de dominio NSS/UID/GID/boot y del historial quiescente no cambia.

Capture conserva FDs de raíz, spool y directorio de salida. Después de escribir
y sincronizar el paquete temporal, fija su generación. Antes del rename revisa
esas identidades, el archivo temporal y sus bytes exactos, el snapshot de origen,
catálogo/NSS, pending y destino ausente. Si la publicación falla, desactiva la
limpieza del temporal y devuelve su ruta para inspección; no borra un nombre
reemplazado ni sobrescribe un paquete existente. También preserva la salida
publicada cuando el fsync del padre es incierto.

Restore fija el FD y la generación del directorio staged y de `state.json`,
escribe el snapshot validado con sus únicos anchors físicos nuevos y sincroniza
ambos. En la frontera exige exactamente ese archivo, la misma generación/nombre
y los bytes validados, catálogo/NSS/pending y ausencia de `.spool`. Un rename
NOREPLACE publica el estado. Un fallo conserva el staging completo, incluso
intrusos, archivos o directorios reemplazados. No se pierde material inesperado
por el destructor del temporal. Si el rename ya ocurrió, el estado publicado
sigue siendo único y se conserva ante un sync incierto.

Cuatro unidades nuevas cubren pending sin reparación, cinco fallas sintéticas de
capture, siete de restore y dos cambios de contador `next_claim` que siguen
siendo snapshots válidos. Estos últimos demuestran que validar sólo el esquema
no basta para publicar bajo el resumen de un paquete distinto. Se comprueba
preservación de nombres reemplazados, intrusos, colisiones, historial y staging.
Son14fallas de frontera, no cortes físicos ni defensa frente a un atacante con
el mismo UID; el lease y la raíz privada son garantías cooperativas.

La fixture nativa existente agrega rechazo de pending en origen y destino.
Recorre capture/verify/restore, historial Delivered/Held/Pending, counters,
sesión productora y deduplicación. Abrir lo restaurado no inicia writers ni
repite entregas. Sólo el despacho explícito produce lo pendiente en un endpoint
sintético local, usando el siguiente claim; un segundo despacho y el reinicio
del daemon no repiten efectos. El catálogo se clona como fixture independiente,
no se certifica una restauración instalada de bibliotecas ni un destino real.

PASS local1226Rust/125Python/fmt/build/Clippy/terminal,11unidades de backup spool
y24checks nativos, con el FAIL previo conservado.297regresiones pasan; se
reutilizan197checks completados antes de un corte del guard de temporales, y se
ejecutan sólo las dos suites pendientes después de compactar sus duplicados.
La fixture DTAQ reutiliza el catálogo tras revertir su alteración sintética y
probar igualdad exacta, evitando un segundo clon de dos PGMs de41MB. El intento
interrumpido no se cuenta como PASS. RC compuesto9.519sPASS: se verifican y
reutilizan las307entradas Rust actuales, y se ejecutan Rustdocs/restantes RC. Fuente y27artefactos se conservan por incrementos con bases verificadas;
se repite la misma fixture desde los nativos restaurados, sin sumar casos nuevos.

ISO completa, ARM64/RestrictSUIDSGID real, UID ajeno/enforcement full, PostgreSQL,
Oracle, hardware, reboot físico, migración entre boots, efectos externos y
recovery coordinado FS/DB/jobs/mensajes/spool/writers siguen sin aceptar. No se
usan Andrex, producción, nuevas credenciales, permisos del host o CI manual.
GitHub permanece sin reintentos del GET PR17HTTP401 ni su PATCH dependiente;
el cierre es local y se distingue del514c publicado anteriormente.
