# D11P · Pedidos, cierres y cortes de transacción con PostgreSQL 19

## Entorno y alcance

En el corte del 25 de diciembre de 2026, las pruebas usaron las fuentes de
negocio de `e37bd871049aa72eec842c86504b49334ab2e5c4` y el perfil Cargo
`release` con Rust 1.101.0. El manifiesto de 14 archivos del SDK local
tiene SHA-256
`81c3875acafc0974d3aac0a69be4eac8c37e1c3050ceb675255da1c2209398df`.
Los servicios son descartables y los datos sintéticos. La concurrencia de
los trabajadores del mismo UID se califica aquí por separado de las
[pruebas multiusuario instaladas](../plan/gates/README.md).

Una conexión de operación del mismo UID crea la cola privada y el
subsistema de dos puestos. El servidor comprueba la autoridad e identifica
cada objeto por su ID. Se conservan los límites de QBATCH. La sesión de
negocio mantiene su transacción y sus recursos. La recursión CL alcanzó
el límite de 16 niveles con el SDK optimizado y una llamada nueva funcionó
en el trabajo original. La primera ejecución de desarrollo había agotado
el plazo de 30 segundos antes de devolver el diagnóstico de profundidad.

## Cierre concurrente

En el recorrido [D11F](D11F-concurrency-batch-rc.md) se comprobaron
dos procesos nativos distintos y los dos backends bloqueados por el
trabajo de la prueba, uno directamente y el otro detrás del primero.
Al liberar el bloqueo, un trabajo completó el cierre y el otro registró
`SQLSTATE(23505)`. Se cotejaron el stock, los movimientos, la identidad
de los objetos, el control de cierre y el archivo de salida. La repetición
explícita dejó intactos los efectos.

El informe del controlador pasó 101 comprobaciones. La prueba inicial
registró 23 controles propios. Cada una de las tres reaperturas agregó
dos. Se verificaron cuatro procesos distintos y la misma instantánea
después de parada ordenada, caída del runtime y caída de la base.
El informe principal tiene SHA-256
`c92aa2540dc02f7b42b1930f51f43cdfc3eaaadf8304038a5c6a705e32a29031`.

## Protocolo de interrupciones

El escenario de [D11M](D11M-release-order-qualification.md) usa ahora
el contrato `order-entry-faults-v3`. La prueba genera nueve programas
derivados de los tres miembros C sin editar el código de producción.
La coordinación de la carrera inicial usa las dos colas privadas
antes de abrir la transacción.

- **Antes de COMMIT** el programa comprueba la identidad del backend y
  solicita un [bloqueo de transacción sin espera](https://www.postgresql.org/docs/19/functions-admin.html#FUNCTIONS-ADVISORY-LOCKS)
  con su PID nativo y su UID. El observador coteja la entrada de
  [pg_locks](https://www.postgresql.org/docs/19/view-pg-locks.html) con
  la base, el rol del trabajo SQL, el PID y WRKJOB. Debe existir un XID
  activo. Al terminar, desaparecen el bloqueo y el XID y se conserva el
  estado anterior. No se envían mensajes de cola desde una transacción
  pendiente.
- **Después de COMMIT** el programa anuncia el retorno exitoso del
  servicio por la cola privada y espera fuera de una petición del
  servicio. El backend ya no debe tener el XID. Queda un único efecto
  confirmado, sin acuse de la aplicación.
- En ambos puntos se comprueba de nuevo la identidad antes de
  `ENDJOB OPTION(*IMMED)`. El vencimiento a los diez segundos devuelve un
  error de la prueba. Se exige `Ended` con `Signal(9)` para cada corte y
  se comparan registros, importes exactos, existencias y movimientos
  con el cálculo independiente. No se mide un corte mientras PostgreSQL
  ejecuta el propio COMMIT.

El primer ensayo pasó las 11 carreras y los 9 cortes previos. En el
primer corte posterior la espera se hacía dentro de `RCVDTAQ`. El
servicio registró `Interrupted` al cancelar esa petición. El efecto
confirmado coincidió con el cálculo independiente, pero faltó la prueba
de terminación nativa. Se conservó el rechazo con SHA-256
`46322f42bf9f8b32073ce03e41152dfb562f4ce5aae8a66b08a2d97be9ad771a`.
Se cambió el lugar de la espera y se inició otra instalación aislada.

## Resultado de la repetición

El controlador completó 77 comprobaciones sin bloqueos. El recorrido de
negocio registró 32 y la fase inicial de carreras y cortes registró 49.
Cada reapertura verificó otros cuatro puntos. Estas cifras describen
niveles de la misma prueba y no se suman.

En las 11 carreras se ejecutaron 22 trabajos. Hubo 13 completados y nueve
rechazos de negocio previstos. Los otros 18 trabajos terminaron por señal,
nueve a cada lado del límite de transacción. El tiempo desde la señal de prueba observada
hasta la respuesta de `ENDJOB` fue de hasta 174 ms. En las cuatro
sesiones del servicio con PID distinto se cotejaron los mismos 40 trabajos,
sus resultados y registros. No hubo repetición de efectos.

| Informe | SHA-256 |
| --- | --- |
| Controlador | `d6e68da26a971198adf48fdabc4b8491d2610786bfbf50e650f7d03088736456` |
| Fase inicial | `31226b5d7170194d533778aaf663d2d4e3cf65b6160732cfc4d0c8fba7395d04` |
| Parada ordenada | `7f275559f60aef42aa3916477b6a283f079cd187dc0e3871b07775d070e8b0fe` |
| Caída del servicio | `0406c0c39c0028fa1cd44257b314678b1ce2cd081b52bf8191328746dcdf4031` |
| Caída de la base | `8d1c719f0f67b95abde9920c2f4b67eb0d1387b5f5084311f373475d99fee1cf` |

## Reproducción

Usar un checkout identificado, los binarios optimizados de ese checkout,
un directorio de evidencia nuevo y el entorno de GnuCOBOL y Docker de la
[guía de pruebas](../../scripts/README.md). El candidato debe contener los
mismos miembros de negocio que el árbol de trabajo.

```bash
python3 -B scripts/test/test_runtime_database.py --bin-dir "$sdk" --call \
  --order-entry --order-entry-faults --order-entry-candidate "$(git rev-parse HEAD)" \
  --evidence "$new/entry.json"
python3 -B scripts/test/test_runtime_database.py --bin-dir "$sdk" --call \
  --cobol --order-close --order-close-concurrency --evidence "$new/close.json"
```
