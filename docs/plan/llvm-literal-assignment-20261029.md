# LLVM22: asignaciones literales CHAR cerradas — 29/10/2026

Este corte de a041a7a es histórico. [Copias conocidas y LEN](llvm-char-copy-len-20261029.md)
registra la ampliación posterior, sin reescribir los resultados de este informe.

`a041a7ad2dd5948cef0c0b0ebe2276556853383b` permite `CHGVAR VAR(&TEXT)`
con `VALUE('texto')`, su alias `VAL('texto')` o valor omitido/vacío. El destino
debe estar declarado con `TYPE(*CHAR)` explícito, sin LEN. Es continuación del
[perfil de inicializadores conocidos](llvm-closed-character-20261029.md),
según [D07I](../architecture/D07I-cl-scalar-declarations.md) y el backend C.
[Recibo de pruebas y recursos](llvm-literal-assignment-20261029.json).

**113 pruebas Rust actuales PASS**: 94 C/frontend y 19 LLVM, cuatro nuevas.
TDD: 17 PASS/2 FAIL → 19 LLVM PASS. Cargo Clippy all-targets con `-D warnings`,
rustfmt y diff-check PASS. El consumidor compacto ejecutó tres ELF privados
con exit0 y rechazó 28 formas no soportadas; comparó exactamente 20 mensajes
de usuario entre C y LLVM. No son resultados de CI remota ni aceptación global.

## Contrato y límites

Se mantienen símbolos globales inicialmente vacíos y orden léxico. Una
asignación anterior al DCL posterior es visible hasta que ese DCL inicializa
la variable. CHGVAR sin VALUE/VAL asigna vacío. Se comprobó primero el C
preservado con el runtime real: orden, alias, vacío, 1023 bytes UTF-8 y error
en ejecución al intentar asignar 1024 bytes.

LLVM propaga esos valores conocidos antes de generar IR y reutiliza la ABI
informativa existente. No implementa almacenamiento mutable general, entradas,
direcciones observables, copias, expresiones, control, CALL/módulos ni routing,
inquiry o escape. VALUE/VAL deben ser literales sin NUL de hasta 1023 bytes.
El texto entre comillas es opaco; no se evalúa como expresión.

Se valida todo el programa antes de emitir IR u objetos. Duplicados, VALUE y
VAL juntos, destino desconocido, keywords no soportadas y AST crudo inválido
siguen rechazados. Un literal demasiado largo conserva el objeto anterior.
Ese rechazo de compilación **no acredita** el error CPF en ejecución que C
permite monitorizar; ese camino necesita lowering de errores/monitores.

El backend C, su ejecutable calificado, el archive real y seis artifacts de
dependencias permanecen por hash. Los 13 locks son byte-idénticos al corte
`5c3e638`. No hubo cambios de manifests, SDK, toolchain o perfil LLVM/dev.

## Consumidor y almacenamiento

El [runner](../../scripts/dev/validate_llvm_literal_candidate.py) agrega orden
de asignaciones, VAL, vacío y borde UTF-8. `--compact-native` reúne los seis
programas de comparación usando nombres de variables distintos: un ELF C,
uno LLVM y el caso LLVM vacío. Conserva los mismos 28 rechazos. La modalidad
separada de 13 ELF está disponible, pero **no se completó en este corte**.

La primera ejecución separada fue detenida por el supervisor al cruzar el
umbral de 2 GiB en `/tmp`, durante el quinto enlace. Su salida fue SIGTERM;
no produjo recibo final ni PASS. La lectura posterior de ese filesystem fue
2.133.635.072 bytes: el muestreo no garantiza una reserva exacta sin margen.
Se conservaron sus archivos, incluidos 14 pequeños persistidos por hash.
No se borró nada ni se relajó ese guard.

Se dimensionó otra validación, sólo compacta, en el volumen del proyecto,
con TMPDIR propio y el supervisor previo byte-idéntico: mínimo inicial 4,5 GiB,
crecimiento máximo 1,5 GiB, reserva 2 GiB, parada adelantada a 3 GiB y aborto
de reconstrucción de dependencias. La estimación incluyó hasta 665 MB de ELF,
250 MB transitorios y 200 MB para lint/preservación. No fue un rebuild completo.

| Sesión | Inicio disponible | Pico muestreado | Mínimo/final | Resultado |
| --- | ---: | ---: | ---: | --- |
| TDD, suite y CLI; consumidor separado | 5.637.984.256 | 297.508.864 | 5.340.475.392 / 5.346.881.536 | Parada de `/tmp`; no PASS del consumidor |
| Clippy, consumidor compacto y formato | 5.346.861.056 | 443.719.680 | 4.903.141.376 | CLOSED; comandos PASS |

Se preservó la reserva del volumen y no se recompiló ninguna dependencia.
Los guards anteriores, incluido el de 6 GiB, siguen por hash. La segunda
sesión ya está cerrada; otro bloque necesita su propio preflight. Los tres
ELF, fuentes, stdout/stderr, hashes, recibos y logs finales ya son persistentes,
sin depender de `/tmp`. El banner C existente se comprueba por separado:
coinciden los mensajes de usuario, no todo el stdout bruto.

## Continuación y rollback

R04/R09 avanzan sólo en programas cerrados. Próximos incrementos posibles del
contrato C son copias de CHAR conocidos y capacidad LEN explícita, cada uno
con preflight, TDD y consumidor. No anticipar errores/monitores, inputs o control.
LLVM23, Db2, backend durable17, contratos IBM pendientes e instalación/aceptación
continúan abiertos según el [mapa preliminar](preliminary-reconciliation-20261029.md).

Rollback funcional: revert de `a041a7a`. La documentación y recibo son otro
commit. Se usa la WIP de PR17 draft hacia develop; cuerpo, ramas permanentes
y backups preservados. Sin merge, deploy, BPF/kernel/VM ni servicios instalados.
