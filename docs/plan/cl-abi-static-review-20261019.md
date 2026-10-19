# Inventario estático CL/ABI —2026-10-19

Continuación posterior: [D07I](../architecture/D07I-cl-scalar-declarations.md)
implementa el contrato de declaraciones generales y ejecuta104 casos. La tabla
inferior sigue describiendo la base f4ac401 inspeccionada; su próximo paso
documental ya fue realizado y no es el estado actual de esas declaraciones.
Posteriormente [D07J](../architecture/D07J-cl-logical-conditions.md) implementa
grupos/NOT/AND/OR con precedencia, cortocircuito y CPF; la aritmética VALUE y los
otros circuitos generales de esta inspección siguen abiertos.
Luego [D07K](../architecture/D07K-cl-exact-arithmetic.md) incorpora aritmética
VALUE exacta. Las filas de la base inspeccionada no representan esa falta como
si siguiera completa después de dichos incrementos.

Base inspeccionada: f4ac40156371951870b62bd84e1ba96a6191638f, árbol
30aafdd984a2197db0c7a855b46092857f348bd8,519 entradas; worktree limpio al iniciar.
Alcance: requisitos originales R04/R08/R09/R10 y sección2.2 del maestro. La
inspección estática no transforma una capacidad existente en aceptación nueva.
PostgreSQL sigue actual y Db2 opcional. Compatibilidad binaria IBM, HA/LPAR y
otras ampliaciones v2 no se añaden como obligaciones.

## Presupuesto y selección

Disponibles641011712bytes (611,3MiB); requeridos605028352bytes (577MiB): pico
adicional de compilación256MiB + archivo65MiB + reserva256MiB. Margen nominal
35983360bytes (34,3MiB). /tmp separado tenía5608747008bytes (5348,9MiB), frente
a600MiB estimados para fixtures/paquete/restauración. El presupuesto nominal
sí cabe; no se presenta como insuficiencia de espacio ni como bloqueo de cuota.

Se selecciona sólo el rechazo de targets DCL/CHGVAR inválidos de D07H: ya existe
el contrato VAR(&NOMBRE), no requiere decidir tipos/padding/aritmética y se
comprueba de extremo a extremo con herramientas cacheadas. Siete binarios de
la base aceptaron targets inválidos y ejecutaron la sentencia posterior.
El resto queda inventariado según sus prerrequisitos, sin cambiar contratos por
conveniencia. El nuevo paquete corresponde a código ejecutable modificado;
no se genera un paquete adicional por este inventario.

## Capacidades que se conservan como implementadas

- D07B/G: comparaciones numéricas exactas sobre texto almacenado, seis operadores
  y18 spellings, CHAR lexical, bucles existentes y diagnóstico de operadores.
- D07E/F: autocopia segura, copias sin truncamiento, entrada PGM acotada,
  argumentos suministrados preservados durante DCL y firmas no ambiguas.
- D05AM: RTVDTAARA a DEC local con precisión/escala idénticas, recibo validado,
  monitores y CPF. D05A/AJ/AL: proyecciones CHAR/binarias y espera acotada según
  sus contratos. Son integraciones particulares, no toda la ABI mutable.
- CALL autenticado entre procesos CL/C/COBOL, texto UTF-8, job/QTEMP/cursores/
  transacción compartidos, imágenes selladas, CPF y transporte sin reenvío.
- ABI de buffers C/COBOL: uint32, NULL/ausente/capacidad diferenciados,
  resultado cacheado y decimales textuales exactos. Lectura hexadecimal explícita.
- Compilación catalogada, listados retenidos D07C e inputs SRC C/COBOL explícitos
  D07D con hashes. No se vuelve a contar RTVDTAARA DEC como pendiente porque
  un documento histórico lo proponga como próximo incremento.

## Brechas concretas y estado de definición

En la tabla, «contrato» significa definición técnica pendiente, no permiso de
usuario ni obligación de instalar herramientas. Se puede diseñar localmente.

| Circuito original | Hecho estático / falta concreta | Definición y prerrequisito |
| --- | --- | --- |
| Targets de DCL/CHGVAR (R04/R09) | La base imprime «requiere VAR» ante target ausente/literal/lista y continúa; un nombre vacío también entra. | **Definido y cerrado en D07H:** una variable no vacía; CPF0006/ubicación antes de artefactos. Sin nueva regla de tipos. |
| DCL CHAR y LEN general | generate_c_backend asigna1024 bytes salvo destinos especiales; LEN de una declaración general no determina capacidad. D07E lo deja explícitamente abierto. | **Contrato previo a código:** bytes/caracteres, encoding, padding, longitud omitida/dinámica y máxima; diferencia entre capacidad y longitud lógica. Luego DCL/CHGVAR/argv/lecturas en el mismo circuito. |
| DEC/INT y límites generales | collect_numeric_variable_from_command reconoce texto TYPE que contiene DEC/INT; asignaciones son copias. DCL/CHGVAR/argv no validan rango/precisión/escala generales. specification(p,s) sólo se aplica al recibo RTVDTAARA. | **Contrato de tipos:** lista exacta, tamaños/rangos, canonicalización, escala excedida, signo/cero, conversiones y CPF. Reutilizar parseo exacto; no convertir una regla de recibo en política global implícita. |
| Declaraciones/símbolos generales | collect_declared_variables reúne nombres; parameters::validate protege formales. No hay una tabla general de scopes/tipos que cierre duplicados/aliases locales, uso antes de declaración o keywords no soportadas. | **Contrato de frontend:** dominio de nombres, scopes, defaults y subconjunto de keywords. Después diagnóstico por fuente. No confundir el target válido de D07H con resolución de símbolos completa. |
| Expresiones/aritmética CL | VALUE compuesto es Value::List convertido a texto por value_to_c_expr; no es evaluación de suma/producto ni de referencias. Condiciones sólo comparan operandos ya almacenados. | **Contrato de expresiones:** gramática, precedencia, promoción, escala/redondeo, overflow/división por cero y monitores. Requisito original; no implementar operaciones aisladas sin esas reglas. |
| Composición lógica/control adicional | Parser exige left/operator/right; no define AND/OR/NOT, cortocircuito o procedimientos nuevos. D07G rechaza desconocidos. D07B conserva el modelo pre-test actual de ambos bucles. | **Subconjunto por fijar:** semántica/cortocircuito y procedimientos requeridos. No tratar sintaxis rechazada como ya implementada ni cambiar DOUNTIL por analogía externa sin contrato. |
| Aridad y parámetros obligatorios | D07F conserva defaults para ausentes y el comportamiento anterior de argumentos adicionales. Transporte y almacenamiento CL tienen límites diferentes. | **Contrato de firma:** requeridos/opcionales, extras, direcciones, tipos, defaults y compatibilidad de programas existentes; decisión independiente del arreglo de inicialización ya cerrado. |
| Parámetros por referencia / salida | C header declara argv UTF-8, no almacenamiento por referencia; service/call.rs pasa Vec<String> mediante Command.args. No hay copy-back tipado de buffers/estructuras del callee al caller. | **Contrato ABI versionado:** in/out/inout, aliasing, atomicidad del copy-back ante CPF/transporte, NULL, tamaños y vida útil. Puede usar IPC propio; no se exige binario IBM ni trasladar punteros entre procesos. |
| Estructuras/arrays y registro de lenguaje | La ABI devuelve campos textuales/hex y esquemas PF; no genera automáticamente estructuras CL/C/COBOL ni layout de registro mutable común. | **Contrato ABI de registros:** encoding, alineación, decimal exacto, NULL, versiones y compatibilidad de schema; adapters por lenguaje con errores observables. |
| COBOL FD/FILE STATUS sobre PF/LF | GnuCOBOL ejecuta archivos propios y COPY; D07 declara que no equivalen a PF/LF. Cursores compartidos ya existen, pero no mapeo SELECT/FD/READ/WRITE/FILE STATUS. | **Contrato del adapter + implementación:** claves/RRN, locks, transacción y estados. Toolchain cacheado permite desarrollo local; aceptación integrada exige fixture PG autorizado y capacidad aparte. |
| SQL embebido/host variables | RUNSQL/API de comandos no son un precompilador de EXEC SQL ni binding tipado de host variables. | **Contrato + frontend/adapters** CL/C/COBOL/RPG: tipos/NULL, parámetros, cursores, SQLSTATE/CPF y job del llamador. PostgreSQL sigue backend actual; no requiere migración Db2. |
| RPG útil | El maestro exige RPG IV libre y operaciones concretas. El árbol de toolchains inspeccionado no contiene un frontend RPG que las implemente; D07 lo mantiene abierto. | **Subconjunto y corpus + implementación amplia.** Elegir frontend/reutilización sin instalar por esta revisión. No se posterga a v2 ni se declara bloqueado exclusivamente por hardware. |
| Módulos/SRVPGM/binding/vida de recursos | CALL ejecuta *PGM; D07 mantiene módulos, servicios, firmas/enlace y activation groups pendientes. Que exista el nombre *SRVPGM en el catálogo no acredita ejecución/enlace. | **Contrato de modelo de programas + ABI:** firmas, resolución, autoridad, generaciones y ciclo de vida. Mayor que un cambio de argv. |
| Debug/referencias/dependencias completas | D07C conserva listado Linux/400; D07D snapshots/hash de inputs declarados. No hay grafo completo, rebuild automático, depuración/source maps o binding por módulos. | **Contrato de herramientas + implementación.** Definir qué dependencia se captura, invalidación, permisos y mapa fuente/ELF. Formato idéntico IBM no es requisito nuevo. |
| DSPF/PRTF desde programas (R10) | DDS PF/LF y spool/TUI existen; D07 declara pendientes interfaces de pantalla/reporte definidas por la aplicación. Capturar stdout no las completa. | **Contratos de formato/ABI y pruebas de aplicación:** campos/indicadores/subfiles/teclas y formatos/paginación/totales/destino; integración multiusuario. |
| ABI instalada y arquitecturas | Header u32 y copybook explicitan semántica; D07 califica actualmente Linux x86_64. No hay nueva calificación ARM64/musl instalada en esta revisión. | **Plataforma/ejecución real:** compilación y CALL C/COBOL/CL instalados, tamaños/alineación y canales. Verificación de artefacto host no sustituye rootfs/ISO/ARM64. |
| Toolchain raíz y aislamiento del worker | D07A exige apk/chroot y GnuCOBOL en rootfs; D07D no es sandbox hermético y fchown privilegiado no queda probado por worker UID1000. | **Plataforma/acceso permitido y pruebas:** Alpine estable, chroot instalado, otro UID/NSS, protección y cgroups donde corresponda. No modificar host/mapas ni atribuir restricciones a cuotas actuales. |

## Evidencia y límites de esta clasificación

Referencias del código inspeccionado en la base f4ac401:

- compiler.rs:31 value_to_c_expr;110 generate_assignment;317 DCL;338 CHGVAR;
  477 CALL;875 clasificación numérica;1004 argv;1044 capacidad de variables;
  1131 validaciones parciales;1143 rechazo de features LLVM no calificadas.
- compiler/parameters.rs:11 validación de formales; compiler/data_area.rs:4
  descriptor decimal específico del recibo; compiler/numeric.rs:15 comparación.
- include/l400_runtime.h:22 buffers;26 estados/texto;36 hex;65 argv textual.
  include/l400-runtime.cpy:2 tamaños/campos COBOL.
- service/call.rs:40 parser de parámetros;74 límites;380 Command.args(values).

Archivos base bajo cl_compiler/clc/src y libl400, con contratos actuales
[D07](../architecture/D07-languages-abi.md), [CALL](../architecture/D07-program-calls.md),
[D07B](../architecture/D07B-cl-numeric-conditions.md), [D07E](../architecture/D07E-cl-assignment-bounds.md),
[D07F](../architecture/D07F-cl-parameter-binding.md), [D07G](../architecture/D07G-cl-relational-validation.md),
[D05AM](../architecture/D05AM-cl-decimal-receipt.md), [D07A](../architecture/D07A-distribution-toolchain.md)
y [D07D](../architecture/D07D-cataloged-compile-inputs.md).

El fallback de comandos genéricos ya fija CPF9898; no se lo denuncia como éxito
silencioso. El defecto seleccionado es el target inválido de DCL/CHGVAR, cuyo
fallback particular carecía de error. Los *ESCAPE/MONMSG ya implementados tampoco
se vuelven a inventariar como ausentes completos por leer documentación antigua.

## Próximo paso concreto

Definir la especificación general de declaraciones antes de cambiar buffers:
tipos realmente soportados, LEN CHAR (bytes/padding), DEC(p,s)/INT (rango y
conversiones), tabla de símbolos y defaults/entrada/asignación. Entregable inicial:
tabla de casos de aceptación y errores por operación, separando el transporte
textual actual de una futura ABI in/out. Casos mínimos: límite exacto y exceso,
UTF-8, destino intacto ante fallo, dato vacío vs ausente, precisión/escala
incompatibles, signo/cero, datos numéricos inválidos, alias y CALL anidado.

Ese trabajo de contrato puede avanzar sin compilar, instalar ni crear paquetes.
La implementación posterior exige volver a verificar al menos577MiB disponibles
con el presupuesto vigente y600MiB en /tmp. Consultar FINAL-STATE.json del
checkpoint: si el nuevo archivo deja menos de577MiB, no iniciar otra compilación
ni reducir la reserva. No se necesita otro paquete para una revisión documental.
