# D07DM — procedimientos RPG nativos de servicio local

Actualización D07DO: [paquete C y ciclo de catálogo local](D07DO-service-package.md) implementados; el pendiente de modos/comandos se limita ahora a COBOL/RPG, BNDDIR y loader/aceptación instalada.

Actualización D07DN: [consumidor RPG local DCL-PR](D07DN-rpg-service-client.md) implementado para el subconjunto escalar. Las referencias históricas a imports ausentes no incluyen ese nuevo perfil; drivers/comandos/loader siguen pendientes.

24/10/2026. Desarrollo sobre el binder estático D07DJ y residencia A3/E2;
no es ABI IBM, RPG general ni aceptación instalada.

## Productor y contrato

`Program::emit_service_module(&["POST", "READ"])` y
`rpg-rust --service POST,READ` generan un módulo Rust de procedimientos
compilados. La selección es explícita y ordenada. Nombres inexistentes,
duplicados o selección vacía se rechazan. La fuente debe contener declaraciones
y procedimientos: un main no vacío, SQL o DCL-F no se omiten silenciosamente.
El módulo llama directamente a los cuerpos nativos tipados `procN`, incluyendo
procedimientos internos; no utiliza `Program::execute`, AST o el invocador de
globales del main como si fuera un export.

`native::service::NativeService` conserva la tabla compilada de firmas, crea los
globales INZ una vez por instancia y ejecuta cada entrada con locales nuevos y
presupuesto explícito de pasos/profundidad. No hay estado global del proceso ni
inicialización a partir de variables del llamador. El Manager existente posee
cada instancia por job/identidad/versión exacta y controla concurrencia/cierre.

Subconjunto de la frontera **local**, con tipos y nombres formales ordenados:

| RPG compilado | Contrato del binder | Transferencia |
| --- | --- | --- |
| VALUE | VALUE | Copia independiente; una modificación interna no se devuelve |
| CONST | VALUE | Entrada canónica de sólo lectura en el procedimiento |
| Referencia escalar | COPY_IN_OUT | Copia independiente inicial, salida preparada conjuntamente |
| Retorno escalar o void | Retorno tipado o ausente | Validado antes de aceptar la respuesta |

CHAR(1–4096), PACKED(1–31, escala válida), IND e INT(5)/i16 reutilizan los tipos
existentes; no hay conversión por coma flotante. Todos los textos deben ser
canónicos, con longitud CHAR exacta, signo/escala decimal exactos e indicadores
`*ON`/`*OFF`. La firma compilada distingue CONST de VALUE aunque ambos sean
entrada en el contrato externo. Esa distinción y el presupuesto forman parte de
la receta asociada al artefacto.

Esta frontera no comparte punteros ni alias de referencias entre parámetros.
Los alias internos del procedimiento siguen la semántica ya implementada del
frontend. No existe aquí COPY_OUT sin entrada, parámetros opcionales/arrays/DS
por referencia ni funciones externas `DCL-PR`; esas formas no se simulan.

`service::activation::binder::rpg::registry` enlaza la tabla de procedimientos ya
compilados con el descriptor y payload explícitos del host. Compara nombres,
orden, modos, dimensiones y retorno; el binder mantiene la firma completa,
símbolo/versión semántica, identidad de objeto, target y bytes exactos. El payload
es una afirmación del build de confianza, **no atestación de código ni un ELF
cargado desde el catálogo**. No se añade loader o descubrimiento de servicios.

## Flujo consumidor y errores

El consumidor C de fixture se compila con C11 estricto y usa el header generado
por el export real y el préstamo `c::with_host` existente. Invoca POST RPG,
recibe retorno decimal y tres salidas formales; permite alias entrada/salida
porque el puente toma snapshots. Verifica bytes, longitudes y colas centinela.
No es un consumidor RPG con prototipos externos: ese generador/despacho sigue
sin implementar. Los consumidores Rust del binder también llaman las mismas
entradas RPG compiladas.

Un error de firma/entrada no inicia el procedimiento. Si éste falla después de
modificar globales, el error no devuelve salidas parciales y no revierte esos
efectos. Agotamiento de presupuesto tampoco se presenta como rollback.
A3 vuelve a validar autoridad/identidad/versión antes de aceptar la respuesta y
antes de escribir bytes/longitudes C. Revocar bloquea entradas nuevas y la
respuesta pendiente; no interrumpe código nativo ni deshace efectos anteriores.

## Evidencia focalizada

Feature `native-service-cobol-tests` incluye los fixtures C ya existentes y la
regresión de COBOL; no instala software. La fuente `provider.rpgle` y el módulo
`provider_native.inc` deben coincidir byte por byte con el emisor actual.

- POST/READ/COUNTER: decimal inicial `9007199254740992.03`; dos POST de `.01`
  devuelven `.04` y `.05`, contador 2. Otro job inicia independientemente.
- Un helper nativo tiene local INZ(7) y devuelve 8 en cada llamada; CHAR, IND,
  VALUE, CONST, referencias y retorno void se ejercitan en procedimientos reales.
- Modos/orden/dimensiones/retornos incorrectos, aridad y entradas no canónicas
  fallan. El reemplazo observado de versión invalida el binding antiguo.
- Desbordamiento int16 después del cálculo y capacidad C insuficiente conservan
  íntegra la salida del llamador, incluyendo longitudes; globales sí cambian.
- Revocación lógica de la autoridad del objeto **del fixture privado**, después
  de la entrada RPG, suprime respuesta y diagnóstico incluso si ya hubo error.
  Reautorizar permite comprobar los efectos previos, sin prometer reversión.

Resultado: **52 pruebas A3/E2 (7 nuevas RPG + 45 regresiones) y 30 regresiones
del frontend PASS**. Clippy estricto de core y frontend, compilación TUI, formato
focalizado y diff sin errores. Tres generadores ignored no cuentan como pruebas
de producto. libcob conserva el aviso libxml 212/209; XML no fue calificado.

## Desarrollo aún ausente y aceptación pendiente

Siguen ausentes los imports/consumidor externo RPG `DCL-PR`, modos SRVPGM en los
drivers operativos, comandos CRTSRVPGM/BNDDIR, empaquetado/registro de servicios y
loader ELF aceptado. No se implementa una ABI/ILE general por este subconjunto.
Los contextos instalados de Session/Worker/CALL y la aceptación integrada no se
han ejecutado: F09 y sus cinco archivos permanecen excluidos, sin rutas
alternativas. Db2, pools físicos, ISO, ARM64 y Alpine no se califican aquí.
Code for IBM i/TN5250 permanecen futuros; SLS/TIMI excluidos.
