# PostgreSQL/SQL: revalidación acotada actual — 29/10/2026

67 pruebas Rust SQL PASS:65 contratos/recursos/FFI y dos pruebas live antes
ignoradas, ejecutadas expresamente contra un fixture sintético autorizado.
Por separado,14 controles del motor PostgreSQL PASS. [Recibo](pg-sql-revalidation-20261029.json).
No cambia código SQL ni locks; PostgreSQL sigue activo. Las notas históricas
contradictorias sobre Db2 no se transforman en un bloqueo actual.

## Alcance comprobado

`l400-sql-session --features postgres-libpq`, Rust1.99.1/dev, locked/offline,
un job/sin incremental, mismo target. Primer guard detuvo Compiling
`l400-format-file`, fuera de la previsión inicial. Se resolvió el grafo offline
y calificó sólo el cierre exacto de seis paquetes locales; Cargo recompiló
tres paquetes locales, sin reconstruir dependencias externas o cambiar pins.
65 tests PASS/0 FAIL; las dos pruebas live permanecieron inicialmente ignoradas.
La sonda FFI verifica libpq17.11 real y rechazo de DSN vacío antes de conectar.

Después se ejecutó el mismo binario live, identificado por SHA, con un DSN
explícito hacia un servidor nuevo sintético:2 PASS/0 FAIL/0 IGNORE. Comprueba
parámetro ligado, valor NULL/indicador, no-data, SQLSTATE22012 de servidor y
preservación del host; cursor ordenado1/2/NULL/fin, cierre, COMMIT explícito y
transacción fallida que rechaza COMMIT antes de ROLLBACK. Sólo expresiones
sintéticas/VALUES, sin tablas de usuario, DDL persistente o fallback.

Servidor real PostgreSQL18.6, imagen oficial linux/amd64 fijada a
`postgres@sha256:3b0ef735388b2cb097fc29b8bb421d86d57d0ddbe7aa1fbd6493e06d65028503`.
Variante Alpine/musl del motor; los tests Rust y libpq17.11 siguen ejecutándose
en el host GNU. No acredita portar Linux/400 a musl ni sustituye la imagen
canónica Debian fijada por el runner de integración completa. Tampoco declara
18.6 como último stable upstream por inferencia del tag.

El runner D04 existente pasó14 controles: decimales exactos, claves duplicadas,
aislamiento de miembro, FK, rollback multiarchivo/journal, invisibilidad de
no confirmado, lock timeout, terminación de job, commit que sobrevive a SIGKILL
del postmaster, ausencia de insert no confirmado y recuperación de índice/journal.
Es calificación de primitivas del motor, no integración runtime/G06 o powerloss.

## Recursos y resultado incierto resuelto

Docker gestionado/vfs, sin privilegios o cambios del daemon. Imagen comprimida
120.046.199B, tamaño lógico303.728.840B; ninguno es cota física del almacenamiento
vfs por capas. La descarga pasó en83,76s. El presupuesto inicial conjunto
descarga+fixture de1,5GiB detuvo el arranque. La primera lectura indicaba ausencia,
pero el create de Docker terminó asíncronamente: el segundo readback encontró
exactamente el contenedor propio en estado created. Se verificaron ID, imagen,
labels, límites y volumen; se reanudó ese mismo fixture sin crear otro.
El primer recibo se conserva con reconciliación posterior, no se oculta el stop.

La reanudación no compiló/descargó/creó: presupuesto256MiB, mínimo inicial3,5GiB
para el contenedor ya asignado; pico observado41.287.680B. El fixture de los dos
tests live usó la imagen ya descargada, presupuesto768MiB y mínimo inicial4GiB;
pico665.477.120B. Estos presupuestos de ejecución no cambian el guard de
compilación4,5GiB. Ambos conservaron reserva2GiB y stop3GiB.

Ambos fixtures: memoria512MiB,1CPU,256pids, sin bind de fuentes o credenciales
generadas. D04 sin red/puertos; live sólo puerto efímero de loopback host para
la conexión libpq explícita. Los contenedores y sus volúmenes nuevos quedaron
retirados por su ciclo de prueba, con readback; no poda de archivos históricos.
Imagen nueva conservada en caché. Final live4.434.092.032B, unos4,13GiB.

## Límite y continuación

No repetir otra compilación: final inferior al mínimo vigente4.831.838.208B;
faltan aproximadamente398MB, antes de presupuestar el pico del siguiente bloque.
No bajar ese guard ni eliminar cachés/ELF adicionales sin autorización concreta.
Los binarios runtime antiguos del checkout basal no acreditan el head actual;
reconstruir el perfil raíz sería un trabajo aparte, no una repetición gratuita.

Pendientes de aceptación: servicio Linux/400 configurado, PF/SQL compartidos,
autoridades/cursores/transacciones a través de CALL y aplicación multilenguaje en
este head. Los331/484 checks runtime históricos no se reatribuyen a esta tanda.
El siguiente bloque pequeño LLVM puede especificar composición lógica conocida
según el C actual: TDD AND/OR/NOT, validación de operandos no elegidos,
CPF/RETURN/MONMSG y regresión de las siete suites con retención por identidad.
Es diseño siguiente, no implementación o prueba nueva. El preliminar sigue
parcial; no CI remota, merge, deploy o cambios al cuerpo del PR17.
