# D07EW — calificación nativa aislada del candidato concreto

Se calificó el subconjunto productivo de `283661cbeed84ce9a0809274a3e748172498ced8`
con sus fuentes/contratos C, RPG-FREE1, COBOL IS INITIAL y STEP Rust sin cambios.
El único cambio de código agrega dos ensayos optativos sobre los loaders y Host
ya existentes; no implementa otra capacidad ni un dispatcher.

## Frontera revisada antes de ejecutar

Los paquetes e imágenes se compilaron exclusivamente desde las fuentes propias
de `own_services::preliminary` y shims/copybooks de sus productores existentes,
en staging temporal privado. Los OBJID se obtuvieron de objetos SDK auténticos
de ese catálogo sintético, no de strings inventados ni del namespace instalado.
Se conservaron por separado revisión técnica opaca, metadatos de integridad,
admisión de código vivo por el Host confiable y admisión administrativa. Ningún
hash, flag o pedido del cliente produjo Approval en código de producción.

`Provisioner::start` necesita `data::JobSession`; **no se llamó**. Los ensayos usan
Image::open/mixed_registry y Host::new/with_catalog/borrow, con Session SQL genérica
y driver finito sintético. No instalan ni ejecutan serve_connection, Worker/CALL,
JobSession del motor, STRSQL interactivo, transporte humano, sockets, señales,
caídas, historial, journal/recovery/replay ni F09. No se cambió el host.
No se accedió a /proc ni a otro proceso: sólo se capturó el cierre de dependencias
explícitas ya residentes del propio proceso mediante la API existente.

Límites: un trabajo Cargo, un hilo de pruebas, como máximo dos jobs lógicos por
Host y120 unidades de trabajo/10 llamadas/8 niveles por invocación. No se requiere
DSPF para este candidato sin pantalla; no se añadió una por prolongar el ensayo.

## Resultado observado

| Componente | Ejecución real y comprobación |
| --- | --- |
| C | GCC existente → paquete → imagen → loader → RUN/COUNT, import STEP productivo y salida tipada. |
| RPG | Frontend propio/Rust1.99 existente → imagen C ABI3 → loader → RUN/COUNT desde la fuente RPG-FREE1, sin sustituir su resultado por un callback mock. |
| COBOL | GnuCOBOL3.2 existente → LP1RUN/LP1COUNT → imagen → loader → RUN/COUNT con libcob real, estado DDS caller-owned y scope productivo de generación real. |
| STEP/SQL | Rust productivo y Session reales con driver **sintético**: `select 37`, COMMIT y ROLLBACK explícitos del mismo ámbito; no conexión a PostgreSQL/Db2. |
| Aislamiento | COUNT privado entre dos jobs y, para C/RPG, entre ambas raíces. |
| Errores | Escala decimal inválida rechazada sin entrada/SQL ni cambio de contador; salida de error intacta. Error de transporte sintético deja Unknown, segundo intento no reenvía. |
| Cierre | Estados devueltos y dispose explícito una sola vez, sin SQL adicional. Imágenes cerradas lógicamente; RPG/COBOL NODELETE no implica descarga. |
| Composición COBOL | Built::cobol_declaration e into_cobol_scope usan el dueño Runtime vivo; ReviewedEmbedding/Bound::finish realiza close; cob_is_initialized devuelve0 al terminar. Segundo factory consume-once falla sin recrear runtime. |

Ambos ensayos nativos **PASS**. C/RPG comparten una traza con dos consultas, COMMIT,
BEGIN y ROLLBACK. COBOL registra una consulta, COMMIT, BEGIN y ROLLBACK. Los jobs
inciertos conservan exactamente una consulta y ninguna compensación/reconexión.
No se promete atomicidad distribuida ni reversión de contadores nativos después
de un error; la garantía de salidas staged es distinta de deshacer efectos previos.

La primera ejecución tuvo un FAIL en una aserción del ensayo C/RPG antes de sus
entradas nativas: suponía que check_pin verificaba admisión. El código existente
valida allí identidad/capacidades, y start/resolve verifica epochs administrativos.
Se corrigió sólo el ensayo para comprobar cada contrato por separado; ambos casos
volvieron a ejecutarse y pasaron. COBOL había pasado también en esa primera tanda.
No se cambió la política ni se presentó una comprobación de metadata como prueba
de ejecución instalada.

## Revisión y admisión no son equivalentes

Los testigos nativos se emitieron explícitamente en el host del ensayo después de
revisar las fuentes propias, los productores, contratos, lifecycle y dependencias
existentes. Los receipts fijan el build exacto, no acreditan procedencia por sí solos.
La composición C/RPG conserva los mismos testigos originales en el factory.

Para COBOL se verificó el cierre real de12 módulos residentes, incluido libcob4.2.0,
sus ops enlazadas y el lifecycle exclusivo del hilo. El Runtime no fue adoptado
ni fingido; se inicializó explícitamente, sobrevivió a las entradas y se cerró
después de disponer estados/cerrar imágenes y componer el scope productivo.
Esto no certifica seguridad de memoria general de C ni compatibilidad ABI IBM.

Host::Admission es el API confiable ya existente de registro vivo en proceso;
no equivale al comando administrativo instalado. El catálogo privado prueba
por separado epochs0→1 de admit y1→2 de revoke con autoridades existentes.
check_pin sigue validando metadata tras revoke; eso es su contrato, no una
autorización de ejecución. No se probó el despacho instalado que aplica resolve.

Persiste el aviso del libcob existente: `compiled against libxml 212 using older
209`. No se invoca XML en este subconjunto ni se modifica una biblioteca del host;
XML queda **NOT_RUN/no calificado**, no silenciado ni declarado compatible. Los
paths/digests de dependencias y receipts de imágenes constan en evidencia local.

## Reproducción y cierre del alcance

```sh
cargo test -p l400 --lib --offline --locked --features native-service-resource-cobol-image-tests own_services::preliminary::tests::native:: -- --test-threads=1
```

Usar el ambiente GNU existente documentado en D07EV: RUSTC y COBC explícitos,
frontend rlib seleccionado por evento compiler-artifact de Cargo y digest,
sysroot/config/include/libcob existentes y target/TMPDIR privados. No descargar
herramientas ni elegir un frontend por glob. Fuera de la feature estos ensayos no
exigen toolchains nativos opcionales.

El candidato queda **calificado en aislamiento GNUx86-64 para este subconjunto**.
No queda un defecto reproducido de este circuito ni desarrollo nuevo abierto en
esta tanda. Antes de instalación restan estas etapas concretas, fuera del ensayo:

1. Provisión/embedding y bootstrap de destino: fuentes/builds propios revisados
   para el target real, namespace/OBJID/dependencias de ese destino, integración
   del factory/scope en el host confiable y admisión administrativa explícita.
   No copiar pins del catálogo de prueba ni usar las recetas sintéticas históricas
   D07EU como si fueran un set admitido. No se entregó/activó un binario instalado.
2. Db2: cliente/SDK exacto con hash y LI/LA/notices revisados, compatibilidad
   plataforma/API y driver real aún pendientes. El driver sintético no reemplaza
   el objetivo Db2 ni acredita un motor real.
3. Calificación de la plataforma y conjunto de dependencias de destino:
   GNUx86-64 no acredita Alpine/musl/ARM64, protección full o XML. Revisión de
   artefactos y obligaciones unsafe propias de ese host no se transfieren por hash.
4. Instalación/aceptación real separada: admisión/despacho JobSession/Worker/CALL,
   autenticación/interacción, SQL/PF-LF/locks, persistencia y reinicio/ISO. F09 sigue
   detenido; este ensayo no autoriza ni reconstruye esa operación.

No se amplía a SLS/TIMI ni a TN5250/Code for IBM i diferidos. El cierre no dispara
otra implementación, instalación, merge, tag, release, deploy o Actions.
