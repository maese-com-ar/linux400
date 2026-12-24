# D13G · Actualización sobre un disco independiente

La transición admitida parte de Linux/400 0.2.0 con 173 comandos de
sistema (esquema 103) y catálogo PostgreSQL 7. El destino contiene 190
comandos (esquema 113) y catálogo 8. Los dos medios deben corresponder
al mismo perfil, `degraded` o `full`. La versión 0.2.0 por sí sola no
identifica el nivel. Se cotejan las definiciones completas de los comandos.

## Alcance y vuelta atrás

`UPDSYS` se ejecuta en el medio nuevo, desde la consola de rescate, sin
sesiones activas y sin red. Se presupone que el operador verificó la ISO y
su procedencia. Una huella calculada sobre el mismo archivo descargado no
acredita su origen. El [procedimiento de copia](../BACKUP_RESTORE.md)
explica cómo separar la copia cifrada, la clave y la huella.

La actualización parte de una restauración completa. Sólo se escribe en
el disco vacío que se confirmó al cotejar el inventario. El disco original
permanece desconectado. Se conservan EFI, kernel, distribución base,
PostgreSQL 19, identidades, historial de mantenimiento y claves de
confianza. La instalación debe estar en el nivel inicial, sin PTF cargadas,
programadas o activas, sin una transición previa y con su configuración de
compiladores original. Si falla un requisito posterior a la restauración,
se retira el destino aunque ya contenga datos válidos.

| Punto de control | Evidencia exigida | Efecto de una interrupción |
| --- | --- | --- |
| Copia | Huella externa, autenticación, geometría, particiones y lectura de control | Descartar la réplica parcial |
| Preparación | Perfil, clúster, inventario de archivos de sistema, espacio, biblioteca QSYS y GUID del pool en full | El original y la copia siguen disponibles |
| STAGING | Marcador de instalación incompleta y registro en el disco nuevo | El supervisor impide iniciar el servicio |
| PENDING | Archivos y comandos verificados y sincronizados | El primer IPL comprueba la instalación y exige catálogo 7 |
| TRYING | Transición registrada antes de arrancar el servicio de datos | La siguiente apertura se detiene. Volver a recuperar desde la copia |
| CONFIRMED | Catálogo 8 sin listas heredadas, servicio listo y comprobaciones del perfil | Aperturas posteriores exigen el nivel 8 |

`l400_upgrade.py` prepara y verifica el contenido de `/opt/l400`,
`/lib/l400`, las cabeceras, los archivos de copia de COBOL y los programas
de instalación y consola enumerados en `TOOLS`. Compara rutas, modos,
destinos de enlaces admitidos y SHA-256 del contenido. En los comandos de
QSYS preexistentes sólo se reemplazan las cinco propiedades de definición
`user.l400.cmd.*`. Se preservan el identificador y las autoridades del
objeto. Los comandos nuevos proceden de una inicialización aislada del
medio. Una colisión o una definición local alterada detiene la operación.

Para volver al nivel anterior, apagar y desconectar el destino. Arrancar
el original o recuperar la copia con `RSTSYS` en otro disco vacío. El
retroceso vuelve al estado de esa copia. Mantener el sistema fuera de
operación hasta confirmar la aplicación. No ejecutar el servicio anterior
sobre el catálogo 8 ni conectar dos copias del mismo disco o pool.

## Comprobación

Las pruebas `test_upgrade_catalog.py` y `test_upgrade_system.py` ejercitan
xattrs reales, colisiones, perfiles, estado de PTF, cambios de contenido
y cortes antes de completar el IPL. El ensayo de instalación toma dos ISO
y sus respectivos commits y SHA-256. Preparar un directorio nuevo y usar
`--require-kernel` para full. Omitirlo únicamente para degraded.

```sh
python3 -B scripts/test/test_ci_iso_install.py \
  --iso "$ISO_ANTERIOR" --iso-sha256 "$SHA_ANTERIOR" --source-commit "$COMMIT_ANTERIOR" \
  --upgrade-iso "$ISO_NUEVA" --upgrade-sha256 "$SHA_NUEVA" --upgrade-commit "$COMMIT_NUEVO" \
  --work-dir "$EVIDENCIA" --accel kvm --require-kernel
```

Repetir con `--verify-only` para validar el expediente. Se requieren
máquinas separadas para guardar, actualizar y restaurar el nivel anterior.
La prueba arranca el disco actualizado dos veces sin la ISO y compara el
estado de ORDAPP con el anterior y el recuperado. Contrasta los niveles de
ambos catálogos, las marcas de área de datos y SQL y, en full, la identidad
del pool. El ensayo de actualización y el de PTF usan instalaciones
independientes.
