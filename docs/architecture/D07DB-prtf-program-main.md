# D07DB — configuración y main de programas PRTF

24/10/2026, F07/R09/R10. Cierra el código que faltaba entre configuración,
frontends C/COBOL, main y registro del contexto de informe. Continúa D07DA.
El perfil es PRTFPGM1: productor nativo que retorna por ABI1, header/detalles,
renderizado completo y una admisión explícita. No es WRITE/EXFMT o ILE general.

## Configuración y construcción

`l400::report_spool::program::Config::new` recibe un CompiledFile PRTF real,
ReportPlan válido, símbolo de entrada, OUTQ calificada y nombre de salida.
`encode` produce el JSON que se guarda como miembro SRC. Incluye version1,
entry, definition (manifiesto L400FMTFILE1 completo), layout (lines, columns,
header, detail, total, sums con source/target), outq y name. No contiene KEY,
identidad, credenciales, descriptor, endpoint ni autoridades. Hasta65536 bytes;
campos desconocidos, versión, fuentes/modelos/nombres inválidos se rechazan.

```text
CRTPGM PGM(ORDAPP/PRINT) SRCFILE(ORDAPP/CSRC) SRCMBR(PRINT) RPTSRCFILE(ORDAPP/CONFIGSRC) RPTSRCMBR(SETUP)
CRTCBLPGM PGM(ORDAPP/CBLPRINT) SRCFILE(ORDAPP/CBLSRC) SRCMBR(PRINT) RPTSRCFILE(ORDAPP/CONFIGSRC) RPTSRCMBR(SETUP)
```

Los nuevos parámetros se requieren juntos, para C o COBOL libre. Usan el lector
SRC y autoridades existentes. El servicio captura referencia/ID/hash del miembro
y hash de configuración canónica en el manifiesto del programa, revalida la
fuente y su acceso antes de publicar y entrega un report.json privado al frontend.
El transporte de configuración está implementado; no se ejecuta el worker aquí.
No se añaden permisos, identidades ni nuevas opciones de toolchain administrativa.
CMD96 requiere el bootstrap normal revisado en un sistema instalado anterior.

Los frontends c400c/cob400c aceptan `--prtf-config ARCHIVO` en modo artifact-only,
como el worker actual. Rechazan módulos, includes/link adicionales y mezcla SQL; *NONE no activa SQL.
COBOL debe ser free. El builder común crea, sin sobrescribir, snapshot de fuente,
configuración, header.h/detail.h (prefix hdr/dtl), copybooks HDR/DTL y headers ABI.
Compila la función productora, comprueba el símbolo configurado y enlaza main con
el runtime. Una definición C incompatible con el prototipo ABI1 se rechaza por
el compilador; no se adivinan nombres GnuCOBOL. No se admite otro main del fuente.
La salida es ELF nativo validado; el frontend no asigna metadata ni instala.

La entrada es `int symbol(const l400_prtf_context_v1 *const *context)` en C,
o función GnuCOBOL con LINKAGE/BY REFERENCE del puntero de contexto y retorno.
Sólo registros cruzan ese contexto. Inicializadores/setters de bindings deben
comprobarse. La función debe regresar y no retener el contexto. Se generan
bindings para header/detalles; los totales los calcula el renderer existente.

## Main y contexto de job

El main lleva la configuración embebida y exige exactamente un argumento:
clave explícita de envío,1..128 bytes ASCII gráficos, sin espacios. Un operador usaría esa
clave como el único PARM del programa. No hay clave fija/regeneración/retry.
No se ejecutó CALL ni este main como programa instalado en esta tanda.

`l400_prtf_program_run_v1` valida spans/configuración/clave, exige el FD de job
heredado y usa execute_inherited_command con su mutex/sesión existente. No abre
socket, sesión nueva o base de datos ni acepta identidades/endpoint de config.
Antes del productor lee L400DSPPRT con autoridades actuales y exige igualdad
exacta del manifiesto compilado. La referencia de build fija nombre/contenido;
el ID del objeto se captura al entrar y se revalida con su digest en L400PRTF.
No se confunde ese pin de contenido con un registro general de dependencias.

El main C llama la función por el contexto prestado. El adaptador COBOL inicia
y limpia libcob dentro de ese préstamo; error de productor, callback o cleanup
impide la salida. CPF pendiente tampoco se convierte en éxito. Sólo después de
finish se envía L400PRTF con OUTQ/key/name configurados. Se conserva el recibo
estricto y la autoridad OUTQ existente. Una respuesta incierta no genera replay;
no se promete rollback de otros efectos del productor o atomicidad SQL/PF/spool.
El main conserva el retorno CPF estándar existente del runtime.

## Defectos cerrados en esta tanda

Las pruebas ampliadas detectaron dos rechazos ausentes: límite de configuración
en la llamada Rust directa y versión de respuesta del transporte. Ambos se
corrigieron y sus casos pasan. Una comprobación de parche impidió aplicar el
primer intento; se inspeccionó el estado antes de corregir, sin duplicar procesos.
También se reprodujo con el frontend el fallo al elegir entry=result: el nombre
quedaba oculto por una variable del main. Ahora el generador usa identificadores
reservados l400_ y un puntero de función global; result/configuration compilan.
Una firma C incompatible se rechaza con diagnóstico de conflicting types.
Se acepta el default F4 SQLPREFIX(*NONE) en COBOL, sin combinar perfiles SQL.

## Calificación y frontera

PASS60 pruebas Rust distintas/14 nuevas; Clippy estricto runtime/frontends,
rustfmt, check TUI/binario y builds GNU aprobados. Los dos fallos históricos y
la reproducción de compilación quedan conservados; cierre actual sin fallos.

Fixtures ejecutan la función productora del mismo objeto que se enlaza con el
main generado, mediante el adaptador en proceso y handlers reales de catálogo
/spool. Compilan también ambos frontends en artifact-only. Los ELF main se
inspeccionan, nunca se ejecutan. Se verifica informe de4 filas/2 páginas y total
9007199254740992.20, con registro/lectura de spool en root privado.

La configuración/main/ABI/export/frontends/transporte desde SRC quedan escritos.
Quedan pendientes la ejecución instalada del worker/CALL y el uso real del canal
heredado, bootstrap/paquetes con este runtime y las pruebas del perfil físico.
RPG conserva su adaptador interpretado anterior: no se atribuye este main C/COBOL
a RPG nativo. Tampoco se añade combinación de SQL/archivo/reportes o ABI general.
GNU local no certifica Alpine/musl, ARM64, full ni ISO. El aviso libxml existente
de GnuCOBOL se conserva y XML no está validado.

No se modifican/ejecutan F09 ni sus cinco archivos, ni ensayo equivalente.
No servicios/instalación/activación, cambios host, permisos adicionales, Db2 real,
pools físicos, SLS/TIMI o funciones futuras TN5250/Code for IBM i. Sin Worker/CALL
en pruebas, impresión física, merge/tags/Actions ni backups Space.
