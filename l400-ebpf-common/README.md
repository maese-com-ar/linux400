# Contrato compartido Linux/400

Biblioteca `no_std` utilizada por el runtime, el loader y los programas eBPF.

Centraliza los tipos de objetos, versión y configuración de política, identificadores de contadores y parser de autoridades. La política v2 compara el nombre completo de cada tipo; los prefijos históricos no conceden acceso.

Las autoridades distinguen proyecciones UID y GID, propietario y público. El parser por bytes y el acumulador de precedencia se comparten entre las pruebas de usuario y los callbacks del kernel.

Al incorporar un tipo, actualizar `VALID_OBJ_TYPES`, la validación del catálogo, sus reglas de acceso y las pruebas correspondientes. El [contrato de la política](../docs/architecture/kernel-policy.md) define el alcance vigente y los pendientes de calificación.
