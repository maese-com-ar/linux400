# D07EH — imagen C ABI3 y preflight puro del loader

La frontera NOT_RUN que figura aquí corresponde al cierre D07EH. El ensayo
aislado posterior y su implementación están separados en [D07EI](D07EI-resource-c-loader.md);
no levantan las exclusiones del runtime instalado ni F09.

## Frontera y brecha concreta

D07EG produce un ET_REL. Faltaba construir una imagen nativa que mantuviera el
contrato completo del paquete y verificarla antes de una futura carga. Este
incremento enlaza esa imagen y cierra la validación/traslado de sus datos.

Se permiten compilador/enlazador existentes, buffers y archivos privados de
fixture y análisis de bytes. No se invocan `dlopen`, `dlsym`, entradas, init/dispose,
Session, Worker/CALL instalados, espera humana, F09/historial/recuperación ni rutas
equivalentes. No se conecta un dispatcher alternativo, catálogo o servicio.
El loader **ejecutor** y su integración quedan ausentes; el preflight no se
presenta como carga o aceptación instalada.

## Construcción y contrato

`compiler::service::resources::native_image::Manifest` fija image_version1,
ABI `l400-c-resource-image-v1`, la Config completa D07EG, hash del paquete y del
módulo. Conserva descriptor3/perfil2, requisitos SQL/DSPF, referencias/OBJID/hash,
firmas, target y plan de estado. Los manifiestos ABI2 no son convertidos ni
reinterpretados. Sólo C está soportado por este productor, no COBOL/RPG.

`build` primero decodifica el paquete y exige directorio nuevo, real, canónico,
propio y vacío. Genera un shim ABI3 distinto con nombres
`l400_image_resources_export_N`: recibe el prefijo de estado ya acordado,
verifica tamaño y punteros necesarios del host/call ABI3 y delega al export
propio. No adapta hosts ABI2 ni fabrica una conexión SQL o recurso de pantalla.
El futuro host seguirá siendo responsable de buffers accesibles/alineados,
procedencia del código, estado privado por job/versión, A3/E2 y presupuesto.

Los bindings existentes usan `memcmp` para comparar firmas. La imagen aporta
una implementación propia y finita de comparación de bytes, oculta por el mapa
de exports: no se agrega dependencia libc, estado global ni inicializadores.
En este cierre ese helper y el shim se compilan/enlazan; **no se ejecutan**.
El linker exige símbolos definidos y ausencia de dependencias externas.

Se incrusta el manifiesto canónico completo en `.l400.service` y se reutiliza
el inspector ELF freestanding existente, sin ampliar su lista de admisión.
Comprueba ELF64 LE ET_DYN del target, metadatos exactos, exports fuertes exactos
y segmentos; rechaza NEEDED, rutas, intérprete, init/fini, TLS, stack ejecutable,
segmentos escribibles/ejecutables y relocaciones que el perfil no admite.
No es verificación ELF/ABI general ni prueba de seguridad del C.

`Receipt` fija el manifiesto y hash de imagen; `Bundle` usa framing separado
`L400CRIMAGE1`, paquete original, recibo canónico e imagen, máximo16MiB.
El decoder vuelve a asociar paquete↔manifiesto↔imagen, además de límites/hashes
y perfil ELF. Alterar un hash para acompañar bytes incompatibles no evita los
chequeos estructurales. No hay payload de registro ni método de ejecución.

## Consumidor real de validación

`service::activation::binder::image::resources::Admission::check` consume el
Bundle, una Config esperada y un Receipt fijado por el caller. Compara todos
los contratos y el hash final, y vuelve a inspeccionar ELF. Así rechaza cambios
de imagen/pins/recursos/estado aunque el contenedor sea internamente coherente.
No resuelve los recursos referenciados ni valida la procedencia del recibo.
El objeto resultante no contiene direcciones nativas, credenciales o token de
aprobación; no ofrece open/registry/call. Un hash sigue sin autenticar código.

La CLI añade dos operaciones de datos:

```sh
srv400c resources build-image --input own.pkg --config resource.json --output own.image
srv400c resources inspect-image --input own.image --config resource.json
```

`build-image` exige Config esperada antes de compilar/enlazar. `inspect-image`
también exige Config y funciona sin compilador en PATH. La inspección declara
resources_resolved, provenance_verified, image_loaded, callbacks_executed y
runtime_activated=false; no afirma aprobación nativa. Reutiliza la misma escritura
de destino nuevo0600, sync y hard-link sin reemplazo del productor de paquetes.
Un fallo anterior al link final no deja destino parcial; un fallo posterior
informa que se preserve e inspeccione el archivo. No xattrs/registro/instalación.

## Evidencia y límite de aceptación

Los fixtures generan fuente C propia revisada, compilan paquete, enlazan imagen
y ejecutan su decoder/preflight; no ejecutan la imagen. Cubren roundtrip,
contratos esperados y recibos distintos, metadata/símbolos/ELF alterados incluso
con hash recalculado, framing/canonicalidad, dependencias/constructores rechazados,
directorios no nuevos, CLI real y conservación de outputs/links. Los fallos
negativos de linker son resultados esperados, no ejecución de inicializadores.
Los números y gates finales están en resume/PROJECT y el recibo local del cierre.

**NOT_RUN:** carga nativa, asociación de callbacks, creación/disposición de estado
y llamadas desde imagen, incluso con recursos sintéticos. Falta implementar y
autorizar específicamente ese ensayo aislado; el preflight no lo sustituye.
El bloque mínimo propuesto para revisión es mapear exclusivamente esta imagen
propia/revisada, obtener sus símbolos, comprobar lifecycle ABI3 y A3/E2 contra
Session/Exchange de fixtures finitos, sin JobSession/Worker/CALL instalados,
F09/historial, catálogo, nuevas conexiones ni espera humana. Ejecutaría C con
privilegios del proceso Cloud, sin sandbox ni promesa de revertir efectos.

Comando de gate **propuesto y aún no implementado**, no ejecutado:

```sh
cargo test --offline --locked -p l400 --lib \
  --features native-service-resource-image-tests \
  service::activation::binder::image::resources::execution_tests -- --test-threads=1
```

Su aprobación no se presume ni levanta la exclusión instalada/F09. Si el diseño
de ese futuro ensayo se solapara con una operación denegada, debe detenerse allí.
Db2 queda separado con hash/términos pendientes, sin consultar las rutas fallidas
ni sustituir plataforma/motor. ISO/full/ARM64/musl/XML no quedan calificados;
formato global sigue no aprobado. SLS/TIMI excluidos, TN5250/Code for IBM i futuros.

Calificación final:28 pruebas distintas/13 nuevas (7 imagen/admisión,5 regresión
de paquete,3 CLI Rust y13 CLI Python), Clippy estricto, formato focalizado y
compilación TUI PASS. El generador de datos se ejecutó aparte y no se cuenta
como prueba. El primer intento no compiló por campo erróneo de un fixture;
se corrigió antes de correr la matriz. Formato global no aprobado permanece
sin cambios. Ninguna imagen/callback se ejecutó ni se revalidó ISO/ARM64/musl.
