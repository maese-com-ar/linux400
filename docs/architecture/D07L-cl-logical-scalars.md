# D07L — Escalares lógicos y condiciones tipadas de CL C

Continuación posterior: [D07N](D07N-cl-logical-values.md) implementa las
expresiones lógicas VALUE para destinos *LGL. Las limitaciones siguientes
describen la base de D07L; no vuelven a declarar ausente esa extensión.

Continuación original F05/F07/R06/R09, base91f8666d3633c36567ff8a36520e75ada11513d4.
DCL TYPE(*LGL), con LEN omitido o literal1, crea almacenamiento privado string[2]
para exactamente ASCII0/1. No trim, alias *ON/*OFF/*TRUE/*FALSE, signo,01,1.0 ni
coerción. LEN distinto/compuesto/dinámico falla con CPF0006 situado antes de C,
objeto o reemplazo del programa previo. No alias *BOOLEAN/*LOGICAL/*DECIMAL.
Tags privados4/1/0; no bitpacking ni ABI lógica general pública.

DCL inicializa0 en su posición léxica. El almacenamiento global anterior permanece
vacío hasta inicializarse; leerlo como lógico produce CPF0006, sin inventar false.
DCL/CHGVAR/argv y resultados aritméticos usan validación exacta y conservan el
valor anterior al fallar. Parámetro válido proporcionado omite todo el default,
incluso uno inválido; vacío proporcionado falla y ausente usa default. Entry falla
antes del cuerpo/monitores callee; el caller puede capturar el CPF original.
Comportamientos previos CHAR/DEC/INT/legacy sin LEN no cambian.

COND(&FLAG) requiere DCL explícito *LGL. No se convierte una variable CHAR/DEC/INT/
legacy ni una constante bare. *NOT/*AND/*OR, grupos, precedencia y cortocircuito
vigentes aceptan la nueva hoja. El helper valida0/1 y conserva CPF0006 ante dato
inválido; ni NOT ni OR convierten un error en entrada a una rama. IF/WHILE/UNTIL
mantienen guards/monitores y pretest. Se prueban32 niveles y256 tokens también en
la nueva ruta; excedentes se rechazan. Relaciones existentes conservan semántica
previa; *LGL no se añade al conjunto numérico. LLVM rechaza el spec/condición
nuevos; no se certifica ese backend aquí.

RTVDTAARA CLVAR local *LGL exige área completa, sin formal/POS/LEN. Valida tipo
*LGL, longitud1, posición1, selección1 y valor0/1 antes de copiar dos bytes. Rechaza
CHAR('1') y preserva el flag anterior ante metadata inválida o error de servicio.
No cambia clear/padding de CHAR/DEC. CHGDTAARA VALUE(&FLAG) usa el bridge01 previo.
Salidas no tipadas RCVMSG, L400WAITMSG, SNDPGMMSG KEYVAR y RCVDTAQ HEXVAR/LENVAR no
pueden escribir en *LGL: rechazo estático. Entradas de comandos sí admiten flags.
Asignación de expresiones booleanas fuera de COND y ABI/lenguajes generales
siguen pendientes del alcance original, sin trasladarlos a v2.

La revisión detectó ELSE(...) inline descartado por el parser. Se conserva ELSE
en bloques y se rechazan parámetros/posicionales de control no implementados:
IF sólo COND/THEN, WHILE/UNTIL sólo COND; DO/ENDPGM/ELSE/ENDDO sin parámetros.
Las líneas canónicas ELSE/ELSE DO/ELSEDO/ENDDO conservan manejo existente. No se
acepta una rama ignorada como ejecución correcta ni se añade sintaxis nueva.

El catálogo original104 permanece byte-idéntico. Driver --logical aplica enmienda
explícita0.3-S08: DCL*LGL sin VALUE produce0 en vez de rechazo; --arithmetic mantiene
0.2-S06. El reporte registra ambas. No autodetección ni cambio del JSON histórico.

PASS Cloud:996 Rust distintos (616 lib,65 clc;6 unidades nuevas),89 Python,
59 checks nativos *LGL con96 decisiones contra oráculo Python independiente,
104 casos con las dos enmiendas,37 lógicos previos,49 numéricos y26 aritméticos;
formato/build/Clippy, terminal80x24, UID negativos6 y RC/DDS67/smokes/backup frío/
upgrade. Repeticiones enfocadas/configuraciones no se suman a totales. Helpers C
con stubs de resultado y canarios pasan normal y ASan/UBSan, sin stderr; es
alcance privado, distinto de RPC/nativo/full. El nativo real UID confirma dominio,
no mutación, defaults/entry/monitores/loops, shortcircuit, rechazo previo a artifacts,
SRC/CALL, áreasLGL vsCHAR/missing, ELF/ID y reinicio del runtime. No se certifica
revocación multiusuario/hardware ni almacenamiento instalado por esos recorridos.

Evidencia externa: `evidence/cl-logical-scalars-20261019/VALIDATION.json` y contrato/
adendas previos. Fallos iniciales conservados: helper de área dependía del de
asignación y no compilaba aislado; ahora valida/stage/copia por sí mismo. Fixture
usó campo ParseError privado y confundió banner existente con salida de negocio;
se corrigieron. ELSE inline originó el arreglo real de validación de control.
Las corridas58 checks anteriores no se suman a la final59.

No cambios de metadata67, schemas, ABI/protocolo/tipos de objetos, dependencias o
instalaciones. Sin nuevas credenciales/contenedores/host/uploads/GitHub; develop
futuro y PR17 draft intactos, sin main/tag/release. ARM64 protegido, BPF/ZFS/full,
UID ajena positiva, ISO/PG/install/disco/reboot y cuotas actuales NO EJECUTADO.
Continuar recursos/políticas/registros/retención/ABI/lenguajes/recovery/backups/
aceptación original después del checkpoint; no cierre por lote ni por cifra Rust.
