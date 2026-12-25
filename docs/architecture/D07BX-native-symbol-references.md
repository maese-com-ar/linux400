# D07BX — referencias de símbolos nativos entre lenguajes

## Requisito y componente elegido

R08 y F07 del plan original piden referencias cruzadas, módulos/binding y
registro de dependencias. D07BU/BV cubren referencias SQL/I/O de un buffer RPG;
D07BW cubre depuración visual pura. No existía un índice independiente que
relacionara símbolos externos de unidades nativas C/COBOL/RPG. Los constructores
C/COBOL instalados dependen de libl400; no se extrae ni ejecuta ese circuito.
Tampoco existe un parser general de llamadas C para reutilizar sin inventarlo.

source_tools::native_refs y native-xref aportan un componente separable: índice
de candidatos por nombres externos exactos a partir de observaciones explícitas
de GNU readelf. El parser ELF y los compiladores existentes producen esas
observaciones; no se escribe otro parser binario o de lenguajes. Se reutiliza la
fixture C/COBOL→adaptador de registros→RPG nativo ya publicada en D07BI.
El componente sirve para inspeccionar las dependencias observadas entre objetos;
no reemplaza referencias de fuente, linker ni catálogo instalado.

## Contrato L400-NATIVE-XREF1

Cada unidad tiene etiqueta local explícita, lenguaje declarado por el caller y
texto ASCII de un solo objeto relocatable. El producto no ejecuta readelf,
compiladores u objetos, ni abre rutas inferidas del texto. La CLI abre únicamente
los archivos de observación indicados. Estos textos pueden ser editados: aceptar
su estructura no demuestra que procedan del objeto, compilador o lenguaje dicho.

```sh
LC_ALL=C readelf -h -s -W --sym-base=16 --no-demangle caller.o > caller.readelf
LC_ALL=C readelf -h -s -W --sym-base=16 --no-demangle bridge.o > bridge.readelf
LC_ALL=C readelf -h -s -W --sym-base=16 --no-demangle rpg.o > rpg.readelf
cargo run --locked --offline --manifest-path source_tools/Cargo.toml --bin native-xref -- \
  --unit COBOL cobol caller.readelf --unit BRIDGE c bridge.readelf \
  --unit RPG rpg rpg.readelf --root COBOL
```

GNU readelf documenta el encabezado ELF, la tabla de símbolos, las líneas anchas
y la base hexadecimal de tamaños. GNU nm documenta clases distintas para símbolos
weak, common, unique e indirectos. Se consultaron sus fuentes primarias:
[readelf](https://sourceware.org/binutils/docs/binutils/readelf.html) y
[nm](https://sourceware.org/binutils/docs/binutils/nm.html). Se probó GNU binutils2.44.
Los límites y las decisiones conservadoras siguientes son contrato de este
componente; no se atribuyen a GNU ni a semántica completa de IBM i.

| Observación | Resultado |
| --- | --- |
| Import GLOBAL ordinario y una definición GLOBAL ordinaria exacta | UniqueCandidate(etiqueta). Sólo candidato por nombre. |
| Ninguna definición provista | Missing, sin buscar bibliotecas del sistema. |
| Varias definiciones fuertes ordinarias | Ambiguous, sin elegir por orden. |
| Definición weak/common/unique/IFUNC u otra especial | NeedsLinker; no aplicar precedencias implícitas. |
| Import weak | WeakReference, incluso sin candidato; no tratarlo como dependencia obligatoria. |
| Nombre con mayúsculas, sufijo de versión o mangling | Se conserva exacto, sin plegar, demangling ni equivalencias. |
| Etiqueta duplicada o clase/endian/máquina diferentes | Rechazar el conjunto completo. |

Los símbolos locales se cuentan y se excluyen de las relaciones externas; nombres
FILE locales pueden contener espacios. Definiciones conservan tipo, binding,
visibilidad y sección. Coincidencia de nombre/arquitectura no verifica firma,
tipos, tamaños, calling convention, OS ABI, autoridad o compatibilidad de enlace.
No se ocultan imports de libc/libcob/Rust ni se presume que están disponibles.

Index::reachable_candidates recorre sólo aristas UniqueCandidate, termina ante
ciclos y conserva una frontera explícita de imports sin candidato único.
Es un recorrido entre unidades, no un grafo de llamadas ejecutadas: puede incluir
símbolos de datos, código no usado y dependencias sin relocalización comprobada.
No resuelve selección de archivos .a, COMDAT, LTO, descarte de secciones,
versionado dinámico, bibliotecas compartidas o activación ILE.

El informe tiene UNIT/DEF/REF, cobertura global y, con --root, REACHABLE/FRONTIER.
--symbol filtra exactamente DEF/REF; no reduce el conjunto ni la cobertura global,
y la frontera de --root sigue completa. Lenguajes c/cl/cobol/rpg son etiquetas
expresas; CL no fue compilado en la fixture nueva. NO_OBSERVED_EXTERNAL_IMPORTS
significa únicamente que esa tabla no contiene imports externos observados.

Límites: 32 unidades, 2MiB por texto, 8MiB agregados, 65536 filas totales,
1024 bytes por nombre y 8MiB por informe completo, incluida la frontera. Una sola
.symtab completa, cuenta/filas consecutivas, un encabezado ELF y REL son obligatorios.
Se rechazan tablas ausentes/stripped/truncadas, archivos múltiples/archives,
.dynsym, formatos desconocidos, nombres recortados/no ASCII y entradas malformadas.
No se convierte una tabla inválida en una afirmación de ausencia de dependencias.
Errores de entrada/consulta/presupuesto terminan con exit2 antes de emitir stdout;
un error de escritura de stdout puede dejar bytes ya entregados al consumidor.

## Verificación reproducible y resultados

```sh
cargo test --locked --offline --manifest-path source_tools/Cargo.toml
cargo clippy --locked --offline --manifest-path source_tools/Cargo.toml --all-targets -- -D warnings
cargo fmt --manifest-path source_tools/Cargo.toml -- --check
bash source_tools/tests/native_objects/check.sh
```

El último comando requiere target propio absoluto, compiladores C/GnuCOBOL,
readelf, Rust/Cargo y dependencias bloqueadas ya disponibles. No instala nada ni
busca endpoints. La carpeta de fixture debe no existir; si existe se requiere
inspeccionar su resultado antes de repetir. En este Cloud se usaron C11, GnuCOBOL3.2,
Rust1.99.1 y binutils2.44, con GnuCOBOL privado existente. Su warning libxml212/209
se conserva; XML no está calificado y no se cambiaron bibliotecas del host.

PASS: 60 pruebas Rust de source_tools, 13 nuevas, Clippy all-targets -D warnings
y formato. Casos: candidatos multilenguaje/transitivos/ciclos, nombres exactos,
versiones y visibilidad, ambigüedad, weak/common/unique/IFUNC, arquitectura,
observaciones incompletas/malformadas, límites y CLI sin salida parcial en error.
La prueba de presupuesto demuestra que agregar frontera puede exceder 8MiB aunque
el listado básico entre, y verifica rechazo antes de entregar el informe.

Integración real acotada: la fixture existente ejecutó GnuCOBOL→C→RPG nativo,
13 comprobaciones C, paridad de registros y 2 páginas DSPF/PRTF, QTY10000000001 y
NET9999999899000000.21. Se observaron caller.o, bridge.o y el objeto compilado del
mismo módulo RPG emitido. Cargo identifica expresamente la rlib de destino,
sin elegir arbitrariamente una variante de build-dependency del glob.

El índice nuevo detectó COBOL/rpg_record_transform→BRIDGE y
BRIDGE/ordline_invoke→RPG, alcanzó las tres unidades y mantuvo la frontera de
runtime como Missing. Omitir RPG dejó ordline_invoke sin proveedor; declarar el
mismo proveedor RPG como OTHER produjo Ambiguous(OTHER,RPG). No se usaron mocks
de símbolos para esa integración. La ejecución del caller demuestra únicamente
la fixture de ABI ya definida; la coincidencia del índice no certifica ABI general.

Durante la revisión se corrigieron advertencias Clippy, el límite de salida con
frontera y una aserción inicial que probaba una CLI vacía en vez de un proveedor
omitido. Se revalidaron las aserciones con los objetos existentes; el caller
completo no se repitió sin cambios. No quedan fallos abiertos de esta calificación.
Las suites frontend205/native50 sin cambios no se recontaron como pruebas nuevas.

## Estado de R08/G07 y próximos límites

Cubre el índice y consulta de candidatos de símbolos entre observaciones nativas
explícitas. Junto a referencias RPG y debugger anteriores, R08 sigue parcial:
faltan referencias de fuente externas/prototipos entre lenguajes, resolución de
programas/servicios/versiones instalados, autoridad/procedencia y enlace al editor
con revisión compilada. También faltan entrada/driver SEU de depuración y contratos
de depuración nativa/SQL/I/O. Un grafo de símbolos no implementa esos contratos.

G07, ISO/full, ARM64, terminal/runtime instalado, PF/LF persistente y motor Db2 no
se ejecutaron ni se aceptaron aquí. F09/cinco archivos quedan intactos y excluidos,
sin operación equivalente; las partes instaladas que lo usan siguen bloqueadas.
No todo el desarrollo pendiente depende de F09. Fuentes DDS antes denegadas no se
reintentaron, SLS/TIMI siguen excluidos y Db2 es objetivo pendiente, no opcional.
