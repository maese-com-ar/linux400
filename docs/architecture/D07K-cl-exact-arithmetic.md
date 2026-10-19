# D07K — Expresiones aritméticas CL exactas

Implementación original R04/R09/F07 desde
446eafd93b3857bbae07b60d9b6739a94f11255c. Contrato previo v0.1 y aclaración
explícita del límite de operandos crudos conservados en
evidence/cl-arithmetic-20261019 del entorno. Backend C, sin dependencias nuevas
ni cambios de ABI pública, protocolo, metadata62 o formatos persistidos.

## Gramática

DCL VALUE y CHGVAR VALUE/VAL admiten expresiones con operadores `+`, `-`, `*`,
`/`, signos unarios y grupos. Precedencia: grupos/unarios, producto/división,
suma/resta. Los binarios asocian a izquierda. Se utiliza el tokenizer CL común
y tokens separados; no se interpreta `&A+1` como una variable más una constante.
Un nombre desconocido se diagnostica antes de generar artefactos.

```
DCL VAR(&BALANCE) TYPE(*DEC) LEN(18 2)
RTVDTAARA DTAARA(QGPL/BALANCE) CLVAR(&BALANCE)
CHGVAR VAR(&BALANCE) VALUE(&BALANCE + 0.01)
CHGDTAARA DTAARA(QGPL/BALANCE) VALUE(&BALANCE)
```

Literales citados son operandos opacos; no se interpolan ni se buscan operadores
en su contenido. VALUE simple conserva la copia D07I y su spelling: `VALUE(&A)`
no calcula nada. Una lista o grupo activa evaluación numérica, incluido un grupo
con un único operando. No se añaden funciones, potencia, operadores calculados,
concatenación o condiciones dentro de VALUE. Las listas de LEN, CALL y comandos
no se convierten en expresiones. Máximo256 tokens/32 niveles combinados de
grupos y unarios. Los límites y la resolución de símbolos se comprueban también
dentro de grupos, IF inline y MONMSG EXEC.

## Valores y resultado

Cada operando se interpreta como decimal textual finito en ejecución, mediante
el parser exacto D07B. Acepta signo, parte decimal, whitespace ASCII y exponentes
acotados existentes; un texto no numérico falla con CPF0006. Se permite texto
numérico de una variable CHAR, sin convertir datos inválidos a cero. Los tipos
completos siguen validando sus valores al almacenarse conforme a D07I.

El cálculo usa coeficientes de dígitos y escala, sin float, casts del valor,
locale ni redondeo. El resultado de cada nodo es ASCII decimal canónico: sin
exponente/+, sin ceros enteros iniciales ni fraccionarios finales, con0 antes
del punto y cero negativo convertido a0. La copia simple de1.200 hacia DEC(4,2)
falla; la expresión1.200+0 produce1.2 y cabe. Es una regla de cálculo explícita,
sin modificar canonicalidad del recibo RTVDTAARA ni la preservación de copias.

División exige cociente decimal finito completo que quepa:1/8 produce0.125;
1/3 y división por cero fallan. No se devuelve un prefijo redondeado/truncado.
El dominio privado acota a1023 bytes cada operando crudo, texto normalizado y
resultado intermedio. Se comprueba antes de expandir exponentes:0e1000000 cabe
como0;1e1000000 falla sin expansión. No se promete recuperar mediante cancelación
un intermedio que ya excedió ese dominio. La salida completa debe caber además
en el destino CHAR/DEC/INT D07I; no se quita una fracción para asignarla a INT.

Coeficientes temporales de2048 dígitos cubren alineación/producto exactos antes
del control de texto. La división larga tiene costo acotado por esas capacidades.
El C generado reserva como máximo256 temporales de1024 bytes en el frame y
comprueba CPF antes de cada nodo. Ningún buffer de otra API aumenta de tamaño.

## Orden, fallos y compatibilidad

Cada hoja se valida/normaliza antes del subárbol siguiente, de izquierda a
derecha. Un error detiene la expresión y conserva CPF0006. Sólo se modifica
el destino después del cálculo completo y de validar su descriptor/capacidad;
alias/autorreferencia leen el valor anterior. MONMSG conserva sus reglas y no
se reevalúa ni se remite la operación al servicio. Un default DCL se calcula
en su posición léxica sólo si corresponde: un argumento suministrado válido
omite incluso una expresión default que dividiría por cero.

Gramática, límites y símbolos inválidos producen CPF0006 ubicado antes de C,
objetos o reemplazos. Un literal numérico inválido dentro de una expresión de
sintaxis válida falla en ejecución, permitiendo MONMSG/default omitido. CRTCLPGM
conserva CPF0001 envolvente con diagnóstico CPF0006 ubicado, ELF/ID previo
intactos y CALL posterior. LLVM rechaza aritmética no implementada; no se instala
ni se ejecuta ese backend aquí.

El catálogo de104 declaraciones v0.1 permanece byte-idéntico y conserva sus
ejecuciones anteriores. El driver usa explícitamente `--arithmetic` para la
enmienda0.2-S06: `VALUE(&A + 1)` ahora se ejecuta y produce1 desde0. El resultado
registra la enmienda; no se presenta como un rechazo que ya dejó de corresponder.
La potencia `**` sigue siendo un rechazo explícito en nuevos casos.

## Verificación

El helper privado se contrastó con1075 casos de Python Fraction, primero sin
instrumentación y luego con AddressSanitizer/UBSan; ambos PASS. Es C con stub de
estado, separado de la aceptación del frontend y runtime. Las cuatro unidades
Rust nuevas ejecutan C generado y validan sintaxis/símbolos/límites.

`test_cl_arithmetic.py` usa libl400 real:26 checks con148 operaciones de un
oráculo independiente, precedencia/unarios, texto inválido/exponentes/capacidad,
once destinos tipados, default omitido, loops con contadores aritméticos, IF/
MONMSG inline, once fuentes rechazadas y tres límites válidos. El servicio
compila desde SRC, suma un centavo por encima de2^53 en el job del llamador,
preserva balance ante división por cero/monitor exterior, conserva ELF/ID al
rechazar una recompilación y sigue calculando después del reinicio privado.
No se suman los148 casos internos ni el rerun sanitizado al conteo de checks.

Regresiones:104 declaraciones con enmienda S06 explícita,37 lógica,49 numéricas,
gates Rust/Python/TUI/RC. El resto del alcance original continúa en desarrollo.
No se califica ISO, instalación, rootfs/musl, ARM64, BPF full, PostgreSQL, otro
UID entre namespaces, disco, reboot ni pérdida de energía.
