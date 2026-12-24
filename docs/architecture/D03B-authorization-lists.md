# D03B · Listas de autorización

Una entrada vincula un nombre de perfil con su UID verificado y otorga
`*USE`, `*CHANGE` o `*EXCLUDE`. No se delega `*ALL` mediante la lista.
Se admite una sola lista por objeto y hasta 32 perfiles y 32 objetos por
lista. En orden de precedencia se evalúan el propietario, la autoridad privada,
la lista, los grupos del perfil y el público. Una exclusión privada prevalece
sobre el permiso de la lista. Revocar la autoridad privada vuelve a exponer
la decisión de la lista.

## Catálogo de objetos

`CRTAUTL` crea un objeto `*AUTL` privado en QSYS. Crear o eliminar exige
`*ALL` sobre QSYS. Consultar exige `*USE` y editar exige `*ALL` sobre la
lista. Vincular o desvincular requiere `*ALL` sobre la lista y el destino.
Una edición con `REV(n)` rechaza una revisión obsoleta. Cada cambio de
miembros o vínculos incrementa la revisión. Para eliminar se exigen lista sin
destinos, revisión vigente y confirmación.

Se admiten bibliotecas ordinarias y, dentro de ellas, programas, colas de
datos, áreas y archivos de catálogo. Se excluyen QSYS y QTEMP como destinos,
los perfiles y los objetos con contrato de autoridad granular. Mover,
eliminar o reemplazar un destino y las copias selectivas que perderían el
vínculo requieren desvincularlo antes. Usar la copia coordinada del sistema
para preservar el conjunto.

La cabecera `L400-AUTL-1` identifica el portador. El estado
`user.l400.autl` registra perfiles, revisiones e identificadores de los
objetos. El atributo `user.l400.auth.autl` de cada destino identifica la lista
y qué entradas del manifiesto provienen de ella. El servicio valida los
vínculos de ida y vuelta y prepara todos los cambios antes de escribir el
registro de recuperación del catálogo. Cada destino usa las proyecciones
habituales de manifiesto y UID. El LSM consulta la proyección local del
objeto. El registro permite terminar un cambio interrumpido, sin prometer
visibilidad simultánea de varios inodos para procesos ajenos al servicio.

`DSPAUTL` muestra miembros y destinos. `DSPOBJAUT` distingue las entradas
heredadas. `CHKOBJINT OBJ(QSYS/nombre) OBJTYPE(*AUTL)` comprueba cabecera,
UID, referencias y proyecciones. Ante una discrepancia hay que investigar
la identidad o recuperar el catálogo coherente. No editar xattrs a mano.

## Verificación

Las pruebas de `service::catalog::autl` cubren dos objetos, exclusiones,
cambios de UID, revisión obsoleta y reemplazo de destino.
`installed_catalog_probe.py` usa tres sesiones reales del servicio.
`installed_authority_probe.py` agrega la comprobación de lectura sobre un
descriptor abierto en el perfil full. En degradado se comprueban las
decisiones del servicio y se informa la falta de protección del kernel.
