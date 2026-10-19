# R06/F05 y R09/F07: RTVDTAARA decimal hacia CL

Incremento2026-10-19 desde d0ac25d0b0129ba5bec95375e553a5b749b6d646.
Completa una porción original del acceso CL tipado a áreas de datos sobre
[D05A](D05A-data-areas.md), [D05AK](D05AK-decimal-data-areas.md) y las condiciones
exactas de [D07B](D07B-cl-numeric-conditions.md). PostgreSQL sigue vigente;
[D04D](D04D-db2-optional.md) deja Db2 Community como posibilidad futura.

## Contrato de recepción

El backend C admite RTVDTAARA DTAARA(LIB/AREA) CLVAR(&V), con una única
declaración local DCL VAR(&V) TYPE(*DEC) LEN(precision scale). LEN debe contener
dos enteros literales: precisión1..63 y escala0..precisión. Se exige igualdad
exacta de ambos descriptores con el área persistida; una diferencia se rechaza
aunque el valor particular cupiera en el destino. No hay conversión implícita,
redondeo, truncamiento ni aritmética de coma flotante en esta recepción.

Sólo se acepta el área completa. POS/LEN en RTVDTAARA decimal, incluso POS(1),
son errores de compilación. También se rechazan parámetros PGM como destino,
declaraciones o keywords duplicados, aliases entre destino e inputs y LEN
dinámico, escalar o fuera de rango. CLVAR se consume en el compilador, no se
envía al servicio. No es una autorización ni un nuevo parámetro remoto.

Se ejecuta un solo comando autenticado y silencioso. Del resultado guardado
se leen TYPE, LENGTH, POS, LEN, VALUE, PRECISION y SCALE mediante la ABI actual
l400_result_cstring. Un helper privado del C generado exige *DEC, precisión
esperada, POS1, LEN igual a precisión y escala esperada. El valor intermedio
tiene67 bytes, suficientes para el máximo canónico firmado de66 bytes y NUL.
Verifica estado/capacidad del accessor, terminador y ausencia de NUL interior.

El valor requiere ASCII decimal canónico: signo menos opcional, parte entera
sin ceros iniciales, fracción de exactamente la escala declarada y capacidad
entera limitada por precisión menos escala. Cuando ambas son iguales, la parte
entera debe ser0. Se rechazan signo más, espacios, exponentes, NaN/Infinity,
cero negativo y cualquier sufijo. No se normaliza un recibo malformado.

En éxito se copia texto exacto sin padding. El destino se vacía antes de la
consulta; descriptor/recibo inválido produce CPF0006 y nunca deja valor parcial
o anterior. Un CPF del runtime, como CPF0001 o CPF9898 de transporte, conserva
su identidad. MONMSG mantiene su precedencia y propagación actuales; CALL sin
monitor devuelve el CPF antes de efectos posteriores. Una condición numérica
posterior sobre el destino vacío también falla con CPF0006.

## Alcance de compatibilidad

Se conserva el almacenamiento numérico histórico de1024 bytes del backend C.
La precisión/escala limita esta recepción; no se extiende a todo DCL, CHGVAR,
aritmética, copia de parámetros ni ABI por referencia. Un programa puede tener
otras asignaciones sin esos controles. Los destinos CHAR conservan longitud,
padding y lectura de representación textual decimal anteriores.

No cambia metadata62, protocolo, layout de resultados, encabezados C/COBOL,
formato persistido ni identidad/autoridades. Los programas CL existentes deben
recompilarse desde SRC con clc actualizado para recibir la mejora. LLVM sigue
rechazando CLVAR y no fue ejecutado. No se declara equivalencia de ABI IBM ni
cierre de F05/F07, tipos CL generales o aceptación instalada.

## Verificación y límites

Evidencia: evidence/cl-decimal-receipt-20261019/VALIDATION.json del entorno
guardado. PASS: fmt/build locked-offline/Clippy estricto,937 Rust (dos nuevas
unidades) y89 Python; terminal80x24 y rechazo de peers ambiguos6. Las41 pruebas
finales del compilador son un subconjunto de937, no un total adicional.

El circuito nativo ejecuta52 comprobaciones con C/GnuCOBOL/CL reales, incluyendo
valores mayores que2^53, máximos63/0 y63/63, cero, descriptor incompatible,
CHAR/LGL/inexistencia, ausencia de transporte, limpieza del destino, monitores,
rechazo antes de artefacto, CRTCLPGM/CALL por servicio y runtime reiniciado.
Se conservan las31 comprobaciones anteriores y se añaden21. Las dos unidades
nuevas compilan C con -Wall -Wextra -Werror y prueban recibos corruptos sin
alterar el servicio ni los datos reales.

PostgreSQL18.6/DDS:110 comprobaciones PASS en fixture sintético. El programa
CL recibe decimal exacto dentro del job/transacción del llamador; INSERT sólo
es visible al propio job y ROLLBACK lo elimina, mientras el área de filesystem
mantiene su valor independiente. Un descriptor incompatible devuelve CPF0006
antes de INSERT. Se verifica recuperación después de SIGKILL del postmaster
real (PID7→417), con supervisor y contenedor temporal todavía vivos.

La opción explícita de prueba --pg-tmpfs-mb512 utiliza PGDATA en RAM. Califica
esa recuperación de proceso; no califica disco, reinicio del contenedor ni
pérdida de energía. El modo persistente por defecto del script no se cambia.
Dos intentos previos se conservan como FAIL de fixtures: bind de PGDATA sin
permiso (cero checks), y pérdida esperable del tmpfs al matar/reiniciar todo
el contenedor. El tercer intento corrige el ciclo de vida sin cambiar mapas,
privilegios ni seguridad del host. No se suman checks parciales fallidos.

RC/DDS67/smokes/backup frío/upgrade PASS; no se vuelven a sumar suites internas.
Se omiten BPF sin bpf-linker y QEMU con RUN_E2E_INSTALL=0. No se repiten sin
cambio los circuitos históricos completos de spool/mensajes, PG largo, FIFO u
oráculo numérico. No hay nueva cobertura ni calificación ARM64 protegida,
Alpine/musl/rootfs/ISO, instalación/persistencia/reboot o matriz positiva PG
entre namespaces con mapa1000 0 1.

Se ejecutó en serie con reserva de256MiB; el mínimo observado durante PG fue
299282432bytes (285,4MiB). Se reutilizaron herramientas e imagen cacheadas;
sin instalaciones, uploads, GitHub, credenciales ni limpieza adicional. Los
quince checkpoints previos y las fuentes paralelas se verifican por hash antes
de crear el siguiente respaldo local y restaurarlo independientemente.
