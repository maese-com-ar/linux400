# G06 v2 parcial y variante RPG restaurada — 30/10/2026

La tanda aprobada terminó en **73,669s de720s**, con **28 comprobaciones PASS**,
pero **G06 sigue parcial** por un contrato de CALL. Imagen/container/tmpfs,
fixture y archivos de passwords sintéticas retirados; sin error de cleanup o
cierre durable. [Recibo](g06-v2-and-rpg-recovery-20261030.json).

Preflight nativo sin DB: CRTSRCPF/L400SRC/CRTCLPGM reales por el servicio;
PGM clásico68.281.024B, dentro del límite128MiB, cierre durable y mismo
inodo/hash al abrir después con PG. Runtime real Cargo **CL-workspace/dev**,
PG18.6 fijado, SCRAM real, socket Unix y network none. No root-default/release.

Los28 se separan en un preflight, cinco controles de infraestructura y22
comprobaciones de datos/control/cursor básico. Incluyen las siete SQL/PF previas,
aislamiento, ROLLBACK/COMMIT visibles por otro job, restauración del baseline,
SQLSTATE22012, ausencia de filas/resultados mutados ante error, mismo job usable,
transacción fallida con rechazo25P02 de COMMIT y recuperación mediante ROLLBACK.
L400RCD OPEN/READ y primera clave pasaron. No sumar a los65 Rust unitarios ni
atribuir preservación del cursor durante CALL, que no llegó a ejecutarse.

CALL QGPL/G06CALL retornó CPF0001: `Resource job cannot enter legacy ELF/second SQL context`.
`own_services::execute_call` rechaza programas que no son resource3 cuando la
fachada está bound. El productor CL usado genera un ELF clásico, no una entrada
integrada revisada. Este límite es real y se conserva: no cerrar SQL/reabrir job,
crear otra conexión, cambiar UID o sustituir la aprobación para hacer pasar CALL.
No repetir una tanda integrada con ese mismo productor como si faltara sólo
orden/readiness. Hace falta un contrato/productor CL compatible con la ruta
integrada; no se inventó ni habilitó un ABI.

Pico muestreado2.225.758.208B bajo2,5GiB, mínimo3.835.564.032B sobre stop3GiB y
reserva2GiB. Final de la tanda6.061.244.416B; /tmp volvió exactamente al baseline.
Se cerró antes del desarrollo independiente siguiente; no otra adquisición PG.

## Reparación local RPG, sin rebuild del núcleo

Se materializaron por Cargo los outputs RPG70833 faltantes, con metadata
9c5600e0c4e8420c y perfil CL/dev aislado de l400: opt0/debug2, features vacías.
Un `RUSTC_WRAPPER` temporal permite consultas y **sólo** la invocación exacta de
RPG; reenvía todos los argumentos originales, sin copiar otro rlib, reescribir
fingerprints/flags, cambiar pins/perfil o ocultar dependencias.
[Contrato oficial del wrapper](https://doc.rust-lang.org/cargo/reference/environment-variables.html).

Tres pruebas Python verifican rechazo antes de ejecutar el compilador, igualdad
de argv y límites de identidad/perfil/rutas. Cargo registró compiler-artifact
RPG con fresh=false y ambos archivos presentes. No se afirma warm-reuse posterior.
La compilación se detuvo al siguiente build_script_build6ea4951798b01bbb antes
de ejecutar su compilador. **Cargo global exit101**, no PASS de runtime completo.
El script ya existente y runtime0f4 anterior se conservan; no se ejecutó una
reconstrucción monolítica ni se crearon outputs del leaf privado.

Operación local2,868s, crecimiento observado50.778.112B bajo128MiB, final
6.010.433.536B (~5,60GiB) sobre piso5,5GiB; reserva2/stop3 y guards anteriores
sin cambios. Este presupuesto es de la restauración posterior al G06 cerrado;
no amplía ni reinicia la ventana PG. Ninguna poda adicional. Los688 archivos
calificados y573 inputs del manifiesto G06 permanecen byte-idénticos después.

Siguientes frentes: evaluar el build script/default y generación de host dentro
de presupuesto antes del núcleo; completar el build aislado sin confundirlo con
root-default/release; resolver el contrato CL/resource-aware para CALL. El
preliminar, CI remota, merge y deploy no se dan por completos.
