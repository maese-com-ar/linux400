# D07I — Declaraciones escalares CL del backend C

Continuación: [D07K](D07K-cl-exact-arithmetic.md) implementa aritmética VALUE y
registra la enmienda0.2-S06. Los rechazos de expresiones no implementadas descritos
abajo conservan el alcance histórico del incremento D07I y su catálogo original.

Implementación desde ae4db37fa7fde25b1a07176176b04290f0aa457d. Desarrolla las
declaraciones del requisito original R04/R09/F07 y el contrato v0.1 preparado
el 19/10. El catálogo original de 104 casos se conserva, sin cambiar sus estados
planificados, en `scripts/test/fixtures/cl_declarations_v01.json` (SHA256
b1918815bb31422b4fb80edbe8da94d51485de4e46d500d2355dfb54dc3922de).
La ejecución escribe otro documento con resultados por ID; ese JSON original
no es evidencia de ejecución.

## Representación y límites

Las variables y los argumentos siguen siendo texto terminado por NUL en el
ejecutable generado. La metadata de tipos es privada de ese ejecutable. No se
cambia el protocolo, metadata62, formato persistido ni ABI pública C/COBOL.
Recompilar los programas CL desde SRC para obtener estas comprobaciones.

| Declaración | Dominio y almacenamiento |
| --- | --- |
| `TYPE(*CHAR) LEN(n)` | Capacidad de1..2000 bytes UTF-8 válidos, más un NUL privado. Conserva texto completo sin padding, trim, normalización ni corte de caracteres. |
| `TYPE(*DEC) LEN(p s)` | Precisión1..63, escala0..p. Texto ASCII decimal simple con signo opcional, parte entera obligatoria y fracción no vacía si hay punto. Dígitos enteros significativos≤p−s; dígitos fraccionarios≤s, incluidos ceros excedidos. Buffer1024. |
| `TYPE(*INT) LEN(2\|4\|8)` | Dominio entero con signo de16/32/64 bits. Texto ASCII entero simple. Comprobación exacta por longitud/dígitos, sin casts ni overflow del validador. Buffer1024. |
| Sin TYPE/LEN o TYPE reconocido sin LEN | Compatibilidad textual previa: buffer1024, máximo1023 bytes. DEC/INT no adquieren un rango implícito; sus comparaciones exactas previas siguen disponibles. |

LEN es literal: enteros ASCII no negativos, incluidos ceros iniciales o literales
citados de dígitos. Variables, signo `+`, listas de aridad incorrecta y valores
fuera de rango se rechazan. No hay exponente, espacios, no finitos, redondeo ni
conversión de escala en descriptores numéricos completos. Se preserva el spelling
válido: `+0001.2`, `-0.00`, ceros iniciales y signo de enteros. El límite textual
de1023 bytes sigue aplicando aun cuando el valor numérico quepa.

Una copia valida el destino, sin imponer identidad del descriptor de origen.
DEC(20,3) con `1.20` cabe en DEC(4,2); `1.200` falla sin quitar el cero.
Esto difiere del recibo RTVDTAARA D05AM: allí se conserva la identidad exacta
de precisión/escala y la canonicalidad del valor remoto, y un fallo vacía el
destino conforme al contrato de recibo. CHAR de área de datos conserva su
padding fijo existente. No se generaliza una política de fallo a todas las APIs.

Compatibilidad específica D05AJ: un local *DEC usado como LENVAR de RCVDTAQ
con HEXVAR conserva el descriptor escalar histórico LEN(4..18). No se acepta
esa forma como DEC general ni en un formal; D05AJ sigue validando el rol completo.
Los indicadores numéricos de fixtures propios se migran a LEN(1 0). El sentinel
FIFO se acota a su capacidad (incluida1); el sentinel DEC de los errores de
recibo pasa de123 a1 para que quepa también en DEC(4,2)/DEC(1,0). Los buffers
de mensajes de esos fixtures usan LEN(2000), dentro del máximo explícito.

## Entrada, asignación y diagnóstico

Los argumentos suministrados se validan y copian antes de DCL/cuerpo/monitores
del callee. Un argumento vacío es suministrado: se conserva para CHAR y falla
para DEC/INT completos. No activa el default. Un caller puede monitorizar el
CPF0006 de la entrada. Un default inválido que no se usa no se evalúa.

DCL y CHGVAR validan capacidad y valor antes de copiar con memmove. Fallo:
CPF0006, destino previo intacto y monitor normal. Incluso un literal de valor
inválido falla en ejecución, permitiendo MONMSG. CHGVAR sin VALUE/VAL intenta
asignar vacío; un destino numérico completo lo rechaza. Los defaults omitidos
siguen siendo0 para DEC/INT y vacío para CHAR/legacy.

El frontend reúne símbolos de todo el programa, rechaza duplicados, aliases del
identificador C, referencias desconocidas y keywords no implementadas. DCL
admite VAR/TYPE/LEN/VALUE; CHGVAR VAR/VALUE o VAL. VALUE y VAL juntos fallan.
VALUE compuesto sigue siendo expresión no implementada y se diagnostica; nunca
se convierte silenciosamente una suma en texto. Texto citado permanece opaco.
El fuente con NUL se rechaza antes de emitir C, también si está en un comentario.
Los errores de fuente indican CPF0006/línea/columna1 de sentencia antes de C o
artefactos; CRTCLPGM mantiene su envoltorio CPF0001 y el diagnóstico ubicado.

## Resolución explícita de decisiones abiertas v0.1

| Decisión | Regla de esta implementación y casos |
| --- | --- |
| O01 tipos y LEN sin TYPE | Sólo *CHAR/*DEC/*INT para DCL. *LGL y *DECIMAL se rechazan; no afecta las áreas *LGL. LEN exige TYPE explícito. S08/S15 comprueban ambos rechazos; I15 conserva *INT sin LEN. |
| O02 padding general | LEN CHAR expresa capacidad; `AB` queda `AB`, sin relleno. C17. D05A de recibos mantiene su relleno. |
| O04 orden de inicialización | Símbolos globales sin shadowing de bloque, buffers inicialmente vacíos y DCL ejecutado en su posición léxica. No hay análisis fuerte de inicialización ni reordenamiento de defaults. Una copia anterior a DCL posterior ve vacío; un formal suministrado ya está disponible. S09/S10. |

Estas decisiones completan el contrato para este circuito; el v0.1 histórico no
se reescribe como si ya las hubiera implementado. No se promete compatibilidad
binaria ni semántica IBM completa. LLVM rechaza descriptores escalares completos
en vez de emitir un programa que ignore sus límites; no se instala ni ejecuta
LLVM en esta validación.

## Aceptación

`test_cl_declarations.py --bin-dir ... --evidence ...` ejecuta los104 IDs:
generación y ejecución nativa, CPF/monitores, preservación de artefactos, FFI real
de resultados cacheados, compilación SRC autenticada, CALL anidado, rechazo de
reemplazo con ELF/ID intactos y reinicio del runtime privado. G08 usa un socket
Unix real que acepta y cierra, observa una conexión y conserva CPF9898 sin replay.
La autenticación positiva usa UID real del entorno; no simula otro usuario.

No acredita ISO, instalación, rootfs/musl, ARM64 protegido, PostgreSQL, matriz de
UIDs entre namespaces, disco, reboot ni pérdida de energía. Los restantes
circuitos originales del inventario CL/ABI continúan en desarrollo.
