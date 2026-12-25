# D04 — Acceso por registro

Estado: cursores del servicio PostgreSQL disponibles para los adaptadores de lenguajes. G06 permanece abierto.

## Contexto y operaciones

La interfaz interna `L400RCD` opera sobre la conexión de datos del job. Cada cursor identifica un PF o LF y un miembro. Su nombre es privado de la sesión; se admiten hasta 64 cursores abiertos por job. La resolución inicial utiliza bibliotecas calificadas o la lista de bibliotecas del job. Cada operación comprueba identidad del objeto, miembro y autoridades. Las aperturas aplican los [overrides del job](D04-file-overrides.md) antes de resolver y autorizar el destino.

| OP | Parámetros específicos | Resultado |
| --- | --- | --- |
| OPEN | FILE, LIB opcional, MBR (`*FIRST`), MODE (`*INPUT` o `*UPDATE`) | Abre antes del primer registro. MODE predeterminado: `*INPUT`. DETAIL(*YES) opcional devuelve identidad y esquema del cursor; por defecto sólo STATUS. |
| CLOSE | — | Retira el cursor y libera su cupo. |
| SETLL | KEYS o RRN, DETAIL opcional | Establece un límite inferior sin consumir un registro. Admite `*START` y `*END`. DETAIL(*YES) agrega FOUND/EQUAL sin registro ni bloqueo; por defecto sólo STATUS. |
| SETGT | KEYS o RRN | Posiciona después de la clave o prefijo; READP devuelve el último igual o menor. |
| READ | — | Lee el registro siguiente. |
| READP | — | Lee el registro anterior. |
| CHAIN | KEYS o RRN | Busca el primer registro de la clave o prefijo, o un RRN exacto en un PF. |
| READE | KEYS | Lee el siguiente registro si coincide con la clave o prefijo indicado; no salta claves intermedias. |
| READPE | KEYS | Lee el anterior si coincide con la clave o prefijo indicado; no salta claves intermedias. |
| WRITE | VALUES | Inserta en el PF y miembro abiertos. |
| UPDATE | VALUES | Modifica el registro obtenido por una lectura con bloqueo vigente. |
| DELETE | — | Borra ese registro del PF. |

Todas las operaciones requieren `ID`. `KEYS` es un array JSON de cadenas o null, en el orden de los campos clave. Para SETLL/SETGT, `KEYS(*START)` y `KEYS(*END)` establecen los extremos; un array vacío conserva el significado de inicio. READE y READPE requieren una clave explícita. `RRN` es un entero positivo de 64 bits, local al miembro y excluyente con KEYS. SETLL/SETGT por RRN requieren un PF sin claves; CHAIN por RRN admite PF con claves y continúa en el orden de su acceso. `VALUES` utiliza el mismo objeto JSON tipado que WRTPFM. WRITE, UPDATE y DELETE requieren `MODE(*UPDATE)` y operan sobre PF. Los parámetros ajenos a una operación se rechazan.

Ejemplo dentro de una sesión persistente:

```text
L400RCD OP(OPEN) ID(SALDOS) FILE(QGPL/SALDOS)
L400RCD OP(SETLL) ID(SALDOS) KEYS('["A001"]')
L400RCD OP(READ) ID(SALDOS)
L400RCD OP(SETLL) ID(SALDOS) KEYS(*END)
L400RCD OP(READP) ID(SALDOS)
L400RCD OP(CLOSE) ID(SALDOS)
```

El resultado estructurado incluye una tabla STATUS: `00` operación satisfactoria, `10` límite de lectura o clave distinta en READE/READPE, `23` clave o RRN no encontrado. Cuando existe un registro, la tabla siguiente contiene RRN y sus campos. Los errores de protocolo, autoridad o motor se informan mediante CPF; el programa debe comprobarlo antes de consultar STATUS. La API de buffers de [D07](D07-languages-abi.md) permite leer ambas tablas desde C y COBOL.

## Orden y consistencia

Las lecturas utilizan valores tipados y la dirección declarada para cada campo clave: ascendente por defecto, descendente mediante DDS `DESCEND`. NULL queda al final de cada componente ascendente y al principio de cada componente descendente. RRN ascendente desempata claves duplicadas y define el recorrido sin claves. La lectura inversa invierte todas las direcciones, incluida la de RRN. Los campos se convierten a texto después de ordenar. Las claves se convierten al tipo declarado; rigen las reglas NUMERIC de D04. Se rechazan claves de caracteres demasiado largas.

El cursor conserva la última clave y RRN; cada lectura solicita como máximo un registro. No carga el archivo completo ni está limitado a las 1.000 filas de una consulta de presentación. Se conserva el límite de bytes por resultado del servicio.

Los límites se comparan en el orden del acceso, incluso cuando combina componentes ascendentes y descendentes. SETLL incluye la clave en la siguiente lectura hacia delante y la excluye hacia atrás; SETGT aplica la regla inversa. Tras una lectura satisfactoria, cambiar de dirección obtiene el vecino estricto del registro leído. El fin de lectura, incluido un desacuerdo de clave en READE/READPE, es persistente en ambas direcciones hasta SETLL, SETGT o CHAIN. Una búsqueda CHAIN sin coincidencia deja el cursor agotado. Estas reglas son el contrato interno de Linux/400. La lectura sigue el aislamiento de la transacción del job; en READ COMMITTED, inserciones, eliminaciones o cambios de clave concurrentes pueden cambiar el recorrido. No se garantiza una instantánea del archivo durante todo el barrido.

Las lecturas en modo actualización requieren commitment control y bloquean el registro en PostgreSQL. UPDATE y DELETE exigen la identidad de la misma transacción que obtuvo el bloqueo. COMMIT o ROLLBACK, incluso emitidos como SQL, obligan a leer de nuevo antes de modificar. CLOSE no libera los bloqueos de una transacción activa. Un error invalida el registro seleccionado para actualización. Los cambios confirmados y el journal comparten la semántica de D04.

Antes de modificar, el servicio vuelve a bloquear la fila y comprueba su versión. Así detecta cambios posteriores a una lectura cuyo bloqueo se liberó mediante ROLLBACK TO SAVEPOINT, conforme a las [reglas de bloqueo de PostgreSQL](https://www.postgresql.org/docs/18/explicit-locking.html). Si el registro cambió o desapareció, la aplicación debe leerlo nuevamente.

## Verificación y pendientes

`test_runtime_database.py --records` verifica claves compuestas, duplicados, NULL, orden numérico, miembros, LF, cambios de dirección, límites por clave y RRN, huecos por eliminación, aislamiento de cursores, límite de apertura, bloqueos, actualización/borrado con rollback, sustitución del objeto y recorridos de 1.005 registros en ambas direcciones. `--dds` verifica direcciones mixtas, copias y correspondencia con índices y SQL ordenado. `--authorities` añade comprobaciones entre UID y revocación. `--cobol` utiliza CHAIN desde un programa compilado sobre un registro escrito por C.

Continúan pendientes overrides por llamada, FILE STATUS de COBOL y su integración con SELECT/FD/READ/WRITE y frontend RPG. La creación de campos anulables está disponible mediante [DDS](D07-dds.md); la prueba de cursores también conserva casos preparados desde el catálogo administrativo.

Las referencias de posicionamiento son [SETLL](https://www.ibm.com/docs/en/i/7.6.0?topic=codes-setll-set-lower-limit), [SETGT](https://www.ibm.com/docs/en/i/7.5.0?topic=codes-setgt-set-greater-than) y [READP](https://www.ibm.com/docs/en/i/7.4.0?topic=codes-readp-read-prior-record) de IBM i. El contrato anterior fija el subconjunto y las reglas propias de Linux/400.

El binding RPG prestado inicial está documentado en [D07EX](D07EX-rpg-caller-records.md): seis operaciones sobre esta interfaz, probado con almacenamiento sintético. Su integración al productor/entrada instalada y otros tipos/indicadores siguen pendientes.

El productor genérico del subconjunto DCL-F y SETLL está conectado en código en
[D07EZ](D07EZ-generic-rpg-record-program.md). Dos cuerpos nativos ejecutados con
motor sintético y dos ELFs enlazados/inspeccionados; entrada instalada y motor
real siguen sin ejecutar. NULL, claves parciales y cursores SQL combinados no
quedan soportados por ese perfil. La nota D07EX anterior describe su corte histórico.

[D07FC](D07FC-rpg-key-prefixes.md) conecta los prefijos de componentes de clave
del perfil RPG genérico al mismo puerto del caller. La metadata completa de OPEN
se conserva; las pruebas de ejecución nativa usan almacenamiento/SQL sintéticos,
sin aceptación de motor real ni entrada instalada.

[D07FD](D07FD-rpg-nullable-keys.md) conecta también claves nullable con máscaras
explícitas desde los operandos RPG y conserva esos prefijos/orden. Los cuerpos
interpretado/nativo usan el mismo caller bajo fixtures; Db2 y persistencia real
siguen sin calificar.
