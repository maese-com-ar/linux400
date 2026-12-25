# Caso nativo COBOL / DSPF / PRTF

Requiere Rust estable y GnuCOBOL 3.2 con sus headers/biblioteca disponibles. No
instala herramientas ni usa cob400c/CALL, jobs, historial, terminal o spool.

```sh
export CARGO_TARGET_DIR=/tmp/l400-cobol-record-check
bash format_file/tests/cobol/check.sh
```

Cargo usa `--offline`: las dependencias son los cuatro crates locales existentes.
El script crea un directorio nuevo `cobol-record-fixture`; rehúsa sobrescribirlo.
Para otra ejecución usar un target nuevo o `L400_COBOL_FIXTURE_DIR` nuevo. Compila
Rust, genera copybooks/headers, compara CLI con API, compila COBOL y C con warnings
como errores, ejecuta el consumidor nativo y valida/renderiza sus buffers en Rust.
Las bibliotecas nativas de enlace son las emitidas por Rust en Linux x86_64;
revisarlas antes de usar otro destino.

En el Cloud guardado se utilizó el toolchain privado ya existente:

```sh
export PATH=/tmp/linux400-format-tools-20261022/installed/bin:$PATH
export CARGO_HOME=/tmp/linux400-format-cargo-20261022
export CARGO_TARGET_DIR=/tmp/l400-cobol-record-cloud-check
LD_LIBRARY_PATH=/workspace/.linux400-env/sysroot/usr/lib/x86_64-linux-gnu \
COB_CONFIG_DIR=/workspace/.linux400-env/sysroot/usr/share/gnucobol/config \
COB_CFLAGS='-I/workspace/.linux400-env/sysroot/usr/include -fPIC' \
L400_COBOL_COMPILER=/workspace/.linux400-env/sysroot/usr/bin/cobc \
L400_COBOL_INCLUDE=/workspace/.linux400-env/sysroot/usr/include \
L400_COBOL_LIBDIR=/workspace/.linux400-env/sysroot/usr/lib/x86_64-linux-gnu \
bash format_file/tests/cobol/check.sh
```

La biblioteca privada emite `Warning: program compiled against libxml 212 using
older 209`. Se conserva el aviso: el caso de memoria/cálculo pasó, XML no se prueba
y no se modificaron bibliotecas del host. La calificación es GnuCOBOL 3.2/glibc/
x86_64, sin equivalencia a rootfs, ABI ILE o ejecución instalada.

[Contrato y resultados](../../../docs/architecture/D07AR-cobol-format-bindings.md).
