# D07M — Salidas locales CL de recepción keyed

Continuación F05/F07 original, based057264c93863c6b7d36eef989a0d80d7bd375d6.
En el backend C, RCVDTAQ con KEYHEX puede recibir la entrada mediante tres
salidas locales: HEXVAR(&H), KEYVAR(&K), LENVAR(&N), junto a RCVFMT(*HEX).
H/K requieren DCL *CHAR LEN(2..2000); N, *INT LEN(2/4/8) o *DEC LEN(p 0)
con precisión suficiente para MAXLEN. Son texto hexadecimal y longitud decimal
canónicos, sin padding/truncamiento ni layout binario CL nuevo. Se conserva
el transporte y la extracción cacheada existentes; no ABI general por referencia.

El compilador exige las tres salidas distintas, locales y declaradas; rechaza
formales de salida, aliases con cualquier entrada, keywords desconocidas/listas/
duplicados y tipos incompletos antes de escribir artefactos. KEYHEX literal debe
ser hexadecimal par2..512 y caber en KEYVAR. La entrada variable requiere CHAR
con LEN explícito; puede ser parámetro de entrada. Su valor real y capacidad de
salida se comprueban antes del RPC. Sin runtime: CPF9898, sin fallback local.

MAXLEN literal0..floor(LEN(H)/2), por defecto ese máximo; KEYORDER literal entre
EQ/NE/LT/LE/GT/GE, por defecto EQ; PEEK literal *YES/*NO, por defecto *NO.
WAIT literal0..30; OBJID revisado sólo WAIT0. Las constantes textuales que deben
conservar minúsculas, incluido un ID hexadecimal, se escriben entre comillas
según la gramática CL vigente. No se cambia el plegado de tokens sin comillas.
La excepción histórica DEC LEN(4..18) de contador FIFO no se aplica a keyed.

Una sola llamada RCVDTAQ, sin keywords compiler-only, envía el máximo canónico.
Primero se extraen las diez celdas en buffers temporales: cola/ID/orden/búsqueda/
clave/seq/longitud/datos/peek/máximo. Rechaza NULL, campo ausente, truncamiento o
NUL interior; valida cola cualificada, token ID/ID revisado, secuencia u64,
longitud entera positiva canónica y acotada, hex completo, igualdad del eco y
predicado de la clave seleccionada. Sólo después copia las tres salidas.
Éxito produce hex minúsculo y longitud decimal canónica. Preflight, error del
backend, límite, timeout o recibo inválido conservan los tres valores anteriores.
Recibo inválido después del RPC puede haber consumido una entrada: CPF0006,
sin retry automático ni promesa exactly-once. No volver a recibir para redimensionar.

KEYVAR no llega al servidor, como HEXVAR/LENVAR anteriores. Metadata68,
schemas/protocolo/ABI pública/dependencias/tipos de objetos permanecen iguales.
La proyección FIFO conserva su comportamiento de clear/sentinel-1; LLVM rechaza
la nueva ruta. No se presentan esas diferencias explícitas como un contrato común.

PASS local:1020 Rust distintos (637 lib,68 clc;3 unidades nuevas),90 Python,
51 checks nativos UID actual: doce combinaciones orden/peek, counter DEC,
límites/timeout/capacidad/error de runtime sin mutación, key dinámico preflight,
productor con wait, ID revisado,23 rechazos que preservan artefactos, SRC/CALL,
reemplazo fallido y reinicio. El arnés de C generado verifica55 casos con
canarios, normal y ASan/UBSan: respuestas malformadas/ausentes/NULL/NUL/exceso,
un RPC o cero ante preflight, sin modificación parcial. Esos stubs no se cuentan
como RPC autenticado o hardware. Regresiones y gates están en VALIDATION.json.

Fallos conservados: Clippy pidió is_multiple_of; arnés C tenía tres if sin
llaves que activaron Werror; luego OBJID sin comillas se plegaba a mayúsculas
y el fixture usaba minúsculas. Se corrigió la fuente de prueba con comillas,
sin relajar validación de ID. Igual corrección de VALUE('oldH'/'oldK') en el
fixture nativo. El primer fallo confirmó valores previos OLDH/OLDK conservados.
No se suman repeticiones ni la corrida parcial a la final51.

Evidencia externa: evidence/cl-keyed-projection-20261019/VALIDATION.json y
contrato previo. Ningún nuevo host/instalación/contenedor/credencial/red/upload/
GitHub; develop futuro/PR17 draft intactos, sin main/tag/release. Revalidación
readonly actual: PG sin herramientas/instancia; ISO sin imagen/QEMU/apk/constructor
local y sin /dev/kvm. NO EJECUTADO en esta fase, sin atribución a cuota.
ARM64 protegido/full/BPF/ZFS/cgroups/UID ajena real/ISO instalada/reboot/Oracle/
cuotas sin certificar. F05/F06–F13 continúan abiertos, incluidos ABI/lenguajes,
recursos/políticas/registros/retención/recovery/migración/backups integrados.
