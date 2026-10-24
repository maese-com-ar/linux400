# D07CW — adaptador SQL del job y entrada nativa COBOL

## Desarrollo cerrado

R09/F07 y D07CV dejaban pendiente el programa COBOL SQL, su entrada/contexto y
el adaptador parametrizado a la sesión del job. Se implementan esas piezas en
código, sin activar ni instalar el sistema:

* `libl400::embedded_sql` adapta Session/Driver y el contexto COBSQL2 ABI1 al
  canal heredado del job. Usa el mismo mutex y RuntimeSession que las llamadas
  CL/FFI; verifica la procedencia del descriptor y rechaza adoptar una sesión
  de socket. No descubre endpoints, crea conexiones, roles o credenciales.
* El protocolo externo sigue siendo Request/Response versión1. Un payload
  interno versionado se transporta como `RUNSQL BIND(...)` estructurado, con
  parámetros separados del texto SQL, NULL, resultados, SQLSTATE, origen,
  efecto, usabilidad y estado transaccional. La ruta SQL literal anterior se
  conserva. No se modifica el gate de `execute_request` ni su historial.
* El backend toma prestado el Job PostgreSQL y su JobConnection existentes.
  No llama a connect(). Por construcción usa la misma conexión que las
  operaciones de registros; la aceptación de atomicidad SQL/PF/LF real queda
  pendiente, no se deduce de una fixture.
* `cob400c --sql-prefix CPROD` ya puede enlazar un programa ELF final además de
  `--module`. El main C generado inicializa libcob, presta el contexto mediante
  `l400_cobsql_run_v1`, conserva retorno/CPF y rechaza CALL PARM no declarado.
  Embebe el fuente exacto conservado por el productor y su prefijo; el puente
  sigue comprobando todos los bytes del contrato COBSQL2, sin otro ABI ILE.
* Worker, descriptor de programa y formulario normal F4 de PDM/SEU transportan
  SQLPREFIX también para CRTCBLPGM. Ctrl+F4 mantiene el modo explícito de módulo.
  El esquema de comandos sube a91; su sincronización instalada no se realiza.

Ejemplo de comando del contrato existente, aún **sin aceptación instalada**:

```
CRTCBLPGM PGM(QGPL/TOTAL) SRCFILE(QGPL/QCBLSRC) SRCMBR(TOTAL)
          SRCFMT(*FREE) SQLPREFIX(CPROD) REPLACE(*YES)
```

La CLI de construcción aislada mantiene `L400_TOOLCHAIN_ARTIFACT_ONLY=1`.
El worker sigue siendo quien asigna metadatos y publica objetos conforme a sus
controles existentes; nada de eso se ejecutó durante esta tanda.

## Lógica de sesión y errores

El adaptador actual es explícitamente PostgreSQL/job, sobre la abstracción
Session/Driver ya existente. Db2 continúa como objetivo pendiente; no se declara
opcional ni validado. Falta implementar el backend Db2 para esta ruta y luego
aceptarlo contra ese motor. Los placeholders enlazan texto tipado por el backend, sin
insertar valores en literales SQL. SELECT prepara la forma y proyecta columnas
por aliases generados a texto del servidor; evita convertir decimales mediante
float o JSON numérico. Esa ejecución concreta de PostgreSQL no se probó aquí.

BEGIN/COMMIT/ROLLBACK y cursores forward-only WITHOUT HOLD son explícitos.
Los identificadores de recursos se separan por contexto dentro del mismo job,
no conceden autoridad ni seleccionan otro usuario. La finalización externa de
una transacción invalida los cursores sin avanzarlos o reabrirlos. No hay
reconexión, replay, commit, rollback o CLOSE en Drop o al devolver el control.
Un programa que devuelve con cursores abiertos falla explícitamente y conserva
la situación para una decisión posterior, sin limpieza SQL automática.

Un error de transporte o respuesta incompatible hace terminal el driver.
Los errores conocidos conservan su SQLSTATE/origen/efecto; si luego se pierde
metadata transaccional, el contexto queda inutilizable conservando el error
conocido. No se transforma falta de SQLSTATE en éxito. El wrapper impide que un
retorno COBOL0 oculte resultados inciertos o un driver inutilizable. Errores SQL
conocidos que el programa maneja de forma explícita pueden devolver normalmente.

El payload JSON está limitado a256KiB; texto SQL+parámetros a128KiB,256
parámetros,64KiB por parámetro,256 columnas,1000 filas, límites de celda/resultado
y diagnósticos UTF8 acotados. Los resultados fuera de límite no provocan reintento.
No se soportan SQL fijo, includes/COPY ni enlace MODULE con este programa SQL de
un único fuente. Se conserva el subconjunto COBSQL2 anterior; no SQLCA/WHENEVER,
SCROLL/HOLD, ABI ILE general o compatibilidad IBM completa.

## Evidencia y aceptación pendiente

Se ejecutaron en Cloud pruebas en proceso del driver/protocolo, recursos,
NULL/decimales, error23505, respuesta malformada, pérdida de metadata y resultados
inciertos. El caller de integración usa un **COBOL compilado real y Session/
JobDriver reales**, con respuestas de transporte en memoria, sin motor SQL.
Comprueba9007199254740992.13 y el retorno/error SQLSTATE23505. El programa final
se enlaza con el runtime real recién construido; su único ensayo de ejecución
quita explícitamente FD/socket y comprueba que falla sin abrir un contexto.

El caller Rust inicial falló por usar panic=unwind frente al runtime dev con
panic=abort. Se corrigió el comando del caller para usar la misma estrategia;
no se sustituyeron bibliotecas ni se alteró el host. El aviso libxml212/209
preexistente continúa: XML no calificado.

La dependencia nueva de sql_session se añadió al inventario de fuentes del
constructor RPG. La prueba mostró antes la omisión y luego rechazó cambios en
ese fuente. El enlace de regresión detectó además símbolos C duplicados al mezclar un
frontend de otro workspace con el frontend que ahora depende del runtime.
Se corrigió el constructor para seleccionar frontend y runtime desde el mismo
workspace/graph de Cargo; no se suprimieron símbolos o errores de linker. El
enlace final del productor RPG pasó con las bibliotecas actuales compatibles,
sin ejecutar su ELF. Son regresiones de desarrollo, no
una repetición de la calificación musl ni evidencia de ISO/release.

Quedan **sin ejecutar**: canal heredado contra daemon/broker CALL auténticos,
worker/catalogación y programas instalados, PostgreSQL real y transacciones
SQL/PF/LF, Db2, terminal real, rootfs/ISO/full/ARM64 y nueva calificación musl.
El código del adaptador/entrada ya existe; esas aceptaciones no se presentan
como desarrollo inexistente ni como aprobadas por pruebas en memoria.

F09, sus cinco archivos y el ensayo denegado/equivalentes permanecen intactos.
No servicios, permisos del host, credenciales, Andrex, Space/Biblioteca, merge,
tags, despliegue o Actions nuevos. SLS/TIMI excluidos; Code for IBM i y TN5250
siguen futuros diferidos. El recibo Cloud contiene comandos, fuentes y hashes,
fallos corregidos, pruebas finales y límites exactos.

PASS46 pruebas Rust distintas (19 nuevas) y6 Python (1 nueva), sin sumar
repeticiones; build del runtime, enlace/ejecución del caller COBOL sintético,
enlace del programa y rechazo sin contexto, más enlace RPG sin ejecutarlo.
Clippy en los4 componentes afectados y formato. No es una calificación global
nueva del producto ni reemplaza ninguna aceptación instalada pendiente.
