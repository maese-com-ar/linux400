# D07DK — adaptador C de servicios con productor y consumidor reales

Actualización D07DN: [consumidor RPG local DCL-PR](D07DN-rpg-service-client.md) implementado para el subconjunto escalar. Las referencias históricas a imports ausentes no incluyen ese nuevo perfil; drivers/comandos/loader siguen pendientes.

Actualización D07DM: [productor de procedimientos RPG local y consumidor C](D07DM-rpg-service-adapter.md) implementados; las menciones históricas a RPG pendiente no incluyen ese nuevo subconjunto. Imports DCL-PR, modos/comandos SRVPGM y loader siguen ausentes.

Actualización posterior: [D07DL](D07DL-cobol-service-adapter.md) cierra el perfil de
procedimientos COBOL nativos, copybooks/shims y lifecycle explícito libcob. Las
menciones siguientes a COBOL ausente describen D07DK; RPG/loader/comandos siguen pendientes.

24/10/2026, R08/R09/F07. Continúa [D07DJ](D07DJ-static-service-binder.md) y el diseño
A3/E2 aprobado. Este bloque cierra **C**: un proveedor C enlazado y un consumidor
C ejecutan llamadas formales a través del binder residente. COBOL/RPG no reciben
wrappers vacíos ni se declaran implementados por compartir el header.

## Contrato y recorrido

[`l400_service_v1.h`](../../libl400/include/l400_service_v1.h) define estructuras
`repr(C)` equivalentes en `service::activation::binder::c`: Input/Output con ID
formal, spans y longitudes; Call con versión1, firma completa, entradas, salidas y
retorno opcional. Los índices siguen los parámetros del export; el retorno usa
UINT32_MAX. No son IDs de globales de un programa RPG.

`Export::c_header(prefix)` genera firma L400EXPORT1 íntegra, aridad/presencia de
retorno, constructor de llamada del consumidor y declaración del entrypoint del
productor. El prefijo/símbolo y el export se validan con los contratos existentes.
El header no busca símbolos, crea contexto o decide autoridad.

El host registra explícitamente funciones C ya enlazadas mediante
`unsafe c::registry`. Su tabla debe coincidir con todos los exports del descriptor.
La factory construye S privado para E2; una tabla inmutable compartida liga cada
firma completa al callback C. Registry ahora admite una factory capturada
Send+Sync, necesaria para conservar esa tabla sin globals ni búsqueda implícita.
No hay un singleton de estado por provider.

El recorrido real es:

```text
headers del export -> compilación C local -> registro estático y artefacto asociado
-> catálogo/Owner existente -> bind/resolve completos de D07DJ
-> Host C prestado -> validación/snapshot de argumentos del consumidor
-> binder/Manager A3 -> callback C sobre S residente y spans propios
-> validación de descriptores/textos nativos -> Reply tipado
-> preparación conjunta de salidas del consumidor -> guard final A3 -> copy-out C
```

`with_host` presta un Host/contexto opaco dentro de una única llamada del host.
La identidad/namespace/job/binding provienen de Owner y del Session/peer ya
existentes en el núcleo. C no recibe campos para crear identidad, root, grants,
credenciales o una sesión. El puntero de contexto no es credencial serializable,
no cruza procesos y no puede retenerse o invocarse fuera de su préstamo.

## Representación y ownership

El subconjunto es el mismo de D07DJ: CHAR ASCII con padding exacto; DECIMAL(p,s)
canónico exacto mediante DecimalType; INT16 canónico; IND `*ON`/`*OFF`. Todo es texto
sin NUL/truncamiento, con longitudes explícitas. Modos VALUE, COPY_OUT y COPY_IN_OUT;
copy-back no es REF/CONST_REF ni alias vivo.

Antes de entrar al binder se exige firma completa, ABI, aridad/orden formal,
valores canónicos y descriptores del caller. Las entradas se copian; pueden
compartir datos con una salida. Call/Host/contexto/firma/descriptores son disjuntos
de esos spans; los rangos escritos de todas las salidas y retorno son disjuntos.
Máximo16argumentos y capacidad≤65536, además de los límites de tipos/descriptor.

El adaptador del proveedor crea sus propios buffers y pasa un préstamo temporal
al callback C. Estado S debe tener el layout que ese proveedor entiende y puede
moverse entre llamadas; no se retienen direcciones. Después comprueba IDs, punteros,
capacidades y longitudes originales **sin seguir punteros modificados por C**.
Comprueba los scalars, cada salida obligatoria y el retorno antes de aceptarlos.
Un status nativo distinto de cero se propaga como error local de proveedor; no
se interpreta como CPF ni commit/rollback.

Son precondiciones unsafe la accesibilidad/alineación/propiedad reales de los
spans, layout de S, ausencia de escrituras fuera de sus límites, retención de
punteros o unwind a través de C. El header publica esos límites. No se pretende
validar cualquier dirección arbitraria ni protegerse de C no confiable; tampoco
se ensayan direcciones inaccesibles, señales, aborts o crashes.

## Copy-out y A3 final

Binder/Manager ya comprueban autoridad/versión al entrar y al aceptar Reply.
Decodificarlo y preparar los buffers C es otra etapa: **no se reutiliza ese check
anterior como autorización indefinida de la entrega C**.

`Manager::accept`, interno del núcleo, vuelve a validar owner/registro, instancia,
NSS, catálogo/autoridad, imagen y cierre antes del último copy-out. Mantiene la
exclusión de la residencia durante esa aceptación; no ejecuta o repite el
proveedor. Capacidad/solapamientos se preparan antes de ese guard. Se copian todos
los bytes y luego sus longitudes sólo si todo es aceptable; errores conservan
bytes y longitudes del caller.

Una revocación entre Reply y entrega C rechaza esa entrega, sin interrumpir código
ni borrar el incremento ya hecho por C. El chequeo observa una frontera, no
revocación continua ni reversión de resultados ya aceptados. Otro cierre mientras
se prepara Reply puede invalidar el binding; no revive estado o reproduce la
llamada para terminarla. Reclamación/cierre siguen siendo explícitos y del host.

Status C locales: Argument1, Contract2, Input3, Capacity4, Provider5, Denied6,
State7, Internal8; éxito0. No se exponen textos privados de errores C, CPF global,
RPC, endpoints, contexto SQL o cleanup automático. La frontera FFI evita unwind
Rust hacia C sin reconstruir mutexes/estado; no es recuperación de historial F09
ni se ejecutan ensayos de panic/crash para calificarla.

## Fixture compilado y evidencia

`native-service-c-tests` es una feature **opcional y explícita**. Sólo ella compila
`binder/c/fixture.c` con el compilador C ya existente y cc del proyecto:
C11, Wall/Wextra/Werror. Se liga estáticamente al binario ordinario de unit tests.
El build normal no incorpora ese fixture; no hay dlopen, main instalado,
Worker/CALL, archivo ejecutable del catálogo o instalación de software.

Los tres headers del fixture son salida byte por byte del emisor real, comprobada
por tests. El payload asociado conserva los mismos inputs de fuente/headers
compilados. Esto es una asociación explícita del productor confiable; el hash no
es atestación de código arbitrario ni firma de un artefacto ELF aceptado.

| Flujo ejecutado | Resultado observable |
| --- | --- |
| C consumidor → Host → binder → C POST/READ | POST2 convierte nota a `FIRST   ` y entrega recibo1/total2; POST3 entrega recibo2/total5; READ ve5, sin reconstruir estado |
| E2 entre jobs | El segundo Session del mismo peer repite el flujo desde0; estados distintos terminan total5/count2 |
| Decimal/indicador C | ECHO transporta `9007199254740992.03` íntegro, `*ON`, CHAR3 y longitudes; bytes posteriores intactos, sin double |
| Contrato/entradas | ABI/firma, NULL permitido como caso de rechazo, aridad/IDs/valores no admitidos no llegan al proveedor |
| Salida del caller | Capacidad insuficiente y rangos escritos superpuestos dejan todos los buffers/longitudes intactos; efectos del proveedor permanecen |
| Salida nativa | Metadata modificada, retorno no canónico y status73 se rechazan sin seguir el puntero alterado ni copiar resultados |
| A3/cierre | Revocar después de obtener Reply impide entrega C sin reentrada; otro job o binding cerrado se rechaza |

PASS focalizado: **8pruebas funcionales nuevas (7con C nativo +1contrato/header)** y
**31regresiones** de binder/residencia, total39. El generador explícito de headers
es un paso de preparación, marcado ignored en esa batería; no se suma como test
de producto. El perfil default también se comprueba sin ligar el fixture C.
Clippy estricto de biblioteca, compilación TUI, formato/diff y recuperación de
código se registran por separado en el recibo Cloud.

Los primeros intentos detectaron un nombre Rust que ocultaba Copy y un comentario
C con `/*` interno rechazado por Werror. Se corrigieron; no fueron fallos de cuota
o de ejecución instalada. Se conservan los logs preliminares y finales distintos.

```sh
cargo test --offline --locked -p l400 --lib --features native-service-c-tests \
  service::activation:: -- --test-threads=1
cargo test --offline --locked -p l400 --lib service::activation:: -- --test-threads=1
```

Para regenerar deliberadamente los snapshots de fixture: dar un directorio de
salida privado ya creado en L400_SERVICE_C_HEADER_DIR y ejecutar el test
`service::activation::binder::c::tests::emit_native_fixture_headers_from_real_export_contract`
con `--ignored --exact`. Comparar/copiar los tres headers antes de compilar la
feature. El generador no reescribe automáticamente las fuentes versionadas.

## Desarrollo todavía ausente

- **COBOL:** generador de firmas/estructuras/copybooks de parámetros formales de
  servicio y shim hacia procedimientos GnuCOBOL con estado/contexto prestados;
  lifecycle/libcob calificado. Compartir spans C o el módulo COBSQL existente no
  implementa este enlace de servicio. No se inicializa libcob por inferencia.
- **RPG:** generación de exports de procedimientos y thunks hacia el contrato C
  formal, conservando parámetros/retornos y estado E2. El main/global API nativo
  actual y sus referencias internas no se renombran como ese adaptador ausente.
- Modo de productor *SRVPGM de c400c y registro/empaquetado automáticos todavía
  ausentes: el flujo C calificado usa compilación estática explícita y esta API,
  no un comando instalado o un paquete operacional ya producido.
- Productores/provisión de artefactos nativos aceptados por target, loader
  operacional, CRTSRVPGM/directorios de enlace, referencias vivas/contextos SQL
  ampliados e integración instalada siguen pendientes de desarrollo.

Calificación realizada sólo en GNU/x86_64 con C y Rust ya existentes en este Cloud.
No ABI IBM general, compatibilidad binaria de otros compiladores, ARM64/musl,
multiUID/kernel o aceptación instalada. F09/Worker-CALL/Db2/pools físicos y sus
archivos/fronteras permanecen intactos. Sin nuevos accesos/credenciales/seguridad,
merge/tags/Actions o cambios al host. TN5250 y Code for IBM i siguen futuros;
SLS/TIMI fuera. El siguiente frente permitido puede ser un adaptador de lenguaje,
no más wrappers o refinamientos de este circuito C ya cerrado.
