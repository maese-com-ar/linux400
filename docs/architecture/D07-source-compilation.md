# Compilación de miembros de fuente

## Operación

El servicio compila miembros SRC y publica objetos `*PGM`. PDM y SEU utilizan la misma interfaz que la línea de comandos.

| Comando | Fuente | Compilador |
| --- | --- | --- |
| `CRTPGM` | C | `c400c` |
| `CRTCLPGM` | CL | `clc` |
| `CRTCBLPGM` | COBOL | `cob400c` y GnuCOBOL |

`CRTPGM` desde fuente C es una extensión de Linux/400. No representa el enlace de módulos de IBM i.

```text
CRTCLPGM PGM(QGPL/PROCESO) SRCFILE(QGPL/QCLSRC) SRCMBR(PROCESO)
CRTCBLPGM PGM(QGPL/VENTAS) SRCFILE(QGPL/QCBLSRC) SRCMBR(VENTAS) SRCFMT(*FIXED)
CRTPGM PGM(QGPL/UTILIDAD) SRCFILE(QGPL/QCSRC) SRCMBR(UTILIDAD) REPLACE(*YES)
```

PGM, SRCFILE y SRCMBR son obligatorios. REPLACE admite `*NO` —predeterminado— o `*YES`. TEXT establece la descripción. SRCFMT se aplica sólo a COBOL y admite `*FREE` —predeterminado— o `*FIXED`. OUTPUT(*NONE|*PRINT) permite un listado retenido; *PRINT exige OUTQ(LIB/OUTQ) explícita. Ver [D07C](D07C-compiler-listings.md). INCSRCFILE/INCSRCMBR seleccionan inputs SRC para C/COBOL según [D07D](D07D-cataloged-compile-inputs.md). Las opciones restantes se rechazan.

F14 en SEU guarda y compila el miembro. F14 en PDM compila la versión guardada. Ambas acciones solicitan reemplazo del programa existente; la publicación ocurre únicamente después de una compilación satisfactoria.

## Autoridad y publicación

Se requiere `*USE` sobre la fuente, `*CHANGE` sobre la biblioteca de destino y `*ALL` sobre un programa que deba reemplazarse. La compilación no puede sustituir un archivo de datos, un archivo fuente ni otro tipo de objeto. QTEMP conserva el ámbito del job.

El compilador recibe una copia de la fuente fuera del catálogo privado. El servicio importa únicamente los bytes de un archivo regular ELF, asigna la metadata y registra la publicación en el journal. Los objetos nuevos pertenecen al perfil autenticado y excluyen a `*PUBLIC`. El reemplazo conserva propietario y autoridades existentes. Un error de compilación conserva la generación anterior.

El worker recibe `L400_TOOLCHAIN_ARTIFACT_ONLY=1` en su entorno mínimo.
C/CL/COBOL sólo generan ELF en ese modo; no catalogan ni generan IDs/manifests
sobre su salida temporal. El daemon ignora xattrs del compilador y asigna toda
metadata final tras validar bytes/archivo y autoridad. Así no requiere acceso
del worker a dispositivos de entropía o al catálogo privado para metadata
que iba a descartarse. La variable no es credencial ni otorga autoridad.
Valor ausente o distinto de1 conserva catalogación estricta standalone;
no se cambia a raw después de un error ni se ignoran errores de publicación.
El argumento CLI de compiladores configurados permanece igual; herramientas
externas pueden adoptar el mismo modo de salida definido por D07. UID/GID,
grupos vacíos, NNP, descriptores cerrados y límites del worker permanecen.

El servicio mantiene el bloqueo de catálogo durante la operación. La fuente, las autoridades y el destino quedan estables respecto de otros clientes del servicio. Las operaciones concurrentes incompatibles reciben el diagnóstico de catálogo ocupado. La compilación no participa en COMMIT o ROLLBACK de datos.

## Configuración

El administrador habilita la función con `l400-runtime --toolchain-config archivo.json`:

```json
{
  "library_directory": "/opt/l400/lib",
  "c": "/opt/l400/bin/c400c",
  "cl": "/opt/l400/bin/clc",
  "cobol": "/opt/l400/bin/cob400c"
}
```

La biblioteca estática `libl400.a` es obligatoria. Se pueden omitir compiladores no instalados. Los compiladores y sus dependencias deben estar disponibles para el UID de ejecución. El archivo de configuración pertenece al usuario del servicio y no admite escritura de grupo ni pública. En un servicio root, los ejecutables, bibliotecas y directorios configurados deben estar controlados por root.

El proceso compilador utiliza el UID/GID del cliente y un entorno mínimo. Cuando el cliente es root, utiliza la cuenta `nobody`. El servicio privilegiado elimina grupos suplementarios, impide adquirir nuevos privilegios y cierra los descriptores heredados al ejecutar el compilador. Un servicio sin privilegios sólo compila para su propio UID; este modo no constituye aislamiento entre cuentas.

Cada compilación dispone de 30 segundos de tiempo total, 20 segundos de CPU por proceso, 2 GiB de espacio de direcciones por proceso y 128 MiB por archivo. La salida importada no supera 128 MiB. Los diagnósticos se limitan a 128 KiB antes de su conversión a texto. La cancelación termina el grupo de procesos. Estos límites no equivalen a un sandbox de procesos hostiles; la calificación mediante cgroups y la integración del perfil completo continúan pendientes.

Las medidas de ejecución utilizan los contratos Linux de [close_range](https://www.man7.org/linux/man-pages/man2/close_range.2.html) y [no_new_privs](https://www.kernel.org/doc/html/v4.16/userspace-api/no_new_privs.html).

## Verificación y alcance pendiente

`test_service_compilation.py` utiliza los compiladores reales y las pantallas PDM/SEU. Comprueba errores, reemplazo, autoridades, integridad y persistencia. `test_compiler_identity.py` verifica por separado la frontera de credenciales mediante un compilador controlado dentro de un contenedor sin red.

CALL conserva el job entre ejecutables conforme a [Llamadas a programas](D07-program-calls.md). Permanecen pendientes dependencias completas desde miembros (selección explícita en D07D), listados IBM/depuración, dependencias de compilación, enlace de módulos y service programs, RPG y depuración. La evidencia de esta función no cierra G07 ni la calificación de la distribución.

La configuración administrativa del toolchain mantiene límite65536 bytes
aplicado también al stream leído antes de parsear; whitespace JSON extra o
crecimiento posterior a fstat no amplía el límite. Sus reglas de confianza y
permisos no cambian.

Listados de fuente/diagnósticos retenidos y requisito de recompilar CL: [D07C](D07C-compiler-listings.md). La publicación del programa y la admisión del listado tienen resultados separados.
