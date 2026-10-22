# D11N — Consulta LF de ORDAPP calificada en Cloud release, 22/10/2026

Entrada remota `87e6b97ff3cbc4634d83efd527e9fd4528d5bf03`, verificada con fetch
normal y fast-forward en el Cloud existente. D11M `cd00e046` conserva su
calificación anterior; no se adoptaron sus binarios como si incluyeran SEARCH.
Los siete escritores C/CL siguen byte-idénticos a `d143528`. No cambian core
productivo, ABI, CMD, formatos, locks, servicios del host o seguridad.

## Calificación ejecutada en este Cloud

Build userspace release normal con Rust1.99.1, locked/offline, lib/bins/examples,
workspace sin eBPF y jobs1 PASS286,280s. Formato, Clippy release all-targets,
1303Rust,378pruebas offline Python/C-RPC y PTY real PASS. Las378 incluyen los
17contratos SEARCH C/RPC; no se suman otra vez. RC compuesto: core congelado más
doctests, stubs, DDS, smokes, soporte y backup/upgrade PASS4,503s. QEMU instalación
y eBPF opcional no ejecutados; falta bpf-linker. No es aceptación ISO/full/debug.

Nuevo runner reproducible [test_order_search_local.py](../../scripts/test/test_order_search_local.py):
usa SDK precompilado y PostgreSQL local suministrado, crea una base y namespace
nuevos, compila C/CL reales y ejecuta el probe existente sin cambiar sus oráculos.
No instala software, usa Docker ni consulta /proc; controla sólo hijos propios.
La preparación Cloud extrajo paquetes Debian17.11 verificados con metadata
firmada y SHA, en /tmp, sin instalar servicios o cuentas del host. Rust1.99.1
se preparó también en /tmp sin cambiar el default del host. PostgreSQL17.11 de
este ensayo es distinto de PostgreSQL18.6 usado por D11M en Andrex.

- PASS19controles del wrapper,24,449s: preflight compilado7/default y9/with-search,
  importación autenticada y tres reaperturas con artefactos congelados.
- PASS35controles iniciales del probe: tres LF/base/claves,11casos de páginas,
  22nombres duplicados, quoting, inactivos/estados terminales, lookahead20+1,
  AFTER, cursor preexistente, cambios propios y unidad exterior sin COMMIT.
  Cada consulta compara contra SQL del PF y conserva ocho PF/21IDs.
- PASS41controles en cada reapertura de los mismos11casos, sin contarlos como
  capacidades nuevas: orderly, runtime SIGKILL y postmaster SIGKILL/reinicio.
  Peers SO_PEERCRED21839→22033→22064→22105, UID/GID1000 constantes y únicos.
  Postmaster21814→22095; SIGKILL confirmado con salida-9. El runtime se detiene
  antes del corte de DB: no es caída con transacción SQL activa ni corte en vuelo.
- Siete artefactos reales, bytes/modos/SHA idénticos antes/después. No copia SDK
  adicional ni bundle nuevo. La fixture sintética se eliminó después de guardar
  evidencias y cerrar ambos procesos propios.

### Fallo inicial y frontera de los cortes

La primera corrida Rust falló al reiniciar la prueba de persistencia de fuentes:
`Unexpected interactive history entry`. La repetición focalizada pasó y no se
aceptó como arreglo. El fixture cerraba sockets y cortaba el proceso sin observar
el cierre durable del historial. La escritura atómica usa staging no JSON y el
arranque lo rechaza deliberadamente si queda pendiente; ese mecanismo se infiere
del código y el fixture nuevo, sin atribuir un nombre no capturado al fallo inicial.

La prueba Rust ahora observa los dos cierres persistidos antes del SIGKILL,
con timeout y aserción; conserva todos los checks de fuentes/revisión/reinicio.
El runner PG observa también cierres durables antes de cada corte. Se añadió
inventario al diagnóstico de arranque fallido. No se ignoraron archivos,
reparó/adoptó staging, bajó seguridad o alteró el runtime. La segunda corrida
completa PASS1303Rust/Clippy/formato. El crash DURANTE publicación del historial
interactivo sigue pendiente en F09; estos cortes son quiescentes.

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
search_driver. El ejecutable release compilado incluye el nuevo flag y pasó ambos preflight. --install exige NUEVA ORDAPP y conserva instalación parcial;
no migra/adopta un namespace D11M existente. --with-search sin --install sólo
comprueba el kit en disco sin conectarse al runtime.

Ejemplos en un runtime de desarrollo dedicado:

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

## Reproducción y pendientes

```sh
python3 scripts/test/test_order_search_local.py \
  --bin-dir /ruta/al/sdk-release \
  --postgres-bin-dir /ruta/a/postgresql/bin \
  --evidence-dir /ruta/nueva/de/evidencia
```

El runner exige UID normal y directorio de evidencia nuevo, sin adoptar DB/ORDAPP
existentes. Usa sólo socket Unix privado y sin escucha TCP. Registra versión PG,
manifest de siete artefactos, fuentes/metadata del probe y procesos distintos.
En fallo conserva la fixture para diagnóstico; en PASS elimina sólo su raíz temporal.

Las11carreras/18cortes D11M no se repitieron ni recontaron: escritores idénticos.
D11N no añade DSPF/subfile/RPG, búsqueda por prefijo/LIKE, token firmado, retención
completa, checkpoint global o migración. ARM64protegido/RestrictSUIDSGID real,
ISO/full/BPF/ZFS/cgroups/multiUID, Oracle, PG18.6 en este Cloud, LLVM opcional,
powerloss/soak y debug8s D11M no se califican. El código se preserva mediante
GitHub en la WIP/PR17 draft/develop, con cuotas/remoto/SHA revalidados; sin nuevos
bundles repetitivos, force, merge, tags, release, deploy o CI nuevo/manual.
