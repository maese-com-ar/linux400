# D07CV — COBSQL2 en cob400c, worker y opciones PDM/SEU

## Recorrido implementado

R09/F07 requiere integrar COBOL SQL con las herramientas de fuentes y contratos
compartidos. D07CU entregaba solamente un archivo nativo separado del frontend
cob400c. Ahora el productor común vive en `rpg_frontend::native_cobol`; conserva
la CLI previa y compila también un módulo único ELF ET_REL que combina el cuerpo
GnuCOBOL PIC y su puente C. El archivo .a no se hace pasar por relocatable.
Se verifican el símbolo de entrada y el puente en el objeto combinado.

`cob400c --module --sql-prefix CSQL --input fuente.cob --output nuevo.o`
usando `L400_TOOLCHAIN_ARTIFACT_ONLY=1` produce bytes ordinarios. Se mantiene
la publicación sin reemplazo del frontend. No se ejecuta el resultado, no se
asignan metadatos de catálogo por esta CLI y no se instala otra herramienta.
COBC/CC/AR/NM siguen siendo herramientas existentes configuradas explícitamente;
las rutas relativas con directorio se resuelven desde el caller.

El comando existente admite:

```
CRTCBLMOD MODULE(QGPL/HELPER) SRCFILE(QGPL/QCBLSRC) SRCMBR(HELPER)
          SRCFMT(*FREE) SQLPREFIX(CSQL) REPLACE(*YES)
```

SQLPREFIX es explícito, por defecto *NONE, restringido a CRTCBLMOD. El worker
conserva el control de fuentes, versiones, autoridad, importación de bytes y
publicación existente. Transporta `--sql-prefix` sin shell y registra el perfil
COBSQL2 y el prefijo junto al snapshot del fuente. La metadata de comandos sube
al esquema90: requiere sincronización administrativa antes de usar el sistema
instalado, que no se ejecuta en esta tanda.

El registro distingue módulos con contexto prestado de módulos GnuCOBOL
ordinarios. Sólo acepta la pareja completa perfil/prefijo, fuente free y un
único snapshot; rechaza su enlace automático como dependencia de un programa
ordinario. No inventa una ABI ILE ni un proveedor de contexto implícito.

PDM y SEU abren con **Ctrl+F4** el formulario de compilación de módulo COBSQL2
para un miembro COBOL seleccionado. El namespace CSQL se puede editar en el
formulario. F4 y F14 conservan su selección previa de compilador; no se infiere
un dialecto o autorización de una extensión SQLCBL o del texto del fuente. Shift+F4 conserva su traducción previa a F16. El
formulario mantiene las comprobaciones existentes de revisión y metadata.

## Contrato y frontera pendiente

El módulo mantiene exactamente COBSQL2 y el contexto C ABI1 de D07BL/D07CU:
entrada por dirección de puntero al contexto prestado, callback por valor,
registros L400TXT1, mismo hilo, sin retener punteros. El caller debe inicializar
libcob y suministrar una Session/Driver compatible. No se añaden conexiones,
commit, rollback, cierre o reintentos automáticos.

**El programa COBOL SQL instalado sigue requiriendo desarrollo.**
`sql_session::Driver` no tiene un adaptador a la sesión autenticada del job.
El runtime PostgreSQL tiene conexión por job y SQL simple, pero eso no es aún
el contrato parametrizado, de resultados/SQLSTATE y cursores que requiere el
contexto COBSQL2. No se sustituyó por otra conexión libpq ni por concatenación
de literales, ni se convirtió un módulo en *PGM sin ese caller.
SQLPREFIX sobre CRTCBLPGM falla explícitamente. La integración de módulos se
cierra en código; no equivale al recorrido completo de programa SQL instalado.

## Validación y límites

Las pruebas aisladas ejecutan el frontend artifact-only y un caller C propio
sobre el módulo real, con GnuCOBOL y C existentes; SQL usa un callback sintético.
Se comprueban decimal exacto, rechazo de contrato/ABI distintos, opciones,
salidas existentes y compilador fallido. El worker y la interfaz se prueban por
contratos/modelos puros; no se ejecuta Toolchain::run ni publicación instalada.
PASS33 pruebas distintas:5 del frontend cob400c,8 del contrato de compilador,
4 del registro de módulo,7 de opciones/teclado PDM/SEU,1 de formato SEU y8
regresiones del productor .a. Incluyen12 pruebas nuevas, sin sumar repeticiones.
Clippy con -D warnings para l400/lib, cob400c/all-targets, os400-tui/lib y el
frontend/all-targets; rustfmt de los Rust modificados. No es una nueva calificación
completa del producto. El ensayo del acceso de teclado falló primero por usar la
tecla reservada y pasó después con Ctrl+F4; se conserva el antes/después.
Los resultados y comandos exactos se registran en el recibo D07CV de Cloud.

No se ejecutan F09, sus cinco archivos pendientes ni operaciones equivalentes,
worker instalado, CALL, servicios, permisos del host o aceptación interactiva.
SQL real/Db2, instalación, ISO/full y ARM64 permanecen sin calificar. Se conserva
el aviso libxml212/209; XML no calificado. No se amplía el grupo musl cerrado.
Code for IBM i y TN5250 siguen futuros diferidos; SLS/TIMI excluidos.
