# Compilador COBOL

`cob400c` integra GnuCOBOL con Linux/400. Compila fuentes libres o fijas, enlaza el runtime C y publica un programa nativo `*PGM` con manifiesto de construcción.

```sh
cob400c --input cierre.cob --output CIERRE
cob400c --input cierre.cob --output CIERRE --source-format fixed
```

Se requieren GnuCOBOL, toolchain C y `libl400.a`. `COBC` selecciona el compilador; `L400_LIB_PATH` identifica la biblioteca del runtime. Los copybooks y objetos adicionales pueden incorporarse mediante `--include` y `--link`.

En una sesión de servicio, `CRTCBLPGM` compila miembros catalogados desde la consola o PDM/SEU. CALL conserva el job, QTEMP y la transacción del llamador. La API de comandos y resultados utiliza buffers con longitudes explícitas y decimales como texto exacto.

El contrato y sus límites se describen en [Lenguajes y ABI](../docs/architecture/D07-languages-abi.md). El acceso COBOL convencional a archivos no representa automáticamente PF/LF Linux/400; los adaptadores de archivos y SQL embebido permanecen pendientes.
