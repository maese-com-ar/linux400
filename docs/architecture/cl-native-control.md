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
