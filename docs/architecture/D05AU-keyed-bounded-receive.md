# D05AU: recibo keyed acotado y espera cooperativa

Metadata68 extiende `RCVDTAQ` keyed con `RCVFMT(*HEX) MAXLEN(0..64512)`, default
64512. MAXLEN sin RCVFMT continúa inválido. Conserva clave binaria de longitud
exacta, las seis comparaciones y selección de menor clave calificante/FIFO entre
iguales. El límite se comprueba sobre la entrada seleccionada antes de peek o
retiro; no se salta una entrada grande para devolver otra pequeña. `ReceiveLimit`
es error definitivo sin efecto/poison, no Empty/Timeout ni un retry automático.

El recibo binario conserva los nueve campos keyed y agrega MAXLEN al final:
DTAQ, ID, KEYORDER, SEARCH_KEYHEX, KEYHEX, SEQUENCE, LENGTH, DATA_HEX, PEEK, MAXLEN.
Su message es hexadecimal completo. El recibo legacy sigue teniendo nueve campos
y el mismo message de texto lossy; la ABI C/COBOL de extracción guardada no cambia.
Dimensionar o reextraer un campo cacheado jamás ejecuta otro receive. Un acuse
perdido sigue siendo incierto, sin garantía exactly-once para aplicaciones.

`DataQueue::receive_keyed_bounded` es nonblocking y sled-only. La API Rust de
espera anterior conserva su contrato, usando máximo64512. El comando con WAIT
distinto de0 requiere servicio; no se implementa una espera paralela en el cliente.

Todos los receives keyed del servicio, incluidos los legacy, usan un plan
preparado: fija path e ID, valida layout/backend, y vuelve a comprobar permisos,
identidad de cola y cancelación en cada poll. Libera el lock de catálogo antes
de dormir. Así una espera no impide administrar el catálogo. Una contención de
catálogo puede producir CPF3202 definitivo sin efecto; no se reintentan errores
de backend, autoridad, ID o IO. Sólo Empty permite seguir esperando hasta el
deadline finito. OBJID explícito mantiene su restricción WAIT0, PEEK exige USE y
consumo CHANGE. Un cambio de ID nunca adopta la cola reemplazante.

Cada poll de FIFO y keyed observa nuevamente NSS y sus grupos; UID y perfil deben
coincidir con el original. Observación fallida o binding distinto deniega antes
del efecto. Esto no certifica refresco global de todos los comandos ni la matriz
multiusuario entre namespaces. Pruebas de cambios de UID/perfil y grants son
fixtures puros/sintéticos, sin modificar usuarios o seguridad del host.

```cl
RCVDTAQ DTAQ(QGPL/ORDERS) KEYHEX(0100) KEYORDER(GE) +
  RCVFMT(*HEX) MAXLEN(256) WAIT(2)
```

CL C puede ejecutar el comando genérico y capturar CPF de límite. Este incremento
no agrega KEYVAR/HEXVAR/LENVAR para proyección CL keyed ni ABI general por
referencia. La proyección FIFO anterior sigue intacta y rechaza claves en colas
FIFO. Valores HEX conservan NUL/no-UTF8; no hay equivalencia de colación IBM.

Validación: seis unidades nuevas cubren comparadores, oversize sin skip, peek,
límites0/64512, cancelación, ocho consumidores/100 entradas, recibos legacy/
binarios, permisos/ID y bindings NSS.43 checks nativos actual UID cubren CLI con
64512 NUL, C/COBOL y extracción repetida sólo del caché, CL desde SRC/CALL,
productor demorado, timeout, cancelación por disconnect, cuatro consumidores,
administración de catálogo durante espera legacy, apagado y reinicio sin replay.
La carrera de catálogo acepta éxito o busy sin efecto; esta ejecución obtuvo
éxito y el wait entregó su entrada. Primer fallo fue fixture sin source PF: se
crea CRTSRCPF explícitamente, sin relajar el parser. Logs previos se conservan.

Regresiones ABI keyed24/FIFO35/waits40,1017 Rust y90 Python, formato/build/Clippy/
terminal/UID negativos/RC pasaron. No hardware protegido, IO fault real,
PostgreSQL actual, BPF/ZFS/cgroups/full, ISO/install/persistencia/reboot/Oracle.
No nuevos formatos persistentes/tipos/protocolo/ABI/deps, instalaciones,
credenciales, contenedores, host, red, uploads o GitHub. F05/F06–F13 siguen abiertos.
