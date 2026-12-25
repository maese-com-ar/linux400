# Loader de Linux/400

Carga y adjunta los hooks de la política de objetos. Requiere BPF LSM habilitado, BTF del kernel y los privilegios necesarios para cargar programas BPF.

## Modos

| Modo | Comportamiento |
| --- | --- |
| `full` | Falla si no puede cargar los trece hooks. |
| `degraded` | Registra el error y continúa sin protección kernel. |
| `dev` | Tolera capacidades ausentes para desarrollo local. |

`--once` verifica carga y retira los hooks antes de salir. SIGINT y SIGTERM realizan el mismo retiro. `L400_BPF_PATH` selecciona un artefacto explícito; una ruta inválida produce error sin buscar sustitutos.

`--service-uid UID` configura una cuenta dedicada para mediar almacenamiento. Es la única cuenta autorizada a modificar los atributos `user.l400.*` y los nombres o enlaces de objetos etiquetados. No debe asignarse a una sesión ordinaria.

`--catalog-root RUTA` selecciona el árbol que se registra antes de adjuntar la política; el valor predeterminado es `/l400`. El runtime debe estar detenido: el loader mantiene su bloqueo de catálogo hasta completar el attachment. Luego puede iniciarse el runtime. El registro se reconstruye en cada inicio y falla ante un catálogo ocupado, errores de lectura o falta de capacidad.

## Estado

Publica `${L400_RUN_DIR:-/run/l400}/loader-status`, con modo solicitado, fase, hooks, versión, protección y brechas conocidas. Incluye el UID de servicio y la identidad física del catálogo para validar la dependencia del runtime. El estado `active` indica que los trece hooks fueron adjuntados. El perfil efectivo permanece degradado mientras no se complete la calificación de seguridad de la distribución.

Cada consulta verifica la identidad y vigencia del proceso registrado. Una caída, SIGKILL, cambio de arranque o identidad no verificable devuelve protección inactiva y fase `lost`. El reporte anterior permanece disponible como evidencia. Un lock impide ejecutar dos loaders sobre la misma instancia. Consulte el [contrato de la política](../docs/architecture/kernel-policy.md) para conocer el alcance verificado.

```bash
cargo build -p l400-loader
cargo run -p l400-loader -- --mode dev --once
l400-loader --status
```
