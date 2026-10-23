# Caller COBOL de RPG nativo mediante registros

Compila y ejecuta GnuCOBOL→C generado→RPG nativo; valida sus registros con SDK,
intérprete y DSPF/PRTF. No usa libl400, CALL instalado, jobs, historial o spool.

```sh
export CARGO_TARGET_DIR=/tmp/l400-cobol-rpg-check
bash rpg_frontend/native_example/tests/cobol/check.sh
```

Requiere Rust estable, cc/ar y GnuCOBOL con headers/biblioteca. Usa Cargo offline y
un directorio de fixture nuevo; para repetir elegir otro target o
L400_COBOL_FIXTURE_DIR nuevo. L400_COBOL_COMPILER/INCLUDE/LIBDIR seleccionan un
compilador ya disponible; no se instala nada. En este Cloud:

```sh
PATH=/tmp/linux400-format-tools-20261022/installed/bin:$PATH \
CARGO_HOME=/tmp/linux400-format-cargo-20261022 \
CARGO_TARGET_DIR=/tmp/l400-cobol-rpg-check \
LD_LIBRARY_PATH=/workspace/.linux400-env/sysroot/usr/lib/x86_64-linux-gnu \
COB_CONFIG_DIR=/workspace/.linux400-env/sysroot/usr/share/gnucobol/config \
COB_CFLAGS='-I/workspace/.linux400-env/sysroot/usr/include -fPIC' \
L400_COBOL_COMPILER=/workspace/.linux400-env/sysroot/usr/bin/cobc \
L400_COBOL_INCLUDE=/workspace/.linux400-env/sysroot/usr/include \
L400_COBOL_LIBDIR=/workspace/.linux400-env/sysroot/usr/lib/x86_64-linux-gnu \
bash rpg_frontend/native_example/tests/cobol/check.sh
```

El script genera el header con Program::c_record_header y COPY con RecordBinding;
no repite offsets/IDs en COBOL/C. La salida se compara completa con el intérprete,
y el informe real totaliza9999999899000000.21 en dos páginas. Se verifican errores
sin cambio parcial de salida. Sólo se devuelve la DS elegida; para otros flags
usar la ABI C de argumentos existente. Los valores son texto SDK, no storage
COMP-3/ILE compartido ni un endpoint SQL. El aviso heredado libxml212/209 permanece;
XML/rootfs/ARM64 y el sistema instalado no están calificados.

[Contrato y evidencia D07BI](../../../../docs/architecture/D07BI-cross-language-record-bridge.md).

D07BM recarga referencias de archivo y fuente mediante RecordBuild. `prepare`
emite también los dos manifiestos DDS y la descripción de construcción; check.sh
captura la misma descripción por CLI, la comprueba y compara el header emitido.
El módulo enlazado se genera desde la descripción recargada, sin código F09.
