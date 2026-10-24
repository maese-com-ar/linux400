# D07DH — propuesta finita de ABI local de servicios

24/10/2026, R08/R09/F07/D07. **Propuesta de diseño**, no nueva ABI implementada o
aprobada. Un service program es aquí un objeto con exports invocables, no un
servicio de red. La referencia funcional original incluye módulos, *SRVPGM,
binding, firmas y ciclo de vida; esta propuesta no sustituye ese objetivo por
el enlace de un programa completo ni lo posterga a v2.

No se afirma compatibilidad binaria, de fuente, firmas, punteros o activation
groups de IBM i/ILE/MI/TIMI. No se necesita consultar de nuevo fuentes denegadas
para documentar el contrato **local** ya presente. No se cambia seguridad,
catálogo, loader o contexto instalado mediante esta propuesta.

## Base comprobada en código

| Componente | Lo que existe | Límite relevante |
| --- | --- | --- |
| [compiler.rs](../../libl400/src/compiler.rs), [ELF](../../libl400/src/compiler/elf.rs) | Distinción nativa ET_REL / programa; hasta 8 módulos de 16 MiB, 64 MiB combinados | Sanidad de header ELF, no certificado de ABI, libc, imports o firma de procedimiento |
| [módulos capturados](../../libl400/src/service/compile/modules.rs) | Referencias explícitas, autoridad de biblioteca/módulo, bytes/ID/descriptor, enlace estático, revalidación antes de publicar | Son dependencias de construcción; no tabla de exports ni activación de *SRVPGM |
| [C](../../c400_compiler/src/main.rs), [COBOL](../../cob400_compiler/src/main.rs), [CL](../../cl_compiler/clc/src/compiler/module.rs) | Productores y enlace nativos, snapshots explícitos; CL `l400-cl-text-v1` | C sigue la convención del toolchain; GnuCOBOL nativo no es una ABI ILE portable; CL texto es entrada sin copy-out por referencia |
| [header RPG C v1](../../rpg_frontend/include/l400_rpg_v1.h), [invocador](../../rpg_frontend/src/native/c.rs) | Spans caller-owned, tipos canónicos, firma completa, staging de salidas y diagnóstico local | IDs de globales/subcampos de un programa; no firma de parámetros de un procedimiento exportado |
| [frontend/backend RPG](../../rpg_frontend/src/native.rs), [D07BC](D07BC-rpg-reference-expression-local-sql.md) | Procedimientos VALUE/referencia/CONST internos, alias vivos y activaciones tipadas | Las celdas/referencias Rust internas no son representación C estable ni punteros transferibles entre procesos |
| [COBSQL2](D07CW-cobol-authenticated-job-sql.md), [módulo COBOL](D07CV-cobol-sql-module-integration.md) | Contexto explícito prestado y callbacks ABI1; entrada COBOL por dirección del puntero | No driver Db2 operativo ni un contexto universal implícito para servicios; no se activa aquí |
| [CALL](../../libl400/src/service/call.rs) | Ejecución de *PGM nativo como proceso con contexto/canal de job existente | Una dirección del caller no cruza a ese proceso. No se invoca ni modifica este recorrido |
| [contextos de override](../../libl400/src/postgres/overrides.rs) | Rechazo explícito de scopes de activation group | No usar overrides SQL como un gestor de activaciones ya implementado |
| [tipos de objeto](../../libl400/src/object.rs) | *SRVPGM reconocido por catálogo/política de tipos | Reconocer el tipo no implementa CRTSRVPGM, binder, binding directories, firmas/export lookup o activaciones |

La búsqueda del checkout no encontró un binder de servicios, comandos CRTSRVPGM/
BNDDIR o un registro de activation groups. El código de módulos anterior no se
presenta como esa implementación ausente. Las dependencias y locks no necesitan
cambiar para fijar esta propuesta.

## Perfil candidato inicial y representación

El primer bloque implementable tras acordar las fronteras sería **metadata y
binding estático de exports locales**, con consumidor en proceso. No dlopen,
autoload, nuevos paths, daemon, objetos publicados o Worker/CALL. Los contratos
actuales se conservan; no se renombra el invocador del programa RPG como servicio.

Representaciones reutilizables, sólo para el mismo host/target y toolchain
calificado:

| Tipo lógico | Representación candidata apoyada en el SDK actual |
| --- | --- |
| CHAR(n), 1…4096 | Bytes ASCII con longitud explícita; salida de longitud n con padding, sin NUL requerido ni truncamiento |
| Decimal(p,s), p≤31, 0≤s≤p | Texto decimal canónico exacto de los helpers actuales; nunca double ni el layout packed de otro compilador |
| IND | *ON / *OFF como en el puente actual; no indicador SQL NULL |
| INT16 | Texto entero canónico firmado, límites -32768…32767 |
| Counts/IDs/longitudes del ABI C | uint32_t y spans const/mut; punteros/alineación según ABI C del target, nunca serializados |
| Diagnóstico | Clase local, sitio/argumento y texto acotado; se reutilizan los principios y estados RPG v1, no un CPF inferido |

No se añaden SQL NULL, arrays, punteros de usuario, layouts binarios COBOL,
CCSID/EBCDIC, estructura C arbitraria, variádicos o agregados retornados por valor.
Si una firma requiere algo fuera del perfil, debe rechazarse explícitamente.
El manifiesto portable de firma sería distinto de los descriptores C con punteros:
texto/metadata versionada, sin direcciones o handles de un proceso.

Los structs existentes Input/Output/Diagnostic pueden servir como primitivas del
generador. Antes de crear un nuevo Call hay que justificar la diferencia de
semántica —parámetros formales en vez de globales— y reutilizar sus validadores,
tipos y generadores. No se propone un segundo motor decimal o wrapper que sólo
llame al main/global API sin exports reales.

## Firma de servicio y versiones

Esquema lógico candidato, todavía sin parser/header nuevo:

```text
ServiceDescriptor:
  descriptor_version, abi_family/version
  target_profile (target, endian, pointer_width, libc/toolchain constraint)
  explicit exports[]

Export:
  logical_name, validated_native_symbol, semantic_contract_version
  ordered parameters[] = (formal_id, name, mode, logical_type_and_dimensions)
  explicit result = void | logical_type
  execution_profile, required_context_profile
```

Los parámetros mantienen el orden formal, no el orden alfabético de los globales
del puente RPG. Cambiar orden, modo, tipo, longitud, precisión/escala, retorno o
perfil de contexto cambia el contrato. Cambiar el cuerpo conservando la firma
no demuestra compatibilidad semántica: semantic_contract_version debe reflejar
el compromiso del proveedor; el descriptor no lo puede inferir del ELF.

La representación canónica se compararía completa, como `L400RPGCALL1`; un hash
serviría para integridad/índice y nunca como identidad, autoridad o compatibilidad
semántica por sí solo. Se separan cuatro versiones: envelope de descriptor,
familia ABI, contrato del export y constructor/toolchain. No fallback automático,
wildcards, búsqueda en entorno, reinterpretación de una versión desconocida o
aceptación por coincidencia de un prefijo de firma.

Target/libc no se acreditan sólo con el header ELF actual. Se necesitan productor
y link calificados para ese perfil. GNU y musl deben declararse y probarse por
separado; ARM64 no queda calificado por una ejecución amd64. No se introduce una
dependencia de ABI Rust para exports de otros lenguajes.

## Referencia, alias y copy-out: fronteras distintas

El puente actual copia entradas, calcula todas las salidas y sólo las publica si
son válidas y caben. Permite alias de datos in/out al tomar snapshot de entrada;
rechaza rangos escritos de salidas que se solapen. Call/descriptores/contrato/
diagnóstico deben ser disjuntos según su precondición unsafe. No puede acreditar
que cualquier dirección arbitraria de C sea accesible. No se ensayan direcciones
inválidas o caídas para aparentar una validación que esa API no ofrece.

Perfil candidato de buffers: VALUE, COPY_OUT y COPY_IN_OUT explícitos, con staging
y copy-out conjunto; ningún puntero se retiene o adquiere ownership. No se llaman
REF o CONST_REF: **copy-back no es una referencia viva**. Dentro de RPG, pasar dos
veces una referencia al mismo actual comparte celda, y CONST puede observar el
cambio de otro alias mutable. Copiar dos argumentos de forma independiente y
copiarlos al final rompería ese contrato ya implementado.

Por tanto, el primer perfil deberá rechazar un export que exija referencias vivas
o CONST con alias observable si no puede representarlos. Una futura familia por
referencia debe fijar identidad de celda/rangos, tipo exacto, forwarding, lectura
CONST, temporales y expiración antes de generar código. No se usará un handle de
sesión como puntero ni se enviará una dirección por el canal Request/Response.
Las referencias internas RPG conservan su comportamiento; no se las degrada a
copy-out para cerrar artificialmente el requisito multilenguaje.

El staging sólo promete atomicidad de los buffers declarados en un error de esa
llamada. No revierte cambios globales del callee, SQL/PF/LF, spool o efectos de
un C arbitrario. Un nombre de perfil «puro/sin estado» no constituye sandbox ni
prueba de pureza. Los efectos y recursos requieren contrato y aceptación propios.

## Ciclo de vida y contexto candidato

```text
descriptor verificado -> imports explícitos resueltos -> binding fijado
-> invocación con préstamos acotados -> validación/copy-out -> devolución
```

La captura fijaría referencia/ID/bytes/descriptor como el binding estático actual.
No adoptaría otra versión tras error o reemplazo ni cambiaría de job/UID/perfil.
El código enlazado y el descriptor deben mantenerse compatibles durante la
invocación. No unload, hot replacement o fallback a otra biblioteca implícitos.

Los locales/temporales del puente RPG son nuevos en cada invocación. Eso no
permite prometer que todos los globals/static de C o GnuCOBOL se reinicien. El
primer perfil no incorpora un gestor de estado persistente/activation group.
Tal gestor sigue siendo desarrollo original pendiente, con ownership, recursos,
reentrada, llamadas anidadas y cierre definidos por separado.

No se descubre un runtime, inicializa libcob, abre una conexión SQL o crea un job
desde una firma. Un contexto requerido deberá prestarse explícitamente por el
caller compatible y vivir lo suficiente, en el mismo hilo cuando lo exija el
contrato. Nada queda retenido tras retornar. Los perfiles de contexto actuales
RPG/CL/COBSQL2 son distintos; un void* común no los vuelve intercambiables.

El CPF de CL actual es estado por hilo y su entrada lo limpia. Un futuro marco
anidado deberá capturarlo/restaurarlo/propagarlo según contrato; no convertir sin
evidencia cualquier retorno local en CPF9898 o llamar finish_program en cada
servicio como si fuera el final del CALL externo. No commit/rollback/CLOSE,
reconexión, replay o RPC en Drop implícitos. La terminación instalada/historial
de F09 sigue excluida y no se redefine por esta propuesta.

## Seguridad, alcance y decisiones que sí requieren usuario

| Decisión | Por qué no se implementa por inferencia | Propuesta / frontera |
| --- | --- | --- |
| Autoridad de un *SRVPGM: sólo al construir el caller, al activar o en cada llamada; revocación/reemplazo | El enlace estático de módulos hoy comprueba dependencias al construir y CALL autoriza el *PGM. Trasladar eso a un objeto servicio cambia una política observable | Proponer revalidación del servicio/identidad fijada en la frontera operativa, pero acordar la política antes de implementarla; no ampliar ni debilitar acceso |
| Estado persistente y recursos por activación frente a estado por invocación | Cambia resultados, ownership, cierre y recursos de jobs; no basta reutilizar una variable global | Mantener el primer componente sin nuevo gestor de estado; el requisito general continúa abierto, sin aceptarlo como completado |
| Exigir compatibilidad binaria IBM/ILE o admitir proveedores no confiables | Cambia alcance, confianza, plataforma y posiblemente licencias | Fuera de esta propuesta local; requiere decisión explícita e insumos, no descargar SDK o copiar código propietario |
| Carga dinámica, instalación/registro o ejecución instalada de servicios | Cruza autoridades/paths/runtime y, en el recorrido actual, F09 | No activar o sustituir ese recorrido; una aprobación de diseño no autoriza esa ejecución |

Elecciones de ingeniería que pueden resolverse dentro del alcance al desarrollar:
normalización canónica, reutilización de codecs/validadores, diagnósticos, límites
finitos y nombres de structs internos. No se pide un permiso nuevo por cada una.
Una versión inicial acotada es un hito parcial; eliminar referencia general o
activación del objetivo original para declararlo completo sí cambiaría el alcance.

## Incrementos finitos y aceptación futura

1. Descriptor de exports/imports y compatibilidad: parser canónico, tipos/modos/
   versión, target y diagnósticos. Consumidor real del binder, sin catálogo/loader.
2. Export de procedimiento VALUE/retorno y perfil de buffers explícito: generador
   desde firmas formales del frontend, caller C real y coherencia RPG interpretada/
   nativa. No simularlo con un wrapper de globales. Rechazos de modos no soportados.
3. Adaptadores C/CL/GnuCOBOL sólo para convenciones verificadas: separar contextos,
   estado CPF y libcob; no inferir traducción portable desde símbolos ELF.
4. Binding/catalogación/autoridad/activación después de las decisiones anteriores;
   pruebas en fixture antes de la aceptación instalada, respetando F09.

| Criterio futuro | Prueba observable requerida, aún no ejecutada por esta propuesta |
| --- | --- |
| Firma y versión | Cambios de modo/orden/tipo/retorno/contexto se rechazan antes de invocar; cambio de cuerpo no se confunde con firma igual a semántica igual |
| Decimales/tipos | Caller real más allá de binary64, extremos INT16, CHAR/padding, errores sin truncamiento |
| Copy-out y alias | Error tardío/capacidad deja todos los buffers/lengths intactos; alias admitidos según perfil, solapamientos escritos rechazados |
| Referencias vivas | Doble alias/CONST/forwarding/temporales y expiración coherentes en lenguajes admitidos; hasta existir ese perfil, rechazo explícito |
| Ciclo de vida | Dos invocaciones, nesting, retorno/error y recursos según el perfil, sin adopción de contexto o limpieza/replay inventados |
| Autoridad/versión instalada | Política acordada, revocación y sustitución con ID/digest, aceptación real separada; no se ejecuta ahora |

## Defecto inequívoco del contrato existente corregido

La revisión detectó que el decoder administrado CL exigía el campo `source` pero
no comprobaba que fuera el mismo miembro que `input_0_source`. El productor
autenticado publica ambos desde `source.reference`; el decoder COBOL ya exige
esa coincidencia. No es una firma de servicio: es consistencia del descriptor
de construcción existente sobre el que se apoyará el binding.

Se añade únicamente esa igualdad, conservando ABI, entry, versiones, hashes,
error local y política de autoridades. El fixture de texto mantiene válido el
descriptor original y altera sólo su source principal, conservando el snapshot:
otro miembro/biblioteca/archivo, vacío o inválido. No publica objetos ni ejecuta el productor CL/Worker/CALL; no toca historial,
cambia permisos o inventa un CPF.
La evidencia de reproducción antes y después y sus regresiones se registra por
separado de esta propuesta; no califica servicios implementados.

Calificación focalizada: el test nuevo falló antes del arreglo porque el decoder
aceptaba `source=L/S(OTHER)` con `input_0_source=L/S(M)`. Después pasan 8 tests
puros de descriptores/binding (1 nuevo y 7 regresiones), incluidos los registros
COBOL existentes. Clippy estricto de la biblioteca y check de TUI, formato y diff
completan el gate del cambio. No se ejecutan pruebas instaladas ni se recontabilizan
suites RPG/C/CL anteriores para aceptar la propuesta de servicios.

No se crean structs, headers, exports, comandos o wrappers de servicios por este
documento. DDS condicionado mantiene su bloqueo de fuentes403; no se reintentan.
Db2/pools físicos y cinco archivos F09 intactos, futuros Code for IBM i/TN5250
diferidos, SLS/TIMI fuera. Sin aceptación instalada, ISO/full/ARM64/Alpine.
