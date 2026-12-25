# D07DN — consumidor RPG nativo DCL-PR de servicios locales

Actualización D07DO: [paquete C y ciclo de catálogo local](D07DO-service-package.md) implementados; el pendiente de modos/comandos se limita ahora a COBOL/RPG, BNDDIR y loader/aceptación instalada.

24/10/2026. Completa el circuito **productor RPG compilado → binder A3/E2 →
consumidor RPG compilado** en proceso. No es RPG general, ABI IBM, loader ni
aceptación instalada.

## Fuente y subconjunto

La [definición de prototipo de formato libre de IBM i 7.6](https://www.ibm.com/docs/es/i/7.6.0?topic=statement-free-form-prototype-definition)
respalda la estructura DCL-PR, parámetros y END-PR. Linux/400 implementa sólo
esta forma explícita, apoyada en sus tipos y contrato local D07DM existentes:

```rpg
**free
dcl-pr Post packed(31:2);
  Delta packed(31:2) value;
  Note char(8);
  Receipt int(5);
  Flag ind;
  Policy int(5) const;
end-pr;
```

Los prototipos aparecen entre las declaraciones globales, antes del cuerpo.
Los tipos son CHAR, PACKED, IND e INT(5), con retorno escalar opcional o void;
VALUE/CONST son entrada y una referencia escalar es COPY_IN_OUT independiente.
Los nombres y orden de los formales deben coincidir con el contrato local
completo; no se infiere una equivalencia general de nombres/prototipos IBM.
Se usa `END-PR;` separado. END-PR con nombre, forma abreviada, DCL-PARM, EXTPROC,
EXTPGM, OPTIONS, arrays/DS, defaults y punteros no forman parte del subconjunto.
Se rechazan; no se omiten ni se convierten en llamadas simuladas.

`service_client::ClientProgram::compile` es el perfil explícito. El compilador
ordinario rechaza DCL-PR y no hay fallback al intérprete. Se validan duplicados,
conflictos, aridad, clases, retorno/void y referencias escribibles de tipo exacto.
Hay hasta 32 declaraciones de procedimiento/prototipo en conjunto y 16 formales
por prototipo, con los límites de fuente, tipos y presupuesto ya existentes.

`rpg-rust --service-client` emite un módulo Rust nativo con tabla de imports,
cuerpo, expresiones y procedimientos internos compilados. No ejecuta fuente ni
AST. Un procedimiento interno puede invocar un import y devolver su resultado.
Se conserva la semántica ya implementada de procedimientos internos, sin afirmar
compatibilidad RPG completa.

## Enlace y aceptación

El host crea el `NativeClient`, obtiene sus imports y entrega a `rpg::Imports::new`
procedimientos previamente resueltos mediante `Service::resolve(&Export)` del
binder. Cada import se compara con el export resuelto completo en nombres,
orden, tipos, modos y retorno; no hay búsqueda automática, símbolos arbitrarios,
loader ni adopción de contexto. El préstamo conserva binder, Owner autenticado y
job explícitos, y la llamada existente vuelve a validar asociación/autoridades.

El cuerpo nativo recibe un `Dispatcher` prestado. Evalúa argumentos con las
conversiones canónicas existentes y toma snapshots. Referencias distintas no
pueden designar la misma celda de salida: se rechazan estáticamente cuando los
nombres son iguales y dinámicamente si un procedimiento interno reenvía aliases.
CONST/VALUE no generan copy-out. Las referencias internas siguen siendo vivas;
la frontera del servicio usa valor-resultado independiente, no una ABI de
referencias IBM.

La respuesta entera —tabla formal, textos, dimensiones y retorno— se valida y
prepara antes de escribir una celda del consumidor. `Imports` utiliza el guard
final `Manager::accept` ya existente para mantener la residencia y revalidar A3
mientras el código generado aplica conjuntamente las salidas. Una respuesta
incompleta, duplicada, no canónica o no aceptada no actualiza esas variables.
El dispatcher de confianza debe aceptar exactamente una vez; éxito significa
aceptación terminada, sin un error posterior a ella. No es una interfaz para
cargar callbacks no confiables.

Cada `ClientFrame` pertenece a su instancia `NativeClient`; otro cliente no lo
adopta. `execute_frame` permite inspeccionar los valores también después de un
error. Conserva efectos anteriores del consumidor y del productor: no ofrece
rollback del cuerpo completo. Una respuesta rechazada no copia sus referencias
ni asigna su retorno. Los errores son diagnósticos locales, sin inventar CPF o
semántica transaccional compartida.

El estado del productor sigue siendo E2: globals INZ una vez por job/versión y
locales nuevos por llamada. El consumidor no puede inicializar ni adoptar esos
globals a través de sus argumentos. Revocación bloquea entrada/respuesta conforme
a A3; no interrumpe procedimientos nativos ni revierte sus efectos previos.

## Evidencia en proceso

`client.rpgle` y `alias_client.rpgle` se compilan con el emisor actual y sus módulos
incluidos se comparan byte por byte. El binario de tests contiene tanto los
procedimientos del productor D07DM como el cuerpo/procedimiento consumidor.

- Dos ejecuciones del consumidor sobre un job llaman POST/READ/TOUCH/COUNTER,
  ECHO y FLIP: decimales exactos `.04`/`.05` sobre `9007199254740992.03`, contador
  2/4, referencias CHAR/i16/IND, inputs VALUE/CONST y retornos decimal/CHAR/IND/void.
- Otro job empieza con `.04` y contador 2; cierre rechaza llamadas posteriores.
- Firma, modo, dimensión, orden, nombre o job incorrectos no adoptan contexto.
- Error int16 posterior al cálculo del productor deja intacta la respuesta del
  consumidor, pero su contador muestra el efecto previo.
- Revocación lógica del objeto del fixture después del procedimiento RPG
  suprime también diagnóstico privado y salidas, tanto en éxito como en error;
  reautorizar permite comprobar el efecto previo sin prometer deshacerlo.
- Transporte sintético **sólo para negativos** verifica respuesta corrupta,
  ausencia de aceptación, presupuesto y ownership de frame. El caso positivo
  utiliza ambos cuerpos RPG reales y el binder, no un resultado mock.
- Dos referencias internas que aliasan la misma celda fallan antes de cualquier
  despacho externo, con prueba nativa dedicada.

Resultado focalizado: **59 pruebas A3/E2 PASS (7 nuevas de consumidor +
52 regresiones) y 53 de frontend PASS**, incluyendo compatibilidad del contrato
interno SQL/I/O preexistente. Clippy estricto de core/frontend, compilación TUI,
formato y diff PASS. Tres generadores ignored no cuentan como producto.

## Frontera pendiente

Modos SRVPGM de drivers operativos, CRTSRVPGM/BNDDIR, empaquetado/registro,
loader ELF aceptado e imports externos generales no se implementan aquí.
Session/Worker/CALL instalados y el circuito F09 siguen excluidos e intactos,
sin rutas alternativas. Db2, pools físicos e ISO/full/ARM64/Alpine no se prueban.
Code for IBM i/TN5250 permanecen futuros; SLS/TIMI excluidos. El aviso previo de
libcob/libxml 212/209 no se resuelve cambiando bibliotecas del host y no califica XML.
