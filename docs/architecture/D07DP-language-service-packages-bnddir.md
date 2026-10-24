# D07DP — paquetes COBOL/RPG y BNDDIR local

24/10/2026. Completa los modos de construcción de servicios locales y un directorio
inmutable de enlaces sobre D07DO, D07DL y D07DM/DN. Reutiliza firmas, estado privado
por job/versión y comprobaciones A3/E2. No define ABI/ILE IBM general ni un loader.

## Productores y contrato

- `cob400c --srvpgm --service-config cobol.json --input provider.cob --output NEW`
  produce un paquete con GnuCOBOL existente. Requiere fuente libre y no admite
  simultáneamente programa, módulo, SQL, reporte o links de programa. La receta
  `CobolPlan` contiene el `Descriptor` completo y `CobolBindings`: DDS del registro
  de estado soportado, formato, prefijo, valores iniciales y tabla ordenada
  export→prefijo→módulo. Genera copybooks/shims desde el contrato existente y
  exige cada símbolo nativo y módulo en `ld -r`. No inicializa libcob ni ejecuta
  módulos. El contrato exige módulos `IS INITIAL`, linkage con los records generados
  y ausencia de globals compartidos ocultos. Compilar y exigir símbolos no demuestra
  esa propiedad de una fuente arbitraria: sigue siendo una obligación de revisión
  del host de confianza, como en la API unsafe existente. Los fixtures propios sí
  cumplen el contrato. El host futuro deberá conservar el lifecycle explícito ya desarrollado.
- `rpg400c --mode srvpgm --input provider.rpgle --output NEW --service-config
  rpg.json --service-compiler /tools/srv400c --frontend-rlib FILE
  --frontend-dependencies DIR --frontend-sha256 HEX --rustc /tools/rustc`
  usa el frontend real y delega la construcción al productor explícito `srv400c`.
  `RpgPlan` contiene descriptor y presupuestos `steps`/`call_depth`. Los exports
  seleccionados deben coincidir exactamente en orden, nombre, tipos, modos y
  retorno con los procedimientos soportados. No se ejecuta un cuerpo principal.
  Sólo VALUE/CONST y referencias copy-in/out del subconjunto existente; no aliases
  vivos ni COPYOUT RPG sin entrada. `srv400c --language rpg|cobol` ofrece la misma
  construcción explícita; COBOL requiere `--cobc`.

La salida conserva `L400SERVICE1`, con receta nativa versionada `L400SRVC2`, hashes
fuente/módulo y metadata de construcción del lenguaje. El payload enlaza la misma
receta de inicialización que reconstruyen los adaptadores COBOL/RPG existentes.
La decodificación exige igualdad byte a byte, además de integridad y ELF relocatable
nativo. C `L400SRVC1` continúa aceptado sin cambiar sus bytes. Fuente hasta64KiB,
configuración hasta128KiB y paquete dentro del límite global de16MiB. Includes
COBOL explícitos no se presentan como capturados por el hash de fuente.

Los paquetes no son programas ejecutables: se publican sin reemplazo, modo600,
como `*FILE/SRVPKG` privado salvo `L400_TOOLCHAIN_ARTIFACT_ONLY=1`. El modo proxy RPG
siempre entrega sólo bytes de artefacto. Un error de sync posterior a publicar
identifica el destino incierto y exige inspeccionarlo, sin repetir ciegamente.

El objeto RPG expone dos fábricas Rust tipadas para su asociación **estática** con
el host de confianza. La identidad incluye descriptor, fuente, límites y hashes
del frontend/emisión. `ErasedService` conserva el estado privado sin asumir layout
de globals generado. Exige misma identidad de crate y compilador Rust en ambos
lados: **no es ABI C estable ni soporte de carga dinámica**. Los símbolos del
`Descriptor` son identidad lógica de exports; no se reinterpretan como funciones
C ni se promete resolverlos con dlsym. Ningún paquete atesta código arbitrario.

## Crear, consultar y validar enlaces

`CRTSRVPGM SRVPGM(APP/COBOL) FROMFILE(APP/COBPKG)` y `DSPSRVPGM` admiten los paquetes
de los tres lenguajes y muestran `LANGUAGE`. Se mantienen creación nueva privada,
autoridades, exclusión de QTEMP, rechazo de alias/corrupción y guardas de catálogo.

`CRTBNDDIR BNDDIR(APP/BIND) ENTRY(APP/COBOL APP/RPG)` crea un **`*FILE/BNDDIR` local**,
no un nuevo tipo kernel ni compatibilidad con el objeto BNDDIR de IBM. Un manifiesto
`L400BNDDIR1` contiene1..8 referencias explícitas permanentes, distintas y ordenadas;
cada una fija OBJID, SHA256 completo del artefacto y digest del Descriptor. No hay
búsqueda implícita, actualización ni adopción automática de una versión nueva.

`DSPBNDDIR BNDDIR(APP/BIND)` consulta el snapshot guardado; no certifica que los
servicios sigan vigentes. `L400BNDSRV BNDDIR(APP/BIND) CONTRACT('<digest-manifiesto>')`
revalida tipos, bytes, identidades, contratos y autoridades vivas de todas las
entradas. `SRVPGM(...)` y `BNDDIR(...)` son alternativas exclusivas. Cambiar objeto,
versión, contenido o permisos invalida el enlace; no se adopta el cambio. Se usan
las autoridades actuales del comando, biblioteca, directorio y servicios, sin
crear accesos. La lectura captura identidad/metadata estable; no amplía el alcance
transaccional del catálogo existente.

CMD100 expone estos comandos como parciales. **Validar un enlace no activa código**.
Un consumidor de confianza debe fijar además su registro de entradas ya enlazadas;
A3 comprueba autoridad en cada entrada y antes de copy-out. Revocar bloquea nuevas
entradas/respuestas; no interrumpe código nativo en vuelo ni revierte efectos previos.

## Evidencia y frontera

`scripts/test/prepare_language_service_fixtures.py` compila exclusivamente los
proveedores conocidos del repositorio con las herramientas existentes. La feature
explícita `native-service-language-package-tests` requiere esos objetos revisados,
SHA256 y frontend de la misma gráfica de tests. El build comprueba ELF/hash y enlaza
**esos mismos bytes** antes de iniciar pruebas; no carga bytes del catálogo.

Los fixtures crean/consultan paquetes y directorios, validan pins y usan esas
referencias con el binder real y proveedores COBOL/RPG nativos preenlazados. Verifican
resultado decimal exacto, estado por job, locales frescos, errores sin copy-out
parcial y revocación. Hay negativos de firmas, módulos ausentes, frontend distinto,
parámetros, reemplazo, identidad, corrupción, autoridad y contención. La batería
A3/E2 anterior sigue siendo regresión, no calificación instalada o IBM general.

**Aún falta código de loader aceptado**: disposición/fábrica de estado, resolución
segura de dependencias/relocaciones, correspondencia de firma y entradas cargadas,
residencia/unload y activación instalada. No se ejecutan Session/Worker/CALL ni ELF
arbitrarios para reemplazar esa carencia. F09 y sus cinco archivos permanecen
intactos/excluidos; Db2, pools físicos y aceptación instalada/ISO/full/ARM64/Alpine
siguen pendientes. El aviso libcob/libxml212/209 se registra; XML no se califica.
Code for IBM i y TN5250 siguen futuros; SLS/TIMI permanecen excluidos.

Cierre local: **102 pruebas únicas PASS** (11 de paquetes/catálogo/directorio,
59 A3/E2, 3 metadata, 7 transporte RPG, 16 consola y 6 perfiles de productor).
Clippy estricto de core/srv400c, cob400c y proxy RPG, formato y sintaxis Python
PASS. Tres generadores ignored no cuentan como pruebas de producto. No se
equipara esta evidencia con ejecución instalada ni aceptación de la ISO.
