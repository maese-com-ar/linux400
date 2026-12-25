# D07DI — residencia de servicios A3 + E2 en proceso

24/10/2026, R08/R09/F07. Andrés aprobó a las 13:42:30 UTC el diseño presentado:
permisos en cada entrada y antes de devolver resultados, estado privado por
job/versión, sin deshacer efectos anteriores. La aprobación cubre desarrollo y
fixtures, no credenciales, acceso real, seguridad del host o ejecución instalada.

`service::activation` implementa ese núcleo mediante una API Rust tipada, un
registro residente, snapshots del catálogo y consumidor real. No añade un loader,
CRTSRVPGM, exports/firmas formales multilenguaje, activation groups IBM o una ruta
alternativa de Worker/CALL. Es una capacidad funcional parcial, no ABI/ILE general.

## Owner y autoridad existentes

`Owner::from_authenticated_parts` recibe root, SessionId y peer/identidad del
Session autenticado **ya existente**. Es una API de núcleo confiable, no login ni
credencial: no debe exponerse como campos de un request. No implementa Serde/FFI,
descubre endpoints o identidad por env, abre sesiones o concede grants. El host
debe proporcionarle los datos del peer real; comprobar NSS no autentica un peer
declarado por código arbitrario.

El owner fija raíz/namespace (dev/inode), job, UID/GID, perfil y grupos del
contexto. En open/bind y cada snapshot se consulta `account_identity`, rechazando
cambios de UID/perfil/grupos sin adoptar una identidad nueva. Handles débiles
privados no son tokens de autoridad ni permiten seleccionar otro job/registry.

El snapshot exige referencia LIB/SRVPGM explícita/canónica, no QTEMP. Reutiliza
`auth::check_authority_for_identity` con *USE para biblioteca/objeto y
`service::authority::permits(Execute)`, incluidos sus rechazos de metadata no
soportada. No redefine las autoridades. Comprueba biblioteca *LIB y objeto
*SRVPGM regular/single-link/no-setid, opens nofollow, ID acotado y lectura estable
del mismo objeto/biblioteca/root. Imagen limitada a MAX_NATIVE_MODULE (16 MiB).

`Version` fija referencia, ID y SHA256 de la imagen, sin incluir grants en una
firma de código. No es una firma de procedimiento, garantía de ABI o atestación
del proveedor. No se ejecutan los bytes del archivo. El proveedor se suministra
explícitamente por el host confiable; cargar/verificar artefactos nativos es
otra integración todavía ausente. El catálogo de los fixtures usa carriers
*SRVPGM sintéticos, no programas publicados o certificados por el toolchain.

## Residencia y binding

`Manager<S>` conserva estados S en memoria, hasta 128 jobs y 8 versiones por job,
con límites configurados explícitamente dentro de esos máximos. No hay eviction,
snapshot, journal, persistencia a disco o recuperación de activaciones. Los
providers siguen siendo responsables del tamaño/trabajo de su estado; un límite
de instancias no es enforcement de memoria física/cgroups.

`open(owner)` reutiliza el mismo job registrado y sólo el mismo owner; no reinicia
estado al obtener otro handle. `bind` verifica la imagen y mantiene una instancia
por job/versión. La construcción ocupa la instancia antes de llamar a factory:
otra construcción concurrente obtiene Busy y no inicia un duplicado. Un factory
fallido deja la instancia Failed; no se repite hasta reclamación explícita.
Después del factory vuelve a validar autoridad/imagen y cierre antes de entregar
el handle o un diagnóstico propio del proveedor. Una revocación conserva el
estado construido (o Failed), sin repetir el factory al restaurar los derechos.

Jobs distintos no comparten estado aunque tengan el mismo UID y servicio.
Versiones distintas conservan instancias distintas, sin migración/adopción. Tras
detectar reemplazo en una invocación se marca la instancia anterior en drenaje:
ni restaurar bytes idénticos revive el handle. Requiere reclamar y volver a
ligar explícitamente. Una revocación de derechos sin cambiar imagen impide
ejecutar/devolver datos, pero no borra ni reinicia el estado residente.

## Invocación A3 y copy-out

`invoke(owner, job, binding, output, call)`:

1. Comprueba ownership/registro y obtiene la instancia exacta. Intenta exclusión
   mutua de esa instancia: Busy ante contención/reentrada, sin espera o replay.
2. Revalida NSS, namespace, biblioteca/servicio y versión antes de entrar al
   provider. Una denegación no ejecuta el callback.
3. Presta `&mut S` únicamente durante el callback. El resultado es Vec de bytes
   propio, separado del buffer prestado por el caller.
4. Después de todo retorno normal del callback, incluido error, vuelve a
   verificar autoridad/versión y que no se haya iniciado cierre. Sólo después
   devuelve un diagnóstico del provider, comprueba capacidad (máximo 65536 bytes)
   o copia todos los bytes y devuelve su longitud. Los bytes posteriores quedan
   intactos; el texto del error no constituye una salida alternativa sin A3.

Ante error no cambia ningún byte de salida ni devuelve una longitud exitosa.
**El estado/efectos ya producidos por el provider no se revierten.** Esto incluye
revocación o sustitución durante la llamada, salida demasiado grande y error
del provider después de mutar estado. No se interrumpe código nativo ni se
promete rollback global/SQL/PF/LF/spool. El chequeo final observa una frontera,
no vigilancia continua: no evita un cambio posterior a esa comprobación.

No se mantienen locks de registro o catálogo durante código ajeno. La instancia
sí permanece prestada exclusivamente durante ejecución y aceptación de salida.
Otro job/instancia puede invocarse mientras tanto. No hay fairness, cola de
espera, suspensión forzada o reentrada mutable simultánea.

Error distingue Invalid/Io/Denied/OwnerChanged/VersionChanged/Busy/Closing/Closed/
Capacity/Unavailable/Provider. No escribe CPF global/FFI ni fabrica equivalencias
IBM. Un mutex inutilizable se rechaza; no se cura, reinicia o recupera de forma
automática. No se ensaya panic/crash/recovery para calificar el componente.

## Cierre y reclamación explícitos

`reclaim(owner, job, version)` inicia drenaje de una instancia; `close(owner, job)`
lo inicia para todo el job. Desde ese punto no se admiten llamadas/bindings nuevos
en el ámbito que se cierra. Si una llamada o construcción está activa, devuelve
Busy sin interrumpirla; se rechaza el copy-out si se observa Closing antes de
su punto final de aceptación. Un cierre posterior a ese punto no deshace una
entrega ya aceptada.

Close obtiene primero todas las exclusiones necesarias. Si alguna está ocupada,
no retira ningún estado, incluso si ya pudo bloquear otros. Cuando todos están
libres, retira las instancias y libera la capacidad del job de forma conjunta.
Repetir un cierre ya completado devuelve Closed; no ejecuta otro cleanup.
Un nuevo open explícito produce otro registro, sin revivir handles antiguos.

La devolución de S/Vec<S> transfiere esos estados al **host confiable** para su
disposición explícita, nunca al programa por el canal de copy-out. No llama un
destructor remoto, commit/rollback/CLOSE SQL, finish_program, RPC o historial.
La liberación de recursos externos del provider no se presenta como completada
por retirar su residencia. Drop de un binding no libera la instancia. Destruir
el Manager es destrucción Rust del host, no un cierre operacional certificado.

Cleanup exige el owner registrado, pero no autoridad Execute vigente del objeto:
debe poder liberarse un estado después de revocarlo. No ejecuta código del
servicio ni entrega sus datos al usuario para hacerlo. El enlace de este cierre
con el lifecycle real del Session permanece sin activar por la exclusión F09.

## Consumidor y fixtures

`activation/counter.rpgle` declara COUNT, TOTAL y DELTA. El proveedor nativo de
`counter_native.inc` es salida exacta de `rpg-rust`, comprobada por el frontend.
Se compila en el binario ordinario de pruebas: ejecuta control de flujo y tipos
nativos, sin interpretar AST en esa llamada. No es un ELF *PGM/main instalado.

La instancia conserva el NativeProgram y los valores globales gestionados;
cada ejecución usa locales frescos y vuelve a incorporar esos valores al estado
residente. La primera llamada devuelve `1|9007199254740992.04`, la segunda
`2|9007199254740992.05`; otro job vuelve a `1|9007199254740992.04`. Es estado E2
real en el manager y aritmética nativa exacta, sin mock del resultado.
La variante de imagen con COUNT+=10 se ejecuta con el intérprete real como
segundo provider explícito; no se atribuye a ese caso calificación nativa.

El fixture utiliza Session::create, NSS y evaluadores de autoridad reales bajo
root privado, sin serve_connection/execute_request, historial o recover. Cambia
sólo metadatos lógicos de los objetos sintéticos para probar revocación; no
modifica cuentas, grupos, permisos o seguridad del host. Dos jobs son sesiones
distintas del mismo peer, no una certificación multiUID/kernel.

| Circuito | Evidencia focalizada |
| --- | --- |
| Construcción/residencia | Un factory por versión; segundo bind conserva COUNT; error no reconstruye implícitamente; concurrencia y cierre durante factory |
| A3 | Revocar biblioteca/objeto impide la entrada; revocar tras incremento rechaza todos los bytes y el siguiente acceso autorizado observa COUNT3 |
| E2/versión | Jobs aislados, nuevas versiones frescas, ID/bytes distintos rechazados, rollback idéntico no revive handle observado como sustituido |
| Concurrencia | Hilos reales con canales acotados; segunda llamada Busy; otro job funciona; reentrada a la misma instancia rechazada |
| Cierre | Drenaje durante llamada, copy-out suprimido, reclamación individual y multiinstancia sin retiro parcial, capacidad liberada y handles antiguos inválidos |
| Límites/error | Alias de archivo/links y referencias no admitidas no llegan al factory; salida/capacidad/error del provider sin copy-out ni reversión de estado |

PASS focalizado: **20 pruebas nuevas**, Clippy estricto de la biblioteca,
`cargo check -p os400-tui --bin os400-tui`, formato de Rust cambiado y diff.
No se suman pruebas históricas de otros componentes. El consumidor nativo es GNU
sobre el target actual; no certifica musl/Alpine ni ARM64.

La primera compilación detectó dos errores de tipos del código/fixture; se
corrigieron antes de ejecutar las pruebas. La calificación final y comandos se
conservan en el recibo Cloud, diferenciados de los resultados preliminares.
Una regresión FAIL antes del arreglo reprodujo además el retorno de un error
del provider después de revocar derechos. La corrección comprueba A3 antes de
devolver diagnósticos tanto de invocación como de construcción; los fixtures
verifican conservación de estado y ausencia de reconstrucción automática.

Reproducir el provider sin ejecutarlo como programa instalado:

```sh
cargo run --offline --locked --manifest-path rpg_frontend/Cargo.toml --bin rpg-rust -- \
  < libl400/src/service/activation/counter.rpgle > /tmp/counter_native.inc
cargo test --offline --locked -p l400 --lib service::activation::tests:: -- --test-threads=1
```

## Frontera de este incremento

No exposición del Owner/Manager por wire/FFI, provisión de peer/canal, loader de
artefactos, binder de exports/firmas, ABI por referencia general, persistencia de
activaciones o cierre instalado. No se cargan C/GnuCOBOL arbitrarios ni se promete
reiniciar sus globals/static ocultos. La asociación provider/imagen es contrato
del host confiable; el digest no certifica por sí solo qué código ejecuta un
factory. Completar artefactos/firmas y adaptadores sigue siendo desarrollo.

F09/Worker-CALL instalados siguen excluidos y sus cinco archivos intactos, sin
ruta equivalente. Db2/pools físicos/servicios/host/credenciales no tocados. Sin
aceptación instalada/ISO/full/ARM64/Alpine o compatibilidad ABI IBM. Code for IBM i
y TN5250 futuros; SLS/TIMI fuera. La aprobación A3/E2 no amplía esas fronteras.
