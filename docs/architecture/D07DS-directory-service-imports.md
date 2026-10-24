# D07DS — imports del consumidor RPG desde BNDDIR local

24/10/2026. Bloque original R08/R09/F07: enlace explícito de un programa consumidor
nativo con varios servicios propios. Reutiliza D07DN, D07DP y A3/E2; D07DR sólo
se usa como infraestructura de los fixtures nativos. No modifica el loader.

## Flujo cerrado

Antes el consumidor DCL-PR ya emitía código nativo, y BNDDIR ya fijaba servicios,
pero el host tenía que resolver a mano cada procedimiento y construir la tabla.
`rpg::directory::DirectoryImports::link` conecta esas dos partes: valida un plan
persistible y usa exclusivamente registros de código ya aportados por el host.
No descubre bibliotecas, carga objetos ni inicia programas del sistema instalado.

```rust,ignore
let mut imports = DirectoryImports::link(
    &binder, &owner, &job, &catalog_lock, &link, client.imports(),
)?;
client.execute_frame(&mut frame, &mut imports)?;
```

`Owner` es el contexto autenticado ya existente del binder, no credenciales del
plan. Se comprueban identidad NSS actual, namespace y pertenencia del job al
binder. No se expone `Session`, no se crea otra sesión para resolver imports y
no se amplían accesos. Los lectores actuales de catálogo/comandos comparten sus
mismas comprobaciones de root/identidad con este enlace de sólo lectura.

## Contrato local finito

`Link` tiene `link_version:1`, referencia explícita al directorio, su digest
completo y una selección ordenada por cada import compilado. Cada `Selection`
contiene el servicio explícito y su `Export` completo: nombre, símbolo, versión,
parámetros en orden, tipos, modos, retorno y contexto. `decode`/`bytes` limitan el
plan a128KiB;1..32 imports, nombres distintos, referencias permanentes válidas,
sin QTEMP, búsqueda implícita, aliases de procedimientos o first-match.

BNDDIR mantiene su formato local inmutable,1..8 servicios y64KiB. Al enlazar se
exige la definición actual y autoridad del comando L400BNDSRV. Se capturan ID y
bytes del directorio, y los pins de sus servicios: OBJID, artefacto, contrato y
atributo SRVPKG/SRVIMG. Las selecciones deben pertenecer al directorio y coincidir
con el contrato compilado; el artefacto entero debe tener un registro de confianza
exacto en el binder. Un digest fija identidad de datos; NO acredita procedencia
del código ni autoriza cargarlo. El plan no proporciona punteros ni factories.

Se valida toda la tabla antes de iniciar ninguna factory. Un error estructural,
una selección externa, firma/versión incorrecta o registro ausente no construye
proveedores. Una carrera posterior, falta de capacidad o fallo de constructor sí
puede dejar instancias anteriores residentes: no hay transacción de construcción,
replay ni rollback implícitos. El host debe cerrar/reclamar/disponer explícitamente
mediante el lifecycle existente. La residencia sigue siendo por job/versión, no
por plan ni consumidor; varios imports de un servicio comparten esa instancia.

El subconjunto RPG sigue siendo D07DN: CHAR/PACKED/IND/INT16, VALUE/CONST y
referencias COPY_IN_OUT exactas. Un export COBOL con COPY_OUT sin entrada no se
convierte en una referencia RPG: se rechaza si no coincide. No son ABI IBM ni
imports binarios generales del enlazador. No se cambia la semántica del lenguaje.

## Entrada, aceptación y cambio de dependencias

Cada llamada toma el lock compartido de catálogo mediante try_read y comprueba
el directorio completo y todos sus servicios declarados antes de entrar. El
binder conserva sus controles A3/E2 y el lock de residencia durante aceptación.
Antes de aplicar la respuesta RPG se verifican de nuevo los pins y las autoridades
actuales; también se verifican antes de devolver un error privado del proveedor.
No se añade un chequeo fallible después de copiar una respuesta aceptada.

La revocación durante trabajo nativo retiene la respuesta y el diagnóstico, sin
interrumpir ese trabajo ni deshacer sus efectos. Los efectos previos del cuerpo
consumidor también permanecen. No se promete atomicidad del programa completo.
Las denegaciones de autoridad no conceden accesos ni fuerzan una actualización;
una reautorización explícita del fixture permite el uso normal de A3.

Un cambio observado de ID/bytes de una dependencia invalida ese enlace. Restaurar
sus datos no revive la tabla antigua; el host debe solicitar un enlace nuevo.
Errores de captura no se interpretan como adopción de datos nuevos. El cierre del
job y disposición de sus proveedores siguen siendo responsabilidad del host;
descartar una tabla de imports no descarga servicios compartidos.

## Pruebas y límites

El fixture usa `directory_client.rpgle` y su módulo Rust emitido, comparado byte a
byte con el emisor vigente. Ese cuerpo compilado llama READ del servicio COBOL y
POST/COUNTER del servicio RPG, mediante un catálogo y BNDDIR privados reales y
artefactos propios revisados. No son resultados mock ni ejecución de un AST.
Dos iteraciones conservan decimales exactos mayores que double (.04/.05), contador
1/2 y CHAR/IND/INT16; otro job empieza en .04/1. Se dispone el estado y cierra el
scope libcob explícitamente. Se mantiene registrado el aviso libxml212/209; XML
no se califica.

Los negativos cubren planes corruptos/extra/demasiado grandes, firmas, versiones,
símbolos, selecciones fuera del directorio, registro tardío ausente, namespace/job
ajenos y contención. Un cambio de identidad después del POST real retiene sus
salidas y exige relink. Revocación después del procedimiento, en éxito y en error,
retiene copy-out y diagnóstico privado conservando el efecto nativo previo.

La integración operativa de estos planes con compiladores/worker/entrada instalada
aún falta; no se ejecutan Session/Worker/CALL ni se crea otro dispatcher para
rodear F09. También faltan imports dentro de productores de servicio, dependencias
binarias dinámicas generales y perfiles ABI/lenguajes generales. No se presenta
este cliente delimitado como cierre completo de R08/F07.

F09 y sus cinco archivos, Db2 sin SDK, pools físicos y escritores permanecen fuera
de esta tanda. ISO/full/ARM64/musl y aceptación instalada son calificaciones
pendientes, distintas del desarrollo aquí cerrado. Code for IBM i/TN5250 siguen
futuros; SLS/TIMI y una réplica de LIC no se implementan.

Cierre focalizado: **9 pruebas únicas PASS** (4 nuevas del circuito nativo y5
regresiones de lectura de comandos y construcción/catalogación). Clippy estricto
--lib --tests con la feature nativa, formato y compilación de TUI PASS. No se
repiten ni se suman como nuevas las82 pruebas del cierre anterior. No hay
calificación instalada ni se ejecutan los ensayos excluidos.
