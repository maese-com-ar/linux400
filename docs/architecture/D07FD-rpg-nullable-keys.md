# D07FD — claves nullable del perfil RPG

RPGREC1 admite ahora claves CHAR/DEC nullable y prefijos de componentes en
CHAIN, SETLL y READE. Conserva el esquema completo de OPEN, el acceso PF/LF,
miembro y la misma Session/transacción del caller. No introduce otra conexión,
ordenación local del archivo persistente, replay o control transaccional implícito.

Se reutilizan el `nulls` explícito de la configuración y los miembros INT(5) del
DS de D07FB. Un operando que es ese campo completo del DS lleva su indicador:
−1 busca NULL y0 busca el dato presente. El contenido conservado del campo no
es el valor de NULL. Una constante o variable no declarada nullable sigue siendo
un argumento no NULL, aunque la columna permita NULL. El backend recibe JSON
`null`, nunca cero, espacios o el dato anterior como sustituto.

El enlace valida prototipos y todos los DS destino antes de ejecutar y calcula
los indicadores por instrucción/ámbito. Incluye buffers locales de procedimientos;
el cuerpo nativo y el intérprete leen los mismos indicadores del ámbito activo.
El compilador continúa rechazando declaraciones duplicadas; no se agrega shadowing
de DS ni sintaxis de nullable general.

Los indicadores se comprueban antes de convertir/despachar la clave. Datos de
slots NULL no se convierten al tipo destino. Indicadores distintos de−1/0,
máscaras fuera del prefijo y NULL en columnas no declaradas nullable fallan
localmente. Un operando nullable compuesto por aritmética o una llamada se
rechaza al enlazar; una lista con operandos nullable tampoco admite llamadas en
otros componentes que puedan cambiar sus indicadores durante la evaluación.
No se promete propagación de NULL en expresiones ni implementación de %NULLIND.

`NullableKeyRequest` añade una capacidad explícita al puerto Rust, con índices
de componentes NULL. Los Request/NullableRequest anteriores conservan sus formas;
un adaptador sin la capacidad nueva falla antes de despachar una búsqueda que la
requiera. El préstamo combinado SQL/registros delega esa capacidad al mismo
caller. ABI2, C ABI3 y las firmas del cuerpo nativo I/O no cambian; runtime y
frontend se enlazan con identidades/pins compatibles comprobados.

La posición y el orden son los de [D04](D04-record-cursors.md): NULL al final de
un componente ASC y al principio de uno DESC, con RRN como desempate. CHAIN
selecciona el primer duplicado; SETLL no consume ni bloquea; READE no cruza el
grupo y mantiene EOF hasta reposicionar. Las lecturas NULL conservan el dato del
DS y cambian su indicador. La devolución completa se valida antes de copiar
campos/indicadores; una respuesta malformada deja la sesión incierta sin reenvío.

Dos fuentes propias usan el productor genérico:

- `null_key_scan`: procedimiento con DS local, SETLL/READE por departamento
  nullable en un LF de dirección mixta, duplicados NULL y totales exactos.
- `null_key_adjust`: CHAIN de dos componentes nullable y UPDATE del primer
  duplicado, con SQL parametrizado y COMMIT/ROLLBACK explícitos del caller/cuerpo.

Ambas fuentes se ejecutan interpretadas y nativas con Session/JobDriver/Server
y wire reales; almacenamiento, SQL, locks y recibos son **sintéticos**. Las
pruebas contrastan resultados/efectos, NULL frente a dato presente, orden/prefijo,
miembros, duplicados, flags/máscaras inválidos, falta de capacidad y respuestas
inciertas o malformadas sin UPDATE ni replay. El fixture separa las máscaras
NULL de la identidad sintética del registro; sus slots internos no representan
valores de una clave NULL ni certifican un motor real.

La representación−1/0 es la convención local ya definida en
[D07FB](D07FB-nullable-rpg-records.md); el wire y el orden reutilizan D04 y las
referencias funcionales IBM allí documentadas. No se afirma compatibilidad
general IBM, ni se reintentaron fuentes403. El lock del ejemplo nativo sólo
reconcilia dos dependencias Serde ya fijadas; no cambió versiones/checksums ni
se descargó software.

Quedan fuera del perfil otros tipos/sintaxis y la propagación NULL de expresiones.
Db2/motor real, provisión/aceptación instalada, ISO/full/ARM64/musl/XML y F09
permanecen separados. No instalación, main/Worker/CALL instalado, historial,
recuperación, Oracle, credenciales, permisos o limpieza nuevos.

Recibos locales de Codex Cloud:
`evidence/d07fd-rpg-nullable-keys-20261026/qualification.json`.

Calificación final:376 pruebas distintas PASS, nueve nuevas, sin ignored.
Suites completas del frontend282 y native_example57 con features predeterminadas;
regresiones focalizadas del core35 y productor2. Dos ELFs reales enlazados e
inspeccionados y siete negativos CLI; Clippy estricto core/tests y
frontend/source_tools all-targets, formato focalizado y compilación TUI PASS.
El test negativo inicial usaba un nombre de DS duplicado ya prohibido: se corrigió
el fixture y se conservaron sus fallos y el del lock obsoleto. No se califican
la suite completa del proyecto, formato global o aceptación instalada.

## Prioridad siguiente del desarrollo original

El siguiente frente sustantivo recomendado es el enlace de I/O COBOL
SELECT/FD/READ/WRITE y FILE STATUS a PF/LF del caller. D04/D07 conservan ese
faltante y `cob400c` todavía no traduce esas operaciones a ese puerto: sus
archivos propios GnuCOBOL no equivalen a PF/LF Linux/400. Antes de escribir ese
adaptador deben fijarse el subconjunto y el contrato FILE STATUS con el manual
existente y comprobar que la conexión es independiente de F09. SQL COBOL y
bindings estructurales ya existentes no cierran ese circuito. No se inicia aquí
otro aumento de variantes RPG ni se cambia el objetivo Db2 por conveniencia.
