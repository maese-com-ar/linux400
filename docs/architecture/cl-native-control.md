# CL · Control de trabajos en un proceso nativo privado

Esta prueba optativa ejecuta cinco procesos independientes. Cada uno tiene
su propio planificador, directorio de trabajo y espacio de PID. El lanzador
comprueba la huella de la biblioteca de pruebas y de la fuente C antes de
ejecutarlas. Se usa una imagen local de construcción Alpine x86_64 con
`cc`, sin montar carpetas ni sockets del equipo. Dentro de cada contenedor
se ejecuta como UID y GID 65534, con raíz de sólo lectura, sin red externa
ni capacidades. El almacenamiento temporal está en RAM.

Desde el mismo checkout usado para la compilación, con Docker accesible
sin elevar permisos, el target musl y un enlazador musl configurado, usar
la imagen de desarrollo ya comprobada y un directorio de evidencia nuevo.

```bash
set -euo pipefail
umask 077
binary=$(cargo test --locked -p l400 --lib --target x86_64-unknown-linux-musl \
    --no-run --message-format=json-render-diagnostics |
    python3 -c 'import json,sys
binary, = (e["executable"] for e in map(json.loads,sys.stdin)
           if e.get("reason") == "compiler-artifact"
           and e["target"]["name"] == "l400" and e["profile"]["test"] and e["executable"])
print(binary)')
image=$(docker image inspect --format '{{.Id}}' "$LOCAL_ALPINE_SDK_IMAGE")
scripts/test/test_private_native_control.sh "$binary" "$image" "$NEW_EVIDENCE"
(cd "$NEW_EVIDENCE" && sha256sum -c SHA256SUMS && sha256sum -c inputs.sha256)
```

Validar la procedencia de la imagen antes de usarla. El identificador local
y la versión de Alpine se cotejan en la ejecución. El script no descarga
la imagen. Los hashes de entrada remiten a las rutas originales. Una
recompilación puede reemplazar el binario en esas rutas.

## Cómo interpretar cada caso

1. Sin intervención, el programa debe ejecutar ambas llamadas dentro de
   la alarma original de ocho segundos. Se cuentan 64 sentencias, dos
   respuestas correctas y las dos devoluciones de recursos. Si falla, el
   lanzador se detiene antes de realizar maniobras de control.
2. HLDJOB durante el servicio debe ser rechazado. Un proceso detenido no
   alcanzaría a demostrar la suspensión del motor ni del préstamo de SQL.
3. ENDJOB inmediato requiere una sentencia en ejecución, intención durable,
   publicación de la cancelación, observación explícita por el motor,
   retorno con error, devolución del recurso, recolección del proceso
   correcto y estado final `Interrupted`. Un error genérico de recursos
   o la desconexión del interlocutor dejan el caso sin acreditar.
4. El cierre controlado sin SQL verifica la limpieza una vez y retiene el
   espacio de la sesión. Se exige recuperación desde `SessionRetained`.
5. Con demora cero se conserva el espacio de la sesión sin adjudicar la
   limpieza. Se exige recuperación desde `Requested`. En ambos casos
   se verifica `RecoveryRequired` y se impide la repetición.

El observador se limita a los controles del motor, sin introducir esperas
ni ejecutar código del proveedor como parte del punto de observación.
Los rechazos por frontera ocupada ocurren antes de la intención durable.
No se reenvía una orden de resultado incierto. Cada ejecución deja sus
registros. Un fallo en una carrera real se investiga aunque otras
ejecuciones hayan pasado. Este ensayo no habilita nuevos comandos de
servicio ni acredita `Ended`, borrado de QTEMP o recuperación tras IPL.

Ver la [revisión de la terminación controlada](cl-controlled-stop-review-20261031.md).

## Desconexión y rechazo de un comprobante

Una desconexión completa, la cancelación del servicio o el vencimiento
observados durante la invocación invalidan su comprobante. Esto incluye
una interrupción entre la salida efectiva del motor y la lectura del
resultado por el servicio. Salir del ámbito que detectó la causa no
rehabilita el comprobante. Una nueva invocación comienza con su propio
registro. El medio cierre de escritura del cliente sigue permitiendo
una respuesta.

En las compilaciones de prueba el evento `EngineAmbientRefusal` guarda
la primera causa observada. El diagnóstico se toma en la misma consulta
de la frontera. Al valor de la causa se suma uno si la bandera del
trabajo ya estaba activa al leerla.

| Valor sin bandera | Valor con bandera | Causa observada |
| --- | --- | --- |
| 2 | 3 | Cancelación externa al trabajo |
| 4 | 5 | Vencimiento |
| 8 | 9 | Desconexión del interlocutor |

En los registros anteriores, 0 y 1 sólo indican la bandera. No permiten
atribuir la causa a una desconexión. Ninguno de estos valores satisface
el requisito de observar la cancelación explícita en el motor.

### Cancelación durante la autorización

Comprobar la identidad, el manifiesto y los permisos puede llevar tiempo.
Al terminar la validación del programa y otra vez después de autorizar el
comando, se comprueba si sigue vigente el pedido. Comparten este control
CLJOB1 y las llamadas del contexto autenticado, incluidos los cambios de
variables por referencia, SQL y mensajes. Si la validación falla, se
conserva su error. Una cancelación detectada después de una validación
exitosa impide continuar y devuelve `Interrupted` al llamador.

La comprobación es cooperativa. Una orden posterior puede coincidir con
un efecto ya iniciado. Antes de decidir si corresponde reintentar hay que
verificar la transacción, la salida y el estado del trabajo. El error de
autorización o interrupción por sí solo no acredita la limpieza.

### Ejecuciones del 25 de diciembre

El mismo binario de pruebas anterior a la corrección, con SHA-256
`ec6b2f7b1ee93cfb3455ecc9033c2fe71eb3403caa8cabda5a147a1695569578`,
se usó en dos ensayos con procesos nuevos.

- En el primero hubo 239 negativas de admisión por frontera ocupada
  en el caso de demora cero. Las llamadas terminaron sin que se pudiera
  acreditar esa interrupción. Pasaron los otros cuatro casos.
- En el segundo se observó demora cero con conservación de la sesión.
  El caso inmediato produjo `Interrupted`, bandera activa y rechazo de
  causa externa sin constancia de cancelación explícita dentro del motor.
  Pasaron los otros cuatro casos.

Ambos informes se mantienen separados del ensayo anterior que aprobó
los cinco casos. Las huellas de los inventarios de estas dos ejecuciones
son `1b9801cd3ba90cfef9f7f9a63aae1f58046a562fe805024c1cc6024251918b84`
y `aa0b56f32d5a23d2cc99199a2b2cf82d05fbce85641dac881734175ef45cba4d`.

En `4463925f8f8f` se identificó la causa del rechazo en el caso inmediato.
Después de la intención y la activación de la bandera, el motor registró
`EngineAmbientRefusal(9)` por desconexión simultánea. Devolvió un error
de recursos, se recolectó el proceso y el estado final fue `Interrupted`.
Faltó la observación explícita del motor. Pasaron cuatro de cinco casos.
SHA-256 del binario de pruebas
`e00b6ed862181999b30d919b376cbf3adec27cf5dab4abd7a6eb0d9e4bae1435`
y del inventario
`7a6359e4ca50b63b2b0a3f8def8bed0b5c946029ea89a36dc5d0528dad67715d`.
