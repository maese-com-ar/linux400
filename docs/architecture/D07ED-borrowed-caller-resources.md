# D07ED — recursos SQL/DSPF del caller, perfil Rust en proceso

Este incremento conecta procedimientos propios registrados con la **misma**
`l400_sql_session::Session<D>` del caller y un `CatalogedExchange` autorizado.
No abre conexiones, no reconstruye un driver por import y no adopta una sesión
por su nombre o metadata. Es desarrollo en proceso, no integración instalada.

## Referencia IBM y decisiones ya acordadas

| Fuente primaria leída | Comportamiento de referencia | Correspondencia local y prueba |
| --- | --- | --- |
| [Who Knew You Could Do That with RPG IV?, SG24-5402-01](https://www.redbooks.ibm.com/redbooks/pdfs/sg245402.pdf), capítulo4, pp112–115 impresas | Un servicio con `ACTGRP(*CALLER)` comparte el grupo llamador; RETURN ordinario no termina el grupo. Compartir ODP exige además condiciones de SHARE/OPNSCOPE; no ocurre sólo por compartir grupo. | Se presta explícitamente un recurso existente. Retornar o destruir el préstamo no cierra cursor ni controla transacción. Prueba de cursor abierto por un servicio, conservado entre retornos y recuperado por una llamada posterior. |
| [External Procedures, Triggers, and User-Defined Functions on IBM DB2 for i, SG24-6503-03](https://www.redbooks.ibm.com/redbooks/pdfs/sg246503.pdf), §6.7.1, pp186–189 impresas | Dentro de la misma definición/ámbito de compromiso, COMMIT del callee puede confirmar trabajo del caller. Otros grupos/definiciones pueden separar ámbitos. | Caller y callee usan la misma Session. Ambos pueden pedir BEGIN/COMMIT/ROLLBACK explícitos; no hay exclusividad de COMMIT para la raíz. La batería verifica caller BEGIN → callee consulta/COMMIT y caller BEGIN → callee ROLLBACK. |

El criterio IBM corrige la alternativa anterior de reservar COMMIT a la raíz;
no introduce grupos nombrados, cambio automático de grupo ni una transacción
independiente por servicio. Se conserva E2: residencia privada por job/versión.
El préstamo pertenece al ámbito caller ya existente. No se implementa una
emulación general de activation groups, ODP, IBM ABI/ILE o reclamación de grupo.

## Contrato finito

`service::activation::binder::imports::resources` publica un descriptor versión3,
ABI local `l400-service-borrowed-resources-v1`, contexto `borrowed-resources-v1`
y perfil de imports versión2. El descriptor2/contexto `borrowed-imports-v1`, sus
productores nativos, CLI y bytes anteriores no se reinterpretan. Invocar este
perfil por la entrada anterior falla. No existe todavía representación C/COBOL/
RPG nativa de estos nuevos préstamos.

`Requirements` incorpora capacidades en el payload exacto del artefacto registrado:
SQL explícito y/o un DSPF fijado por alias, biblioteca/nombre, OBJID y hash del
manifiesto. El perfil conserva imports acíclicos fijados por identidad, hash y
firma completa. Se usa el presupuesto compartido existente; cada operación de
recurso consume trabajo. No aparecen globals, búsqueda de dependencias o un
presupuesto nuevo en cada import.

El host de confianza crea `Scope` con un job existente del binder, una referencia
exclusiva a su Session y opcionalmente un `DisplayLoan`. El Scope queda asociado
al Owner y a la generación de residencia del job: otro job, otro manager o una
reapertura posterior a close no puede reutilizarlo. La asociación es una
responsabilidad explícita del host autenticado: el constructor no autentica un
Driver/CatalogSession arbitrario. Los procedimientos no reciben esos objetos,
credenciales, handles nativos, capacidad de reconectar ni el manager.

Los servicios anidados re-prestan exactamente ese Scope. Cada operación toma un
préstamo exclusivo breve del recurso; una reentrada falla Busy, sin espera o
reintento. El caller recupera su Session al terminar. Estado transaccional,
cursores y efectos previos siguen perteneciendo al recurso original. No hay
COMMIT/ROLLBACK/CLOSE en RETURN o Drop, reconexión, compensación o replay.
SQLSTATE/origen/efecto del contrato Session y errores DSPF existentes se conservan;
no se inventan equivalencias CPF. Un resultado SQL incierto vuelve inutilizable
la Session y marca rechazo persistente del intento aunque el procedimiento
capture el error y quiera devolver éxito.

A3 se verifica al entrar, antes y después de usar recursos y antes de aceptar
copy-out. Una revocación tardía retiene la respuesta; no promete interrumpir un
efecto ya realizado ni revertirlo. La autoridad del DSPF se revalida mediante el
handler existente `L400DSPDSP` y el contrato `CatalogedExchange`, además del pin
exigido por el servicio. El préstamo de pantalla es de un solo uso, con eventos
finitos: conserva la diferencia CF con datos, CA sin copia de datos, cancelación,
fin de entrada y salida. Preparar otro intercambio requiere una acción explícita.

## Evidencia y frontera

Las pruebas ejecutan procedimientos Rust propios realmente enlazados al test,
la Session SQL real, el parser/HostFrame real y el Exchange DSPF real. El Driver
SQL es **sintético, sin motor de base de datos**. El catálogo DSPF usa handlers y
autoridades reales sobre un root privado de fixture; los eventos son finitos y
no representan una terminal o usuario conectados.

La sesión instalada `data::JobSession` conserva su contrato actual. Su conexión
al host de servicios se mantiene fuera de esta tanda: no se toca ni ejecuta
Worker/CALL, transporte instalado, historial/recuperación F09 ni sus cinco
archivos pendientes. `Scope` acepta la Session ya construida por el caller; no
crea otro `JobDriver` ni otro ámbito de cursor por llamada. No se reclama todavía
aceptación del adaptador de sesión autenticada instalada, espera humana o
suspensión. El guard de lectura del catálogo sigue durante la invocación finita;
no se prolonga a un bloqueo interactivo.

Db2 real, SDK/términos, múltiples grupos/definiciones, PF/LF transaccionales
compartidos con un motor real y adaptación nativa de este perfil siguen pendientes.
ISO/full, ARM64, musl y XML no se califican aquí. AUTL y registro17/sidecars no
cambian. SLS/TIMI quedan excluidos; TN5250 y Code for IBM i son funcionalidades
futuras. Las fuentes previamente denegadas no se reintentaron.

## Calificación de este cierre

PASS:12 casos nuevos del perfil,10 de imports anteriores,11 del binder,20 de
residencia,13 de DSPF catalogado,16 de SQL embebido y57 de Session SQL:139 casos
distintos, sin motor SQL real. Clippy estricto del core/tests/srv400c, formato de
archivos cambiados y compilación TUI PASS. No se ejecutó la TUI ni su suite completa.
El caso combinado verifica el resultado SQL presentado en el frame real y editado
por CF; el presupuesto agotado después de SQL retiene copy-out y no hace rollback.

Los fallos iniciales de compilación/fixtures, la expectativa de unidades de trabajo
y cuatro préstamos redundantes de tests señalados por Clippy fueron corregidos.
El control global de formato no pasó: wrapper rustup sin home escribible y, con
entrada directa, diferencias ajenas/módulo loader no materializado. El formato
focalizado sí pasó; no se modificaron fuentes ajenas para presentar un gate global
verde. Rust GNU1.99.0 persistente, offline/locked, un job, objetivo temporal menor
que2GiB y reservas workspace256MiB/tmp512MiB. Rust1.99.1 privado anterior no está
disponible tras reinicio; no se instaló un toolchain nuevo en esta tanda.
