# D11N — Búsqueda LF de ORDAPP implementada, sin calificar22/10/2026

Base D11M cd00e0460acd79e94c3df19f97d79e71d5627b57 publicada y conservada con
bundle/SDK/evidencias independientes. Este incremento cambia el instalador y
añade búsqueda C/CL; no hereda la calificación de sus nuevos artefactos. Los siete
fuentes de escritores D11G/H/I quedan exactos respecto de d143528. Sin cambios
core/ABI/CMD/protocolo/Cargo/locks, permisos, servicios, seguridad o credenciales.
LCC mantiene la franja pesada: no compiladores ni integración en este bloque.

## Contrato funcional

FINDRUN conduce SEARCH mediante el CALL C/CL existente. Ambos requieren runtime
configurado; no abren archivos locales ni ofrecen fallback SQL/PF. Se usa L400RCD
con cursor propio OASEARCH, MODE(*INPUT), SETLL/SETGT y READE del motor existente.

| TYPE / clave exacta | LF / PF compartido | Orden de clave nativa | Campos devueltos |
| --- | --- | --- | --- |
| C / NAME ASCII1–64 | CUSTNAME / CUSTOMER | NAME,CID | id,name,active,rev |
| A / NAME ASCII1–64 | ARTNAME / ARTICLES | NAME,SKU | id,name,price,active,rev |
| O / CID | ORDCUST / ORDHDR | CID,OID | id,cid,rev,net,lines,state |

No es búsqueda por prefijo, LIKE, selección por RRN o pantalla DSPF/subfile.
Los nombres duplicados conservan cada ID; se incluyen maestros inactivos y pedidos
OPEN/CANCELED/CLOSED. Nombres/IDs y aritmética tienen los límites ya definidos por
el kit. Se validan estructura, STATUS00/10, campos no NULL, RRN positivo, ID/grupo,
revisión, dinero exacto y estados/cantidad de líneas; no se audita toda la historia
cabecera-detalle-stock por mostrar una cabecera.

LIMIT canónico1–20. AFTER vacío posiciona SETLL con clave parcial de grupo;
AFTER ID posiciona SETGT con clave completa. Es un límite exclusivo tipado, no
un token criptográfico ni prueba de que ese ID todavía exista. El orden/igualdad
los define el LF/backend; el cliente no impone strcmp para ordenar ni otra colación.
Una lectura adicional determina MORE; el token es el último ID emitido. No se
pierde la fila de lookahead entre páginas de datos sin cambios.

Cada fila sale como ORDSEARCH_ROW JSON; el cierre ORDSEARCH_PAGE JSON contiene
TYPE/key/count/more/after. Precios/netos/revisiones son strings canónicos, dinero
sin float. Se almacenan como máximo21 filas en memoria; nada de la página se emite
antes de validar las lecturas y CLOSE. No se presenta esto como un snapshot de
negocio entre filas/páginas: lecturas concurrentes siguen la semántica de la unidad
del llamador. Antes de modificar se debe volver a validar la revisión en el escritor.

No STRCMTCTL/COMMIT/ROLLBACK, escritura de registros o actualización de stock en
SEARCH. Conserva unidad/overrides del llamador y sus reglas de autoridad nativas.
No constituye un nuevo límite de seguridad ni ignora un OVRDBF autorizado. Si
OPEN falla no adopta/cierra un cursor anterior; tras OPEN confirmado cierra el
propio una vez y conserva CPF primario aunque falle cleanup. Un OPEN/CLOSE
incierto se informa y no se reintenta ni se infiere ownership/cierre.

## Instalación y ayuda

--with-search selecciona nueve fuentes (4C/5CL) y añade tres LF más dos PGM:
21objetos frente a16 del kit predeterminado. El modo predeterminado conserva sus
siete fuentes/ocho PF y escrituras existentes; el JSON declara with_search y
search_driver. La ayuda fuente del instalador incluye el nuevo flag; aún no se
compiló ese ejecutable. --install exige NUEVA ORDAPP y conserva instalación parcial;
no migra/adopta un namespace D11M existente. --with-search sin --install sólo
comprueba el kit en disco cuando se compile el nuevo instalador.

Ejemplos previstos DESPUÉS de compilar/calificar este candidato:

```text
l400-order-entry-demo --source-dir examples/order_entry --with-search
l400-order-entry-demo --source-dir examples/order_entry --with-search --install
CALL PGM(ORDAPP/FINDRUN) PARM(C 'Reference customer one' '' 10)
CALL PGM(ORDAPP/FINDRUN) PARM(A 'Reference nut' '' 10)
CALL PGM(ORDAPP/FINDRUN) PARM(O C1 '' 10)
CALL PGM(ORDAPP/FINDRUN) PARM(O C1 O1 10)
```

KEY tiene LEN64, AFTER LEN10, TYPE LEN1, LIMIT LEN2 en el driver CL; el binding
CL existente rechaza argumentos que exceden su ancho. C acepta padding final.
No se registró un CMD nuevo ni se declara integración F4/menús/pantallas/RPG.

## Chequeos ejecutados y preparados

PASS22 casos Python puros de contrato/protocolo en0,004s y48 de evidencia/candidato
en0,169s. Los48 preservan exactamente los siete escritores y exigen que el guard
rechace d143528 como candidato de producto para esta extensión: hace falta un
nuevo SHA completo al calificar, no adoptar el SDK D11M como si contuviera SEARCH.
PASS cuatro guards/help del probe: modo obligatorio, modos incompatibles, evidence
existente conservada antes de abrir Session y --help. AST de cinco scripts, fuentes
UTF-8/1–30000bytes/sin NUL y formato Rust/diff PASS. Son chequeos offline;
no ejecutan SEARCH, instalador Rust, compilador CL o índices PostgreSQL.

17 contratos C/RPC están preparados en test_order_search_contract.py, NO ejecutados:
compilan un DSO al correr ese módulo. Cubren límite20+lookahead, duplicados, quoting,
AFTER, EOF/status/filas inválidos, ausencia de runtime, cursor preexistente y
fallos OPEN/READ/CLOSE preservando CPF/sin resultados parciales. No ejecutar discovery
general mientras otra tarea tenga la franja: incluiría esos compiladores.

Probe test_order_search_database.py preparado, NO ejecutado. Se conecta a runtime
aislado ya instalado con --with-search; --prepare-fixture exige kit inicial nuevo.
Comprueba DSPFD LF/base/claves ascendentes y conserva metadata en reaperturas.
Crea mediante escritores existentes22 clientes con mismo nombre y claves distintas,
artículos/recepciones/pedidos/estados. Compara LF nativo con SQL del PF usando el
orden real, páginas20+lookahead/continuación, quoting, filas inactivas/terminales,
lectura de cambios propios sin terminar la unidad y cursor del llamador. Snapshot
de ocho PF/21 IDs antes/después de cada consulta. --verify-restart sólo lee,
exige PASS previo/mismo contrato/fuentes y peer nuevo respecto de toda la historia.
No prueba por sí solo un SDK congelado ni checkpoint global.

Próximo gate coordinado: build userspace release/instalador y contratos C17/CL;
preflight default7 y opcional9; fixture PG nuevo y probe completo, tres reaperturas
en peers distintos con artefactos congelados; corregir lo demostrado y repetir
lo afectado; gates Rust l400/clc/TUI, Clippy, offline y RC según el cambio. No push
hasta controles obligatorios. La limitación debug8s D11M y la aceptación ISO/full/
ARM64/multiUID/Oracle/RPG/DSPF/PRTF/recovery global siguen separadas y pendientes.

Respaldo/chequeos ligeros en el punto D11B/integration-9b20aaf/
d11n-20261022T-lf-search; D11N-checkpoint.json registra commit/bundle recuperable.
