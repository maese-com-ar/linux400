# Compilador COBOL

`cob400c` integra GnuCOBOL con Linux/400. Compila fuentes libres o fijas, enlaza el runtime C y publica un programa nativo `*PGM` con manifiesto de construcción.

```sh
cob400c --input cierre.cob --output CIERRE
cob400c --input cierre.cob --output CIERRE --source-format fixed
```

Se requieren GnuCOBOL, toolchain C y `libl400.a`. `COBC` selecciona el compilador; `L400_LIB_PATH` identifica la biblioteca del runtime. Los copybooks y objetos adicionales pueden incorporarse mediante `--include` y `--link`.

En una sesión de servicio, `CRTCBLPGM` compila miembros catalogados desde la consola o PDM/SEU. CALL conserva el job, QTEMP y la transacción del llamador. La API de comandos y resultados utiliza buffers con longitudes explícitas y decimales como texto exacto.

El contrato y sus límites se describen en [Lenguajes y ABI](../docs/architecture/D07-languages-abi.md). El acceso COBOL convencional a archivos no representa automáticamente PF/LF Linux/400; el perfil COBREC1 descrito debajo y COBSQL2 son explícitos y acotados; su composición e integración instalada permanecen pendientes.

## SELECT/FD sobre la sesión del caller (COBREC1)

El perfil acotado [COBREC1](../docs/architecture/D07FE-cobol-caller-records.md)
implementa SELECT/FD, OPEN INPUT/I-O, READ NEXT/por clave, WRITE/REWRITE, CLOSE y
FILE STATUS como módulo nativo con contexto explícito. Usa PF/LF, miembro y
compromiso de la sesión prestada; no abre archivos del sistema ni otra conexión.

```sh
L400_TOOLCHAIN_ARTIFACT_ONLY=1 cob400c --module \
  --input tests/record_programs/scanrec.cob \
  --record-config tests/record_programs/scanrec.json --output /ruta/nueva/scanrec.o
```

`L400_COBOL_COMPILER` selecciona el GnuCOBOL existente para este perfil. El caller
aporta libcob compatible y el contexto exacto. Los ejemplos SCANREC y EDITREC
son fuentes reales distintas. Sus fixtures usan almacenamiento/locks/SQL
sintéticos; no certifican un motor ni instalación. EXEC SQL COBSQL2 existe como
perfil separado; COBRECSQL1 los combina en un mismo cuerpo. Conectar su entrada
instalada continúa pendiente. No se admite COBOL de archivos general, truncado OUTPUT, claves compuestas ni sustitución de NULL por un valor.

## SQL y registros en el mismo cuerpo

[COBRECSQL1](../docs/architecture/D07FF-cobol-shared-sql-records.md) usa la misma
CLI con configuración explícita `version=COBRECSQL1`. Las fuentes SCANSQL/EDITSQL
combinan EXEC SQL y SELECT/FD sobre un único contexto ABI2 y Session prestada.
Se ejecutaron nativamente con GnuCOBOL y backend sintético: no son un intérprete
nuevo ni acreditan Db2/PF/LF físicos. ABI1 independientes y servicios ABI2 siguen
separados; la instalación/entrada autenticada de este perfil aún falta.
