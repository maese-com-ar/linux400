# D07DJ — exports, firmas y binder estático local

Actualización D07DN: [consumidor RPG local DCL-PR](D07DN-rpg-service-client.md) implementado para el subconjunto escalar. Las referencias históricas a imports ausentes no incluyen ese nuevo perfil; drivers/comandos/loader siguen pendientes.

Actualización D07DM: [productor de procedimientos RPG local y consumidor C](D07DM-rpg-service-adapter.md) implementados; las menciones históricas a RPG pendiente no incluyen ese nuevo subconjunto. Imports DCL-PR, modos/comandos SRVPGM y loader siguen ausentes.

Actualización posterior: [D07DK](D07DK-c-service-adapter.md) implementa el adaptador
C de productor/consumidor sobre este núcleo. Las menciones siguientes a C ausente
describen el corte D07DJ; COBOL/RPG de servicio y loader operacional siguen pendientes.

24/10/2026, R08/R09/F07. Continúa el núcleo residente [D07DI](D07DI-service-residence-a3-e2.md)
según el encargo de cerrar exports/firmas, binding y asociación de artefactos bajo
fixtures. Conserva el diseño **A3 + E2 aprobado**. No amplía a ABI IBM/ILE,
Worker/CALL instalado, carga dinámica, credenciales o seguridad del host.

## Flujo implementado

`service::activation::binder` implementa este circuito real en proceso:

```text
registros enlazados fijos -> artefacto de datos catalogado y autorizado
-> descriptor de importación completo -> binding de servicio por job/imagen
-> resolución de export explícito -> argumentos formales propios
-> procedimiento nativo -> validación conjunta de outputs/retorno
-> chequeo A3 final -> una respuesta aceptada -> decode tipado del consumidor
```

`Binder<S>` es dueño del Manager residente. Sólo admite 1–8 registros provistos por
el host confiable antes de abrir jobs (payload combinado máximo 64 MiB). No busca
bibliotecas, variables de entorno, símbolos globales o providers alternativos.
Los registros son inmutables; versiones explícitas de un mismo provider pueden
coexistir. Dos registros idénticos de descriptor/payload se rechazan por ambiguos.
La construcción del estado sigue siendo una sola por job/imagen; resolver varios
exports o volver a hacer bind no reconstruye ni borra el estado.

Los handles de job/servicio/procedimiento no son credenciales ni serializables.
No se crea un Session ni canal nuevo: Owner sigue viniendo del Session/peer real
en el núcleo confiable, con NSS y namespace fijados por D07DI.

## Descriptor y firma completa

El descriptor versión1 declara:

- Familia exacta `l400-service-text-static-v1`, provider y productor/build explícitos.
- OS, arquitectura, endian, ancho de puntero y entorno GNU/musl/otro del target de
  compilación. Deben coincidir con este binario y con el registro, sin fallback.
- Exports ordenados: nombre lógico, etiqueta del símbolo nativo registrado,
  versión de contrato semántico no cero, parámetros formales ordenados y retorno
  explícito (tipo o void). El único contexto admitido ahora es `none`.
- Cada parámetro tiene nombre, modo y dimensiones exactas. El índice es su ID
  formal; no se infiere del orden alfabético de globales de otro programa.

La firma canónica es la estructura JSON completa serializada en orden fijo con
prefijo `L400SERVICE1|` o `L400EXPORT1|`. La comparación del binder es estructural
completa; no se acepta por hash, prefijo, nombre o aridad. Cambiar nombre/orden/
modo/dimensiones/retorno/contexto/símbolo/versión/productor/target cambia el contrato.
Un productor debe declarar la versión semántica correcta; la metadata no prueba
que el cuerpo respete su promesa semántica.

Schema estricto: desconocidos, claves duplicadas, tipos/modos/contextos no
soportados, nombres o símbolos inválidos y duplicados se rechazan. Máximo32exports,
16parámetros/export, 16384bytes lógicos entre parámetros y retorno. Firma/header
acotados a32KiB. La etiqueta de símbolo se valida como identificador C mediante el
validador existente; **resuelve una tabla explícita de funciones ya enlazadas**,
no inspecciona ELF, hace dlsym ni demuestra el nombre real de un símbolo de linker.

## Tipos y modos del subconjunto

| Tipo | Texto canónico admitido |
| --- | --- |
| CHAR(n), 1–4096 | Exactamente n bytes ASCII imprimibles, padding explícito, sin NUL/truncamiento |
| Decimal(p,s), p1–31 y s0–p | `l400_prtf::DecimalType`, con precisión/escala y aritmética exactas; sin redondeo/double |
| IND | `*ON` o `*OFF` |
| INT16 | Texto firmado canónico, -32768 a32767, sin plus/ceros iniciales/menos cero |

VALUE aporta entrada inmutable. COPY_OUT empieza ausente y requiere escritura.
COPY_IN_OUT recibe una copia y entrega otra. Argumentos y respuesta son propios;
no hay retención de préstamos del caller. Son **copy-back, no referencias vivas**:
REF/CONST_REF, alias observables, punteros, NULL SQL, arrays, layouts C/COBOL o
retornos agregados no se aceptan ni se presentan como implementados.

El proveedor recibe `&mut S` y `Arguments` seguros; los setters rechazan VALUE,
índices y valores inválidos. Tras retornar se exige cada salida, su orden/tipo y
la presencia/tipo del retorno. Se construye un único Reply acotado en el buffer
del caller. Decoder estricto vuelve a comprobar ese layout; no autentica bytes
aportados por el usuario ni sustituye el chequeo de invocación.

La API de funciones enlazadas de este bloque es **Rust del mismo build**, no una
ABI Rust estable ni el header C multilenguaje general. Los scalars son el perfil
de datos local; los adaptadores C/COBOL/RPG de parámetros formales de servicio aún
son desarrollo. No se rebautiza el main/global API RPG como export de servicio.

## Artefacto y asociación, sin loader de código

El objeto sintético *SRVPGM contiene:

```text
12 bytes "L400SERVICE1" | u32 little-endian header_len
| JSON estricto {descriptor, payload_sha256} | payload no vacío
```

Lectura limitada a MAX_NATIVE_MODULE (16MiB), header≤32KiB y payload acotado.
La integridad se recalcula. Después se exige el descriptor esperado completo y
**los bytes completos del payload registrado**, no sólo el digest. Se vuelve a
comparar la imagen capturada al construir la instancia; la versión del binding
ha de ser la observada. Lecturas/autorización, identidad y sustitución siguen el
snapshot nofollow y el rechazo de aliases/setid de D07DI.

`Registry` asocia descriptor/payload a factories y entrypoints ya enlazados. Esa
asociación es una afirmación explícita del productor/host confiable, no atestación
criptográfica de un function pointer. El fixture incluye y compila el mismo
archivo de fuente nativa que conserva como payload; no ejecuta los bytes del
catálogo. Cargar aquí significa **decodificar/verificar datos de un artefacto y
resolver el proveedor estático registrado**. ELF, autoload y carga dinámica se
rechazan; no se usan dlopen, rutas de ejecutables ni otra vía de ejecución instalada.

Una reserialización o cambio de bytes produce otra identidad de imagen aunque
mantenga la firma. Binding/versiones son explícitos, sin hot reload/migración.
Una versión observada como sustituida queda en drenaje; restaurar bytes viejos
no revive su ticket. Estado de versiones distintas se conserva separadamente
hasta reclamación/cierre explícitos.

## Autoridad, errores y ciclo de vida

Cada llamada pasa por Manager::invoke: owner/registro/versión y autoridades
*USE/Execute vigentes antes del entrypoint y antes de aceptar la respuesta o
entregar un diagnóstico del provider. El binder no caches grants. Una respuesta
con outputs válidos pero retorno inválido tampoco copia nada. Falta de capacidad,
revocación o error conserva intacto el buffer del caller.

**Los efectos previos del proveedor permanecen.** El chequeo no interrumpe código,
deshace SQL/archivos/globals o revierte una respuesta ya aceptada. No es un sandbox
de código arbitrario ni enforcement de memoria física. Un proveedor sigue siendo
responsable de su estado/recursos y del trabajo que realiza.

Concurrencia/reentrada Busy, drenaje, reclamación individual y cierre conjunto son
los de D07DI. `reclaim`/`close` entregan S sólo al host confiable para disposición
explícita; no invocan el servicio, RPC, historial, commits/rollback o cierre de una
conexión SQL. Los errores son locales, sin CPF inferidos o cambios del estado FFI.

## Consumidor y evidencia

`binder/native_counter.rs` es un proveedor **nativo Rust compilado**, no AST,
programa global RPG ni mock de respuestas. POST toma importe VALUE, nota
COPY_IN_OUT y recibo COPY_OUT; devuelve el total decimal exacto. READ es un segundo
procedimiento sin parámetros que observa el mismo estado residente.

El consumidor liga ambos por firmas formales completas. POST(0.01, "first   ")
entrega nota "FIRST   ", recibo1 y total9007199254740992.04; READ observa ese total.
Otro POST produce recibo2; otro job vuelve a recibo1. Dos registros/versiones
explícitas del mismo provider mantienen estados separados y rechazan el contrato
antiguo. Todo se ejecuta por los entrypoints registrados y el Manager real.

Fixtures de catálogo/NSS/autoridad bajo raíces privadas reutilizan los de D07DI;
no Session/Worker/CALL instalado, dispatcher o código F09. Las pruebas controladas
revocan sólo metadata lógica de esos objetos: suprimen respuesta y diagnóstico
finales, conservan el incremento y permiten limpieza explícita. Sin cambios de
cuentas, permisos/host o accesos nuevos.

Calificación focalizada y comandos exactos en el recibo Cloud. PASS: **11 pruebas nuevas del
binder y regresión de las20 de residencia (31 en total)**; Clippy estricto de la biblioteca,
compilación TUI, formato y diff. No se cuentan resultados históricos ajenos.
No aceptación instalada/ISO/full/ARM64/musl ni interoperabilidad C/COBOL/RPG general.

```sh
cargo test --offline --locked -p l400 --lib service::activation:: -- --test-threads=1
cargo clippy --offline --locked -p l400 --lib -- -D warnings
cargo check --offline --locked -p os400-tui --bin os400-tui
```

## Desarrollo que todavía falta

El binder estático y el circuito formal quedan implementados para este perfil.
Quedan productores de exports y adaptadores C/COBOL/RPG de servicio, reglas de
referencia viva/contextos SQL u otros, provisión y validación de artefactos nativos
aceptados por target, comandos CRTSRVPGM/directorios de enlace y loader operacional.
No se presenta metadata y enlace de function pointers Rust como esas capacidades.

Lifecycle/dispatch instalado sigue en la frontera F09/Worker-CALL excluida; no se
crea un dispatcher equivalente. Db2/SDK, pools físicos, DDS condicionado sin sus
fuentes completas y aceptación real mantienen sus bloqueos independientes.
A3/E2 sigue aprobado e implementado en proceso. SLS/TIMI fuera; TN5250 y Code for
IBM i futuros; no merge/tags/Actions/PR edits/instalación por este incremento.
