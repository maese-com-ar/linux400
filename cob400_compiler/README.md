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
perfil separado: combinarlo en el mismo cuerpo con COBREC1 y conectar la entrada
instalada de estos módulos continúa pendiente. No se admite COBOL de archivos
general, truncado OUTPUT, claves compuestas ni sustitución de NULL por un valor.
