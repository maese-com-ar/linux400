# D07DF — transporte DSPF de bytes y frontera instalada

24/10/2026, R09/R10/F07. `display_transport` conecta la interfaz real de D07DD
con dos roles sobre un `Read + Write` **aportado por el caller**. Es código de
protocolo y consumo, sin abrir un canal, registrar un servicio o activar una
terminal. No es TN5250 ni emulación de un protocolo IBM.

## Delimitación previa de F09

La conexión instalada existente pasa por `service/mod.rs::serve_connection`:
crea la sesión autenticada, llama `interactive_log.start`, conduce las peticiones
por `execute_request` y termina el historial. `execute_request` registra intent
y resultado mediante `interactive_log.command_event`. Ese recorrido se solapa
con el circuito F09 excluido. No se lo modifica, invoca, duplica ni sustituye con
un dispatcher sin historial. Tampoco se abre otro listener o sesión para evitarlo.

Lo separable es la representación de imágenes/eventos y su orden en un canal ya
suministrado, sin ejecutar comandos o tener acceso a historial/recuperación.
Los únicos helpers del servicio reutilizados son `read_frame` y `write_frame`:
framing genérico de JSON con longitud u32 big-endian y máximo de 1 MiB. Los cinco
archivos F09 pendientes permanecen intactos y sus ensayos no se ejecutan.

## Contrato local L400DSP1

Decisión técnica Linux/400 basada en los tipos existentes de Session/Exchange,
no una equivalencia inferida de fuentes IBM inaccesibles. Un sobre contiene:

| Campo | Contrato |
| --- | --- |
| protocol | Literal L400DSP1; una versión, sin negociación o downgrade |
| job | SessionId actual de 32 dígitos hexadecimales minúsculos no nulos |
| operation | u64 no cero asignado por el caller, no reutilizable en ese canal |
| sequence | Presentaciones 1…10000; input responde a la misma secuencia; close conserva la última, incluso 0 si falló antes de presentar |
| message | Present(image), Input(event/cancel/end_of_input) o Closed(reason), sin campos desconocidos |

`Route` es correlación, **no autenticación, credencial ni concesión de autoridad**.
Debe proceder del contexto confiable existente; este módulo no lo descubre por
variables de entorno ni crea una identidad. No administra unicidad global de
operation, registra jobs o implementa multiplexación. Dos canales/roles de una
operación fijan el mismo route desde el comienzo y no lo adoptan desde el wire.
D07DE sigue siendo el wrapper autorizado de catálogo; no se cambia su política.

Tras el prefijo de longitud, un input de función se representa así (sin espacios
ni orden de propiedades requeridos):

```json
{"protocol":"L400DSP1","job":"1234567890abcdef1234567890abcdef","operation":1,"sequence":1,"message":{"type":"input","body":{"kind":"function","value":17}}}
```

Present usa `message.type=present` y un body con `lines`, `regions`, `cursor`,
`selected_id`, `page`, `pages`, `errors`, `closed` y `help`. Region contiene
`target`, `line`, `column`, `width`, `usage`, `focused`, `selected`, `invalid`;
usage es `input`, `output` o `both`. Target es `{"kind":"field","name":"AMOUNT"}`
o `{"kind":"subfile","id":"A2","field":"NET"}`. Error contiene target/message;
cursor es `[line,column]` o null. Help/selected_id son string o null. Los nombres
de eventos son snake_case; replace/character/function llevan value y los demás
no. Closed tiene body `accepted`, `cancelled`, `end_of_input` o `failed`.

El canal es exclusivo para un intercambio; no se intercalan estos mensajes en el
canal Request/Response existente. Ambos roles consumen el stream recibido, sin
exponer clonación, reconexión, sustitución o extracción para reutilizarlo. Drop
libera el valor Rust y no genera mensajes, RPC, señales o limpieza remota.

## Estados, cancelación y cierre

JobTransport implementa el Transport real de Exchange:

1. Ready permite Present y pasa a esperar exactamente un Input de igual route y
   secuencia. No permite otra presentación o lectura duplicada.
2. Un evento vuelve a Ready. La Session del job mantiene edición, foco, CF/CA,
   validación y registros; la terminal sólo entrega el evento existente.
3. Cancel y EndOfInput explícitos pasan a esperar cierre, sin aceptar más frames.
   Se conservan como Completion distintos; no se transforman en CA12 o señales.
4. El caller llama `finish` después del retorno de Exchange: Accepted sólo tras
   Enter/Function; Cancelled y EndOfInput deben coincidir con el input previo;
   Failed permite finalizar un fallo local sin transmitir datos/CPF del programa.
   TerminalTransport recibe Closed y no vuelve a operar.

Un CF inválido **no cierra** el protocolo: el job vuelve a enviar el frame con
errores reales y acepta otro evento. Un input Function sigue sin garantizar por
sí mismo aceptación; esa decisión pertenece a Exchange/Session/validador.

I/O, sobre inválido, ruta/secuencia/dirección incorrecta o llamada fuera de orden
dejan el endpoint en Failed. No hay otro read/write/finish, reintento, reconnect o
replay automático. La EOF física, incluso antes del primer byte, es un error de
canal; sólo el mensaje EndOfInput es una finalización explícita de la entrada.
Una escritura cortada puede haber dejado bytes parciales en el stream y no se
presenta como reversible o reenviable. Exchange conserva sus registros en error.

Cancelación aquí es **cooperativa al responder una presentación pendiente**.
Cancelación asíncrona mientras un read está bloqueado, deadlines, desconexión de
terminal instalada, multiplexación y correlación con un worker no están resueltos
por este componente. No se añaden controles de procesos o temporizadores del host.

## Imagen e input

El wire conserva el Frame existente: 24×80 o 27×132 ASCII con espacios finales,
regiones/uso/foco/selección/error, cursor uno-based, ID/página y errores/help.
La terminal devuelve un Frame real al caller; no produce secuencias de control
ni contiene un editor o motor DDS alternativo. Se verifican geometría y límites
antes de entregar la imagen, sin recortar o normalizar silenciosamente.

Regiones están acotadas por las celdas; IDs/campos usan 1…10 A-Z/0-9/_. Páginas
no superan 4096; hasta 256 errores de 1024 bytes y help de 16384 bytes sin controles.
Son límites de admisión del protocolo local, no nuevos keywords DDS ni semántica
IBM. El máximo de framing sigue siendo 1 MiB y puede rechazar una combinación
cuya serialización no quepa. No se envían registros/buffers nativos o manifiestos.

Los eventos se traducen uno a uno desde Event: texto ASCII imprimible de hasta
132 bytes, Character ASCII, edición/navegación, Enter y Function 1…24. La validez
de una tecla para el formato y del valor para un campo sigue en Session, no en el
transporte. CA, Cancel y EndOfInput tienen representaciones distintas.
Los límites del origen se comprueban también antes de copiar un Frame para
serializarlo. Un fallo de preflight no escribe ni un prefijo parcial.

## Fuente → comportamiento → prueba

| Fuente actual | Comportamiento verificable | Fixture |
| --- | --- | --- |
| service read_frame/write_frame | u32 BE, JSON estricto, máximo 1 MiB, short read/write completo | Pipes en memoria fragmentan a 3/2 bytes; tamaños inválidos/JSON/truncación rechazados |
| scheduler::SessionId + D07DE Owner | Correlación del job, sin crear credencial o identidad | Job/op/version/secuencia/dirección incorrectos no llegan a Exchange; sin segunda lectura |
| D07DD Transport y Session | Present antes de input, validación y copy-out sólo al aceptar | Exchange real → ambos roles/bytes → respuesta CF → programa RPG interpretado real |
| Frame/Event y D07AQ | Modelo original de imagen/eventos, sin recorte o nueva semántica de teclas | Subfile real en página 2, metadatos/espacios/cursor conservados; variantes Event y límites |
| Completion de D07DD | CA, cancel y EOF explícita distintos | Registros idénticos en cada caso y close correspondiente |
| Decisión de canal exclusivo | Un uso, orden, cierre/poison, no replay | Duplicados, cierre incompatible, nueva presentación tras cancel y escritura parcial rechazados; Drop sin I/O |

Sólo se ejecutan fixtures de bytes en memoria, con código real de roles,
Exchange/Session y consumidor RPG interpretado. No sockets, threads, polling,
raw mode, terminal física, main instalado, Worker/CALL o global dispatcher.

PASS focalizado: 15 pruebas nuevas, incluido el subfile en página 2 con error real
de fila, el CF inválido seguido de corrección/Enter, CA/cancel/EOF, ambos extremos
frente a wire inválido y duplicados, presupuesto, geometría, cierre y fallo de
escritura parcial. No se repiten las pruebas de autoridad ya cerradas sin cambios.

## Lo que sigue pendiente

La provisión autenticada del canal, asignación de operation por job, conducción
del event loop instalado, cancelación/deadlines asíncronos y entrada/contexto del
programa siguen siendo **código/integración ausente**, no sólo pruebas pendientes.
Conectar ese camino a serve_connection/execute_request requiere resolver primero
su relación con F09; este componente no autoriza ni evita esa operación excluida.
También falta aceptación instalada del conjunto. No cierre DDS/ABI/ILE general,
Db2, pools físicos, writers o ISO/full/ARM64/Alpine. Code for IBM i y TN5250 siguen
futuros diferidos; SLS/TIMI fuera. No se reintentan fuentes denegadas.
