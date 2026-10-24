# D07DH — propuesta finita de ABI local de servicios

Actualización: Andrés aprobó A3 + E2 el 24/10/2026 a las 13:42:30 UTC.
[D07DI](D07DI-service-residence-a3-e2.md) implementa el núcleo residente en proceso;
las tablas y conclusiones siguientes conservan el estado histórico de la propuesta,
no una negativa vigente a desarrollar ese diseño. No aprobación de ejecución instalada.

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

## Opciones concretas de autoridad y revocación

Cierre de revisión 24/10/2026. **Al cerrar esta revisión ninguna opción estaba seleccionada por el usuario
ni implementada; esa situación fue reemplazada por la aprobación y D07DI indicados arriba.** La recomendación no otorga permiso para alterar la política.
La autoridad aquí es la existente sobre objetos/bibliotecas y el contexto del
job, no una nueva lista de grants por export.

| Opción | Efecto funcional y de seguridad | Costo y riesgo |
| --- | --- | --- |
| A1 — comprobar sólo al enlazar/construir el caller | Se conserva una dependencia autorizada al construir; las llamadas posteriores dependen de la autoridad del *PGM. Revocar el *SRVPGM no invalida los bytes ya incorporados | Se parece al binding estático actual de módulos, pero no sirve para prometer revocación operativa del servicio; un usuario podría seguir usando el caller previamente creado |
| A2 — comprobar al crear la activación | Cada activación fija identidad/versión y autoridad inicial. Revocación impide activaciones nuevas, mientras las ya existentes pueden seguir invocando | Menos comprobaciones; una activación larga prolonga el acceso. Requiere política explícita de caducidad/reclamación; no se inventa terminación forzada |
| **A3 — comprobar cada entrada y antes de copy-out (recomendada)** | Se exige contexto actual y autoridad sobre el mismo objeto/versión fijados. Revocación bloquea nuevas llamadas; si ocurre durante una llamada, la comprobación final impide entregar sus buffers de salida | Más comprobaciones y posible rechazo tardío. No interrumpe código nativo ya en ejecución ni revierte efectos globales/DB/archivos. La salida ya observada o los efectos previos no se recuperan con ese check |

A3 es coherente con las revalidaciones del catálogo y D07DE: job/UID/perfil fijados,
NSS vigente sin adoptar una identidad nueva, referencia/ID/bytes revisados y
rechazo de sustituciones. La ejecución/validación de tipos sigue en el callee;
las comprobaciones de autoridad no son sandbox de C ni validación de punteros.
En llamadas anidadas se revisa la entrada al servicio invocado, sin heredar una
concesión indefinida de otro servicio. No se propone una autoridad nueva por método.

La política de versión propuesta con A3 es **fijar, no adoptar**: si el objeto se
reemplaza o cambia de ID/contenido, la activación anterior falla en la siguiente
frontera; una nueva versión exige binding/activación explícitos. No hot reload,
fallback o migración de estado silenciosos. El mecanismo concreto de verificación
y caché de bytes todavía debe desarrollarse; nunca se usará una caché de grants
para omitir la revisión actual. No se promete revocación instantánea dentro de
instrucciones nativas ni se añaden señales/controles de procesos.

## Opciones concretas de estado y activación

Los locales de una función y el estado persistente de un servicio son distintos.
Los locales/préstamos temporales terminan con la llamada en todas las opciones.
Las siguientes alternativas deciden el estado **gestionado del servicio**; no
prometen reiniciar globals/static ocultos de un proveedor C/GnuCOBOL arbitrario.

| Opción | Efecto funcional y de seguridad | Costo y riesgo |
| --- | --- | --- |
| E1 — estado nuevo por invocación | Cada llamada crea estado gestionado nuevo; un contador vuelve al valor inicial. Reduce estado compartido y se parece al puente RPG C actual | Útil para un perfil inicial sin estado, pero no completa el requisito original de activación/reutilización. No se lo acepta como equivalente a una activación persistente |
| **E2 — activación privada por job y versión (recomendada para el objetivo)** | Llamadas del mismo job a la misma imagen fijada comparten estado del servicio; otro job tiene otra instancia. Identidad y versión forman parte de su ownership | Coherente con Session/QTEMP/conexión SQL por job. Requiere un verdadero dueño/residencia del estado, límites y coordinación de llamadas; el proceso CALL efímero actual no lo implementa por sí solo |
| E3 — grupos de activación nombrados dentro de cada job | Un caller selecciona explícitamente grupos distintos; dentro del mismo job pueden coexistir estados separados del mismo servicio | Más control y mayor complejidad: nombres, reentrada, referencias compartidas y reclamación por grupo. No se agregan comandos o semántica IBM de reclamación por inferencia |

**Recomendación conjunta: A3 + E2**, como diseño a confirmar. E2 aislaría por
SessionId/identidad de job y objeto/versión fijados, nunca por UID solo ni mediante
un singleton compartido entre jobs. Dos exports de la misma instancia compartirían
su estado gestionado. Una instancia de otra versión o de otro job no se reutiliza.
No hay persistencia de esa activación a través de reboot o recovery por esta
recomendación. Datos persistentes siguen perteneciendo a sus contratos separados.

E2 necesita decidir/desarrollar serialización o rechazo de concurrencia y reentrada
antes de exponer referencias vivas. Reclamación sólo con llamadas y préstamos
terminados; un recurso aún usado debe impedirla, sin unload o terminación forzada.
El cierre de un job deberá integrar el lifecycle autorizado existente, hoy fuera
de ejecución por F09. No se añade un daemon, una ruta sin historial o un journal
alternativo para conservar activaciones. Cerrar una activación no hace commit,
rollback, reconexión ni adopción de contexto SQL automáticos.

E1 puede ser un hito parcial documentado, pero elegirlo para eliminar del cierre
la activación general sí reduciría el requisito. A3/E2 no autorizan por sí mismas
carga dinámica, instalación, ejecución F09, Worker/CALL o cambios de seguridad.

## Revisión de otros frentes e insumo mínimo

Se contrastaron el inventario y los componentes citados a continuación. **No se
identificó un circuito sustantivo adicional con contrato suficiente para cerrarlo
bajo las exclusiones actuales.** No es una declaración de producto terminado o
una prueba de que no exista otra tarea en todo el repositorio. No se crea otro
wrapper/codec, demostración o variante de pruebas para mantener actividad.

| Frente original revisado | Qué ya está y qué impide cerrar el siguiente flujo | Insumo o decisión que lo destraba |
| --- | --- | --- |
| Servicios/ABI/lenguajes | Módulos estáticos, buffers y referencias internas existentes; faltan binder/export de procedimiento y activación. Xref y source_refs ya entregan tipos/modos/prototipos; otra proyección de metadata sin binder repetiría esos componentes | Confirmar política A y E para integración operativa. Especificación formal del export y sus modos puede desarrollarse como ingeniería del binder; no se confunde esa tarea parcial con un nuevo flujo multilenguaje aceptado |
| DDS condicionado/SFLCTL | D07DG enumera gramática/evaluación/buffers y relación SFL/control no acreditadas; Session/SubfilePlan actuales no las implementan | Secciones oficiales completas autorizadas, con versión/procedencia, para condiciones/continuidad y operaciones SFL. No reintentar403 ni sustituirlas por resultados inventados |
| RPG fijo tradicional | D07BJ implementa COLUMN1, no D/H/F/I/O/P tradicional ni ciclo/indicadores implícitos | Detalle normativo autorizado y perfil de operaciones/tipos a admitir; el parser existente no acredita las reglas faltantes. No completar por memoria fuentes antes denegadas |
| Db2 y datos/lenguajes persistentes | D1/23 puertos y orquestación, SQL parametrizado y modelos I/O existentes. Falta driver real y contrato uniforme de registro/atomicidad/migración; otro MemoryIo no los resuelve | Lista única de [insumos Db2](../plan/db2-driver-prerequisites-20261024.md): paquete/SDK exacto, términos, API completa y autorización acotada de preparación/pruebas. El formato tipado y la integración son ingeniería aún pendiente, no algo ya implementado que sólo espera tests |
| PTF aplicado/revertido | D13D cierra planificación lógica; ptf.rs rechaza apply/remove/check por falta de confianza, inventario y recuperación. No basta otro plan proyectado | Política de confianza y material público verificable de firma, contrato/inventario instalado y migración/reversibilidad definidos; después aceptación de mantenimiento autorizada. No generar claves, aceptar términos ni rodear F09 |
| Spool/retención/administración | Reportes, routing y cancelación individual existentes; el Store declara que no aplica retención general. La retención de mensajes ya tiene su propio contrato y no equivale a retención de spool | Definir qué salidas/estados son elegibles, umbral de tiempo/cantidad y conservación de recibos/intentos. La ingeniería de plan/aplicación debe proteger salidas activas y evidencia; no importar una política destructiva por analogía con otra cola |
| Pools/recursos físicos | Árbol, capacidad, membresía y consola con fixtures cerrados; require_physical_backend sigue rechazando el modo operativo | Laboratorio Cloud permitido con backend/enforcement real y alcance autorizado. No quitar el gate, cambiar cgroups o generar otro fixture presentado como control físico |
| Integración instalada/ISO/full/ARM64 | Entradas/compiladores/transporte por componentes existentes; falta provisión/event loop/lifecycle y aceptación real del conjunto | Resolver la exclusión de ejecución F09 por el mecanismo normal de la plataforma cuando corresponda, más laboratorio Cloud y recursos autorizados. No reemplazar el dispatcher ni migrar a Andrex; la autorización genérica no convierte un ensayo excluido en permitido |

Los umbrales/políticas que afecten datos o autoridad requieren revisión explícita;
los detalles de parser, generador, validadores y pruebas son trabajo técnico
posterior. No se pide al usuario diseñar cada struct, ni se atribuye a F09 la
falta de SDK, fuentes DDS/RPG, driver, formatos o contratos PTF.

### Paquete breve para una consulta agrupada

- Confirmar o corregir **A3 + E2**: revisión por invocación/copy-out y estado de
  servicio privado por job/versión, sin interrumpir una llamada nativa ni revertir
  sus efectos ya producidos.
- Aportar documentación DDS/RPG legible y autorizada y los insumos Db2 de la lista
  única. La revisión de términos/paquete precede a cualquier software nuevo;
  no hace falta generar credenciales o dar acceso productivo.
- Para elegir el siguiente frente operativo, concretar confianza/inventario PTF,
  reglas de retención de salidas o disponibilidad/alcance de laboratorio Cloud.
  Mantener mientras tanto las exclusiones instaladas/F09 y físicas vigentes.

Es material para decisión y priorización, no una autorización ya recibida ni una
solicitud de eludir denegaciones. No se ejecutan nuevas pruebas de producto en
este cierre documental ni se recontabilizan las ocho del fix CL anterior.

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
