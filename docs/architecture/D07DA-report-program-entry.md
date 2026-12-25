# D07DA — entrada nativa de informe en proceso

24/10/2026, F07/R09/R10. Continúa el circuito D07CZ sin registrar ni ejecutar
programas instalados. La brecha concreta estaba en la preparación de entrada:
ReportCollector::new sólo comprobaba nombres de header/detail; paginación,
formato total y sumas se validaban después de ejecutar el productor. Además,
el caller debía reunir por separado el snapshot catalogado, préstamo ABI y
cierre del informe. Eso no era un main instalado ni una entrada común del SDK.

## Implementación finita

ReportPlan::validate comprueba el contrato estructural existente sin fabricar
valores o registros. La misma rutina privada valida el layout usado por render:
formatos distintos y presentes, ancho y altura, total para las sumas, targets
únicos, campos decimales de igual escala y cobertura de todos los campos de total.
El conjunto de informes aceptados no cambia: la cobertura de campos total antes
fallaba más tarde en check_values. Se adelanta ese rechazo.

El build default de libl400 sólo compilaba el shim BerkeleyDB al habilitar esa
feature; no incluía adapters/prtf_records_v1.c. Ahora compila ese helper C ABI1
como archivo estático PIC del runtime, con su header y dependencias rerun-if-changed,
C11 y warnings estrictos. Los fixtures enlazan ese archivo del build, sin compilar
otra copia privada del bridge. No se añade una dependencia externa o instalación.
Se verifica además que libl400.a contiene el objeto/símbolo público del helper.
Eso resuelve soporte de enlace; no registra un contexto o ejecuta un ELF final.

ReportCollector::new usa ese preflight antes de prestar un contexto a cualquier
productor. CatalogedPrinter::run_native ofrece la entrada común en proceso para
el snapshot PRTF ya revisado. Prepara el colector, entrega la dirección del
puntero de contexto ABI1 y cierra un PreparedReport sólo si toda la llamada,
registros, renderizado y límites finales tuvieron éxito.

```rust,ignore
let printer = CatalogedPrinter::resolve(&mut session, "ORDAPP/REPORT")?;
let mut report = printer.run_native(&plan, |borrowed_context| {
    // La aplicación posee el runtime del lenguaje. C no necesita init especial.
    // Si se usa COBOL, inicializar/limpiar libcob en este scope cuando corresponda.
    unsafe { producer(borrowed_context) }
})?;
// Únicamente tras un resultado completo y una decisión explícita del caller:
report.submit_cataloged(&mut session, &printer, "QGPL/REPORTQ", key, "ORDERPRT")?;
```

No se hace envío durante el entry ni en Drop. El SDK conserva su intento único
y revalidación de PRTF/OUTQ al envío explícito posterior. El contexto sólo admite
registros, sin sesión, credenciales o capacidad OUTQ. No es nuevo ABI/ILE: se
reutiliza exactamente l400_prtf_records_v1.h, también válido para los escalares
BY REFERENCE de GnuCOBOL. Scope/hilo únicos y sin retener punteros; el caller
sigue siendo responsable del runtime del lenguaje y de su limpieza, incluso
cuando la preparación rechaza la entrada. No se inventan cleanup/retry/reconnect
ni atomicidad compartida con una base de datos.

La validación estructural no garantiza los datos futuros: valores y longitudes,
número de filas/páginas, overflow exacto de acumulados/totales y bytes finales
siguen validándose durante push/finish/render. Un error conocido devuelve Err,
sin informe preparado parcial, aunque el productor ignore un error de callback
o haya emitido registros válidos antes de retornar un estado no cero.

## Frontera de desarrollo y aceptación

La entrada SDK anterior sí es código ejecutable en proceso, probado con los
productores reales C/COBOL y PRTF creado/consultado/admitido por handlers reales
bajo fixture. El control de contexto no está instalado en los programas ELF.
En c400_compiler, cob400_compiler, rpg-compile y el registro del compilador todavía
no existe una selección/configuración PRTF del main ni el enlace de contexto a
Worker/CALL. No se implementa esa activación mediante rutas alternativas.

Faltan definir y enlazar configuración de informe/entrada instalada, dependencias
de archivo/versiones en el programa y uso por el job/terminal real; sus pruebas
instaladas quedan excluidas de esta tanda. Tampoco se implementan WRITE/EXFMT o
ILE generales. El runtime de pantallas DSPF de aplicaciones sigue parcial; no se
presenta un modelo en memoria como dispositivo instalado. El SQL de COBOL tiene
su propio entry previo y no se combina con PRTF suponiendo atomicidad nueva.

F09/cinco archivos y operación denegada intactos. Sin recuperación, Worker/CALL,
writer/impresión, instalación/servicios, cgroups/pools físicos, Db2 real, ISO/ARM64,
cambios host o credenciales. XML no calificado; el aviso histórico libxml de
GnuCOBOL no pertenece a los parsers DDS Rust. TN5250/Code for IBM i siguen futuros
y SLS/TIMI excluidos.
