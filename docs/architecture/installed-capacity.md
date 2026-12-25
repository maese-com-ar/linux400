# Carga y latencia del sistema instalado

N03, N04 y N05 se observan desde una VM x86_64 con KVM. La instalación de
prueba debe haber completado ambos IPL desde la imagen bajo prueba. El
verificador coteja los hashes, la identidad del pool cuando corresponde y las
evidencias de instalación. Sólo abre `guest.qcow2` autocontenido de 16 GiB en
modo snapshot. Usa 4 vCPU, 8 GiB, sin red, sin carpetas compartidas y sin
dispositivos del host. Comprueba el SHA-256 del disco antes y después.
El agente y su catálogo son exclusivos de esa ejecución. El medio distribuible
queda intacto. Usar una cuenta sin privilegios y un directorio nuevo sobre SSD
con al menos 10 GiB libres. Revisar `storage.rotational` y verificar el soporte
físico si la plataforma oculta el tipo de disco. Desde el catálogo 115
se conservan las observaciones de `findmnt` y `lsblk` para el disco base
y para la ruta que contiene el snapshot temporal. Repetir la verificación
en las ubicaciones originales. Se comprueban también el identificador del
invitado, los parámetros de KVM, la sonda de carga, el modo de arranque
y el aislamiento del disco. Las mediciones anteriores se revisan con los
scripts de su propia revisión.

La sonda de referencia se arma con GNU cpio 2.15 en modo reproducible.
El comprobante conserva las huellas del kernel y del initramfs original,
la capa de prueba y la imagen combinada. También incluye los parámetros LSM,
la versión y el SHA-256 de QEMU. Si la instalación registró el emulador,
deberá coincidir antes y después de la carga. Con `--verify-only` se vuelven
a extraer el kernel, la configuración de GRUB y el initramfs de la ISO
comprobada. La capa se reconstruye a partir del código, el plan, la identidad
del invitado y el pool. Se comparan todas las huellas sin arrancar otra VM.
Guardar la revisión exacta del conjunto de pruebas cuando se ejecuten desde
un commit de verificación posterior al del medio.

Desde la raíz, después de la instalación UEFI de `test_release_rc.sh`, ajustar
las rutas al candidato y al directorio de evidencias.

```sh
root="$PWD/target/full"
set -- --iso "$root/linux400-full.iso" \
    --install "$root/rc-evidence/0.2.0/install-qemu" \
    --evidence-dir "$root/capacity" --seconds 86400
python3 -B scripts/test/test_installed_capacity.py "$@"
python3 -B scripts/test/test_installed_capacity.py "$@" --verify-only
```

En `degraded` elegir la ISO correspondiente. Para medir sólo el pico inicial
omitir `--seconds`. `--quick` reduce el conjunto a 4.000 filas y 20 salidas
para verificar el protocolo. La duración mínima se mide desde el fin de la
preparación. Una ejecución reducida o abreviada se identifica en `RESULT.json`.

## Diagnóstico por ronda

Para localizar picos de latencia, conservá los argumentos originales y
ejecutá la comprobación offline desde la raíz del proyecto. El comando
anterior deja esos argumentos en `"$@"` si se usa la misma sesión.

```sh
python3 -B scripts/test/capacity_report.py "$@"
```

El informe requiere `--iso`, `--install`, `--evidence-dir` y `--seconds`.
Para el pico inicial usá `--seconds 0`. Indicá `--quick` únicamente si se
eligió al medir. El lector primero vuelve a comprobar la instalación, el
disco, la capa de prueba y el registro serie con el mismo verificador de
carga. No reinicia el invitado. La salida JSON incluye las huellas de ISO
y consola, el commit, el plan, la duración efectiva y tres campos principales.

- `assessment` conserva los recuentos, los p95 globales y la decisión de
  N04. Cada percentil usa todas las muestras originales de esa operación.
- `stability` conserva los controles de N05. Una medición parcial sigue
  identificada aunque las latencias cumplan los límites.
- `rounds` muestra los trabajos y las transacciones de cada intervalo
  entre renovaciones de las sesiones. La secuencia de reversiones continúa
  al cambiar de ronda. Cuando hay muestras de recursos, se indica la
  mediana del RSS y el mínimo disponible de memoria y de ambos volúmenes.
  Cada operación de `latency` informa cantidad, p95, máximo, observaciones
  sobre el límite y si lo supera el p95 de esa ronda.

Con 18 consultas por ronda, el p95 de esa ronda es el máximo. Con 20
muestras de eco, una única demora puede superar el límite y dejar el p95
dentro del presupuesto. Revisá ambas situaciones. Los percentiles por
ronda sirven para investigar el incidente y se informan por separado
del global.

El código de salida 1 conserva el diagnóstico cuando N04 excede su
presupuesto o la prueba de 24 horas tiene observaciones pendientes.
Un error de argumentos o de verificación impide generar el informe.
El resultado 0 de una medición abreviada deja N05 abierto.

## Qué se comprueba

- Cuatro PF con 250.000 registros cada uno, clave única, 1.000 salidas con
  identidad y SHA-256 repartidas en 20 colas. Se verifican los recuentos,
  sumas de claves, cantidades y productos, colas y hashes antes y después
  del reinicio del servicio y PostgreSQL.
- En cada ronda se abren 18 sesiones de servicio y dos terminales de operador
  en PTY a 80×24 y 132×27. Se liberan 10 trabajos C retenidos en la cola y
  se exige que continúen en ejecución con el mismo PID durante las medidas.
  Cada trabajo actualiza 12 veces una clave propia. Se comprueban los 10
  resultados, el historial y los efectos persistentes.
- Por terminal se miden 10 pares de escritura y borrado y 10 pares de ayuda
  y retorno. El reloj se detiene al recibir los bytes que completan el
  estado esperado. Hay 18 búsquedas puntuales SQL por clave y 18 listados de
  una cola con 50 archivos. El p95 usa el valor de rango superior
  `ceil(0.95 × n)` por serie. El proceso devuelve error al superar 100 ms
  para eco o navegación local y 1.000 ms para consultas o listados.
- Las pruebas con `--terminal-pair` guardan por separado las series de las
  dos pantallas en `terminal_sessions.<etapa>.latency_ns` de `summary.json`.
  Incluyen OpenSSH entre dos huéspedes aislados, sin la carga de N03.
  `candidate_review.py` muestra el p95 de cada serie en `ssh_p95_ms` por
  arranque y geometría, aparte de las mediciones locales de N04. La medición
  remota corresponde a ese enlace privado.
- En las ejecuciones prolongadas se mantiene activo el servicio, se renuevan
  las sesiones y el lote cada hora y se registran recursos cada cinco minutos.
  Un escritor realiza una transacción aproximadamente cada 15 segundos y
  revierte una de cada cuatro. Otro trabajo comprueba el aislamiento y cada
  resultado. Los restantes consultan datos y listados. Se verifica cada clave
  tras el reinicio. Se rechazan muestras ausentes, identificadores repetidos
  y pausas de más de siete minutos entre observaciones de recursos.
- Conservar `guest.log`, `RESULT.json`, el recibo de instalación y las
  imágenes ensayadas. `--verify-only` recalcula tiempos y resultados desde
  la serie original. El segundo resultado JSON muestra la cobertura,
  la mediana horaria del RSS en KiB y los motivos que requieren revisión.

## Presupuesto propuesto para la referencia N05

Aplicar a las 24 horas de carga tras la preparación. La medición tiene que
cubrir al menos 86.400 menos 420 segundos entre la primera y última muestra
y contar con ocho observaciones o más en cada hora. Se exige un único
proceso de servicio y en todo momento al menos 512 MiB de memoria disponible
y 512 MiB libres tanto para PostgreSQL como para el catálogo. Se registra
si el disco de evidencias es SSD. Un almacenamiento desconocido requiere
evidencia adicional.

Marcar para investigación un aumento superior a 64 MiB entre la primera y
la última mediana horaria del RSS. También señalar más de 16 MiB en seis
medianas consecutivas de crecimiento estricto. Conservar los datos originales
para revisar picos, retención de trabajos y espacio consumido por WAL,
journal y spool. El umbral cuantitativo sirve para detectar desvíos. El
revisor independiente debe explicar todo crecimiento sostenido, incluso el
que quede por debajo del umbral. Los valores quedan sujetos a ratificación
G01. El verificador devuelve un error para una ejecución de 24 horas con
desvíos o datos incompletos. Un ensayo breve sólo puede aportar un parcial.
