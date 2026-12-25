# Registro de calificación y aceptación

La [matriz](../verification_matrix.md) identifica pruebas y responsables. La
primera entrega requiere todos los puntos aplicables de G00 a G13. Un resultado
técnico favorable permite la revisión de los responsables. La aprobación de
producto, seguridad, operación y publicación se registra por separado. Conservar
el primer fallo y el resultado de la repetición con el hash que corresponda.

## Estado del corte del 25 de diciembre de 2026

La [calificación de RC18](../calificacion-rc18.md) distingue los
resultados de `0be8d35fa85e` de los ensayos de cortes anteriores.

| Control | Evidencia disponible | Pendiente |
| --- | --- | --- |
| G00–G03 | [Requisitos](../requirements.md), [trabajo](../work_packages.md), matriz R01–R15 y N01–N08, arquitectura D01–D10 y registros técnicos del repositorio. | Ratificar requisitos, presupuestos y decisiones con producto, seguridad, operación y QA. |
| G04–G08 | Pruebas de servicio y de terminal, usuarios locales, CL, C, COBOL, RPG, ORDAPP, cola, spool y revocación. | Revisar por perfil el alcance de los lenguajes, edición y depuración, autorizaciones, errores y recuperación de trabajos. |
| G09–G10 | RC18 superó UEFI, dos IPL, SSH, restauración funcional y PTF en ambos perfiles. N06 pasó en Degraded. | Verificar N06 Full y la actualización desde `0073ca52aa5a` con retorno en ambos perfiles. Conservar aparte la [serie anterior](../calificacion-0885105e.md). |
| G11 | Se conserva la [variabilidad de latencia de las series anteriores](../integracion-20261225.md), incluido el fallo de N04 en 17 horas de `0073ca52aa5a`. | Completar N03–N06 en un mismo par de medios actualizado y revisar los incidentes. |
| G12 | Planilla identificada por commit y dos huellas de ISO, con 32 observaciones vacías. | Jornadas con usuarios independientes y experimentados, registros originales y aceptación expresa. |
| G13 | Dos inventarios coincidentes en los 248 paquetes de Cargo y verificador offline. | Resolver las 16 declaraciones de licencia comunes y revisar las 29 restricciones transitivas. Obtener aprobaciones, firma y autorización de publicación. Verificar la entrega con un operador independiente. |

## Procedimiento de verificación técnica

1. Auditar [dependencias](../../DEPENDENCIES.md) y construir en limpio los
   perfiles `full` y `degraded` del mismo commit, con `RUN_E2E_INSTALL=1`,
   `L400_RELEASE_GATE=all`, `L400_APK_CACHE` y los insumos nativos y RPG
   fijados. Comprobar `artifacts/components.json` en `SHA256SUMS`. El revisor
   deja `N08-inventory` abierto en un medio anterior sin inventario y
   `F13-licenses` si quedan declaraciones de licencia pendientes.
   Usar [herramientas verificadas](../../DEPENDENCIES.md) en ambas
   construcciones y los ensayos posteriores. `N08-tools` señala un
   inventario sin las herramientas, firmware distinto del previsto o una
   versión desactualizada. La identidad de QEMU y los hashes de ambas
   imágenes de OVMF deben coincidir con la instalación, la migración y la
   recuperación de referencia. Conservar también `live` en ambos perfiles y
   `live-postgres` en degraded. El revisor reconstruye las pantallas a
   partir de los registros serie, vincula los identificadores del trabajo y
   coteja la ISO, el commit, QEMU, OVMF y los argumentos de arranque con la
   instalación. Si los registros live faltan por completo, informa
   `A01-live` pendiente. Un conjunto incompleto, modificado o una demo en
   full interrumpen la revisión. El ensayo de capacidad arranca el kernel
   directamente y compara el emulador con el de la instalación. Conservar
   cada directorio completo y su `rc-evidence/<versión>`. Para dev archivar
   la ejecución de `L400_RELEASE_GATE=dev-fast` y los ensayos de componentes.
2. En cada perfil ejecutar el [ensayo de carga de 24 horas](../../architecture/installed-capacity.md)
   y el de [pérdida del disco de 10 GiB](../../BACKUP_RESTORE.md#ensayo-de-pérdida-del-medio-con-10-gib).
   Usar directorios independientes. Conservar la huella fiable de los medios
   y la identidad de origen fuera de los directorios que se comprueban.
3. Desde el checkout del candidato, indicar en `FULL` y `DEGRADED` las rutas
   absolutas de ambos directorios `rc-evidence/<versión>`. Mantener los
   originales en sus ubicaciones. Usar `CAP_FULL` y `CAP_DEGRADED` para las
   mediciones de carga y `DR_FULL` y `DR_DEGRADED` para las de desastre.
   Usar `UP_FULL` y `UP_DEGRADED` para las pruebas de
   [actualización y vuelta atrás](../../architecture/D13G-upgrade.md).
   Tomar la ISO de partida, su SHA-256 y commit completo del inventario de
   procedencia de cada perfil, de forma independiente del informe de prueba.
   En `DEPS` indicar el informe generado con `--check-locks --media-tools`,
   `--berkeleydb` y `--alpine-cache "$L400_APK_CACHE"`. Usar en `DEPS_SHA`
   la huella SHA-256 conservada al realizar la consulta de versiones.
   El control de medios incluye los archivos nativos de LLVM y bpf-linker
   y las imágenes de desarrollo y prueba. Para volver a comprobar un
   informe histórico usar el revisor que corresponde a sus entradas.
   Guardar el formulario fuera del árbol de distribución.

```sh
umask 077
set -- --full "$FULL" --degraded "$DEGRADED" \
  --dependency-audit "$DEPS" "$DEPS_SHA" \
  --upgrade-full "$UP_FULL" "$OLD_FULL" "$SHA_FULL" "$COMMIT_FULL" \
  --upgrade-degraded "$UP_DEGRADED" "$OLD_DEGRADED" "$SHA_DEGRADED" "$COMMIT_DEGRADED" \
  --capacity-full "$CAP_FULL" --capacity-degraded "$CAP_DEGRADED" \
  --reference-full "$DR_FULL" --reference-degraded "$DR_DEGRADED"
python3 -B scripts/test/candidate_review.py "$@" --template jornada.json \
  --operator-notes notas-borrador.md --report revision.json --worksheet jornada.html
```

La revisión de dependencias es local. Usar Git con el commit de los
medios disponible y las mismas entradas que en el sondeo. La revisión
rechaza diferencias de fuentes, inventarios, sumas de paquetes,
declaraciones y herramientas. Un informe parcial o de otra revisión con
entradas distintas es inválido. Omitir el informe o conservar restricciones
que impiden usar las últimas estables deja `N08-dependencies` pendiente.
La fecha del informe fija el alcance de la consulta. Repetirla al empezar
un cambio en otro componente o al cambiar cualquiera de sus entradas.

El argumento opcional `--operator-notes` crea una copia de la guía del
operador para revisión. Incluye las huellas de los dos medios y del JSON
exacto de salida, los resultados técnicos disponibles y la lista de
pendientes. Preserva las decisiones que le corresponden al responsable.
Guardar el informe sin reformatear. Usar un directorio privado y nombres
nuevos para los archivos. `--report` guarda el JSON sin sobrescribir una
revisión anterior. Si se omite, se imprime en la salida estándar.

La opción `--worksheet` crea una planilla HTML local para el mismo par
de imágenes. Abrirla en un navegador con JavaScript. Funciona sin red,
sin instalar paquetes y sin guardar datos en el navegador. Completar los
códigos y las dos declaraciones por participante. Los roles iniciales
son editables hasta asignar recorridos. Para corregir un participante,
primero desasignar sus recorridos. Indicar el valor cero cuando proceda.
Un campo vacío sigue pendiente.

**Guardar borrador** descarga un JSON parcial. Comprobar la descarga
antes de cerrar y conservarla en un directorio privado. **Abrir borrador**
acepta el JSON original sin huellas de evidencia o uno guardado por la
planilla para estos medios. **Exportar registro** requiere los 32 recorridos
documentados y tres responsables distintos por perfil. También registra
los fallos y la ayuda recibida. Conservar la descarga completa aparte y
usar su ruta en `--form` en lugar de la plantilla vacía `jornada.json`.
QA coteja los archivos y el resultado de la evaluación por separado.

Si todavía no terminó la jornada de carga, para cada perfil se puede
sustituir `--capacity-full "$CAP_FULL"` por
`--baseline-full "$CAP_FULL" 600` y análogamente para `degraded`.
El último argumento debe ser la duración solicitada en el ensayo de ese
perfil entre 0 y 86.399 segundos. Se exigen el millón de registros,
las mil salidas y los mismos controles de concurrencia y latencia.
Las mediciones abreviadas dejan N05 pendiente. Una ejecución con `--quick`
sólo comprueba el protocolo. La revisión muestra por separado el p95
de SSH en los dos arranques y las dos geometrías.

Para repetir la revisión usar las pruebas del mismo commit y conservar
`install-qemu/guest.qcow2` en la ruta original. El [inventario de pasos](../../../scripts/test/fixtures/installed_checks.json)
enumera los controles exigidos al invitado en su orden de ejecución.
Si cambia un recorrido, revisar el inventario junto con la prueba.
No derivarlo de una ejecución que se pretende aprobar. El verificador
compara por separado los registros de sesión, los del kernel y el disco
original. Una huella actualizada sobre un registro parcial es insuficiente.

El primer comando de revisión devuelve 1 con N07 pendiente. También se puede
generar la plantilla sólo con ambos directorios de RC. El verificador explicita
qué mediciones faltan y marca A10 pendiente en cada perfil sin migración
y reversión verificadas. Rechaza mezclar versiones, commits, archivos de arranque,
registros o medios alterados y evita sobrescribir una plantilla previa. Tras
recoger las observaciones, conservar el formulario y un archivo depurado por
recorrido en un directorio privado `$FILES`. Usar nombres sin extensión
como `full-A01`, `degraded-A01` y `full-A10-corte`. Cada archivo puede
contener un conjunto de evidencias del mismo ejercicio. Revisar el contenido
antes de incorporarlo. El índice sólo lee los nombres previstos.

```sh
python3 -B scripts/test/workday_review.py --form jornada.json \
  --files "$FILES" --output jornada-con-huellas.json
python3 -B scripts/test/candidate_review.py "$@" \
  --workday jornada-con-huellas.json --workday-files "$FILES" \
  --operator-notes notas-jornada.md --report revision-jornada.json
```

El primer comando sólo completa las huellas inicialmente nulas y conserva el
original. Rechaza cualquier respuesta humana incompleta, una huella anterior
que no coincide o una salida ya existente. El segundo compara las 32 huellas,
las dos ISO y el commit. Sin los archivos deja N07 pendiente. El informe
conserva el SHA-256 del acta y los recuentos de archivos comprobados y
contenidos distintos. Cotejar las referencias compartidas con sus autores.
Se requiere revisión humana del contenido, la experiencia y la independencia
de los participantes.

En la instalación, la recuperación, la migración y las PTF, el revisor
reconstruye cada redibujo de terminal hasta la indicación de cursor
visible. Conserva las celdas que no cambiaron y comprueba en orden
la sesión, los comandos, los mensajes de éxito y la fila devuelta por
SQL. Los marcadores aislados en el flujo de bytes son insuficientes.
Ante un fallo, conservar el informe original y producir otro ensayo en
un directorio nuevo.

El código 0 sólo indica coherencia de las evidencias verificadas. El código
1 requiere revisar la lista `pending`. El código 2 indica parámetros o datos
inválidos. El revisor coteja por separado el origen confiable de los hashes,
las actas y sus evidencias, los incidentes y el alcance real de las pruebas.
Una revisión favorable de la evidencia automática no autoriza publicación.

Para la [preparación y verificación sin conexión](../../ENTREGA.md), redirigir
la salida JSON de la revisión a un archivo privado nuevo. Conservar también
el código de salida. El campo `archive_manifest_sha256` del inventario de
cada perfil identifica el archivo exacto de sumas del medio revisado.
Cambiar las copias archivadas sin repetir la revisión impide preparar el
mismo paquete.

### Aplicación en el disco degradado

Con KVM, tras el control de usuarios de la ISO en contenedor, la prueba
de aplicación se repite en un snapshot privado del disco de instalación.
La consola ya debió registrar la asignación y revocación de permisos de
NEWOPER. Se comprueban la lectura del registro original antes y después,
el diagnóstico del servicio sin loader ni cgroup por trabajo, el modo de
soporte, la persistencia en ext4 y la salida final. También se exigen todos
los controles de aplicación del inventario compartido con full.

Para repetirlo sobre una instalación anterior que ya tenga los controles
de consola, fijar `DEGRADED` al directorio de evidencias de la versión,
`ISO` al medio correspondiente e iniciar la prueba con un destino nuevo.
Conservar el commit de los scripts si se usa una versión posterior a la de
la ISO. La segunda invocación reconstruye la capa de prueba y comprueba el
registro de la sesión, el binario de QEMU y el disco original.

```sh
set -- --degraded-orders --iso "$ISO" --install "$DEGRADED/install-qemu" \
  --evidence-dir "$DEGRADED/installed-degraded"
python3 -B scripts/test/test_installed_capacity.py "$@"
python3 -B scripts/test/test_installed_capacity.py "$@" --verify-only
```

El revisor incluye `application_snapshot` si encuentra este directorio.
El resultado de una instalación anterior sin esta serie conserva el alcance
del contenedor y las pruebas UEFI originales. Los arranques de aplicación
no aportan duración ni muestras a N03–N05.

## Jornada A01–A11 y cinco incidentes

Para organizar las dos jornadas de cada perfil y reunir los 32 registros,
consultá la [guía operativa de RC18](jornadas-rc18.md).

El responsable de QA reserva equipos de laboratorio, dos geometrías de terminal
y datos descartables. Un operador, un responsable de seguridad y un programador
con experiencia AS/400 o IBM i completan ambos perfiles. Una persona puede
cubrir varios roles. Se necesitan al menos tres participantes reales por
perfil. Registrar sus códigos P001, P002, etc. y los roles asignados
`operacion`, `seguridad` o `programacion`. Verificar su experiencia e
independencia. No incluir nombres, contraseñas ni llaves en la plantilla.

| Caso | Tarea y evidencia esperada |
| --- | --- |
| A01 | Instalar en blanco, configurar zona, fecha, red y acceso, entrar localmente y por SSH. Comprobar segundo IPL y perfil efectivo. |
| A02 | Crear dos operadores y grupo en WRKUSRPRF. Desde dos sesiones cambiar lista de bibliotecas, usar homónimos por tipo, contrastar QTEMP, otorgar y revocar. |
| A03 | Crear miembros, abrir STRSEU, editar y compilar CL, C, COBOL, RPG, DDS y SQL. Navegar desde un error, corregir, depurar, llamar entre lenguajes y provocar un enlace inválido. |
| A04 | Tomar dos pedidos simultáneos por pantalla. Probar cancelación y stock insuficiente. Cotejar precios y saldos por SQL y registros. |
| A05 | Retener cola, enviar cierre, liberar, cambiar prioridad, terminar un trabajo y revisar pendientes, historial y salidas tras reinicio. |
| A06 | Capturar y dejar escapar un mensaje. Contestar desde QSYSOPR, probar DTAQ con espera y consultar área de datos desde el trabajo correcto. |
| A07 | Revisar páginas, importes, cola, retención, liberación, salida y denegación de acceso al informe ajeno. |
| A08 | Contrastar la misma decisión de autoridad por terminal, programa y SQL. QA aporta la prueba independiente del acceso directo Linux y su auditoría. |
| A09 | Guardar un objeto bajo carga, retirarlo en el entorno descartable, recuperar la versión, el contenido y las autoridades. Revisar rechazo de copia alterada y recuperación de la máquina. |
| A10 | Revisar firma, requisitos e inventario. Aplicar el PTF autorizado de laboratorio, comprobar nuevo IPL, retroceder y revisar datos y servicios. |
| A11 | Consultar estado, mensajes, valores, almacenamiento y soporte. Probar un servicio y el apagado local confirmado. |
| A05-bloqueo | Identificar y finalizar un trabajo bloqueado. Verificar liberación, resultado y ausencia de ejecución duplicada. |
| A08-denegacion | Revocar con sesión activa. Verificar el rechazo inmediato y el registro accesible sólo a los autorizados. |
| A06-error | Corregir un error de aplicación a partir del diagnóstico. Comprobar que el pedido fallido no dejó un débito. |
| A09-perdida | En otra máquina recuperar datos y diario desde el respaldo preservado. Verificar el último cambio confirmado. |
| A10-corte | Recuperar el mantenimiento interrumpido y confirmar inventario, arranque y conservación del pedido. |

En cada recorrido registrar el código del participante, segundos, pasos,
consultas de ayuda integrada, pasos inesperados, errores, finalización,
asistencia del desarrollador, uso de shell y reconocimiento de conceptos y
teclas. Documentar las teclas F1, F4, F5 y F12 donde correspondan, la
geometría y las diferencias observadas en una evidencia depurada. Guardar
su SHA-256 en `evidence_sha256`. Una tarea puede necesitar varios usuarios.
El registro identifica al responsable que la completa.

Son 16 observaciones por perfil. Los dos recorridos de incidentes y operación
normal se evalúan juntos dentro de cada perfil. Se exige completar todas
las tareas críticas sin shell y al menos 90 % sin asistencia del desarrollador.
Se permite la ayuda integrada. Revisar con los participantes cualquier concepto
no reconocido y resolver las brechas funcionales antes de firmar el acta.
Cuando cambie un medio, el formulario anterior queda como evidencia histórica.
