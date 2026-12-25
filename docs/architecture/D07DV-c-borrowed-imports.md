# D07DV — productores C con contexto prestado

24/10/2026. R08/R09/F07, continuación de [D07DT](D07DT-borrowed-producer-imports.md)
y [D07DU](D07DU-rpg-borrowed-imports.md). Productor y consumidor C propios,
estáticamente enlazados con el host, usan el grafo acíclico y presupuesto A3/E2
existentes. Sin instalación, loader arbitrario ni compatibilidad ABI IBM/ILE.

## Interfaz explícita y asociación

`l400_service_borrowed_v1.h` define la primera interfaz C de este perfil. Sus
host/call llevan **abi_version2**, mientras perfil/receta son borrowed-imports-v1
y descriptor2. La interfaz anterior ABI1/context:none se conserva. No se castea
una función ABI1 a la entrada nueva de tres argumentos. El generador anterior
`Export::c_header` ahora rechaza contextos prestados; éstos requieren
`c_borrowed_header`. Cada header incorpora la firma completa y rechaza prefijos
incompatibles. El header de un Import fija su alias explícito y firma target.

`c::borrowed::registry` es una asociación **unsafe** deliberada: el host acredita
que revisó código propio ya enlazado, su layout S, payload y headers. Verifica
orden/igualdad de exports y declaraciones de imports con el perfil antes de
construir estado. El artefacto incluye receta ABI2 y el perfil canónico con
referencia, OBJID, digest y Export completo. Las verificaciones del grafo previas
a factories y los límites de8nodos/32imports siguen vigentes. Los hashes fijan
integridad de datos; no acreditan procedencia ni autorizan ejecutar un binario.

Las entradas reciben estado E2 privado, Call y Host inmutables prestados. Host
contiene únicamente callbacks de trabajo, enter/leave e invoke por alias. No
expone Owner, credenciales, raw SQL ni reset de presupuesto. Un bridge Rust de
stack vive hasta que termina esa entrada. C no puede retenerlo, falsificarlo,
serializarlo, modificar el host, usarlo desde otro hilo ni hacer unwind. Los
spans válidos/alineados/disjuntos siguen siendo responsabilidad del código propio;
comprobar null/alineación no prueba accesibilidad de memoria arbitraria. **No es
un sandbox C**. A3/E2 no protege frente a código nativo malicioso registrado por
el propio host.

## Llamadas, presupuesto y aceptación

El callback sólo admite aliases declarados y Call ABI2 con firma/formales exactos.
Copia alias e inputs antes de entrar: pueden referirse al buffer de salida anterior sin
alias vivo al callee. Usa el grafo existente, sus pins, permisos, guards exclusivos
y residencia por job/versión. La validación de spans y copias se comparte con
ABI1; antes de escribir un byte se comprueban todos los tipos, capacidades y
rangos escritos. El callback de aceptación permanece infalible al copiar. Un
status no cero no modifica bytes ni longitudes del caller. Ya pueden existir
efectos del proveedor: no se promete rollback.

Los generadores de imports balancean el scope externo; los cuerpos propios cargan
trabajo y sus frames locales. Todo se descuenta del mismo Budget del root,
incluidas ramas/llamadas repetidas. Rechazo de trabajo/scope o alias no declarado
queda marcado aunque C capture status9 e intente devolver éxito. Frames sin
cerrar y refunds de scopes ajenos siguen rechazados. Los demás status reutilizan
el mapeo local existente (contrato, entrada, capacidad, proveedor, autoridad,
estado o error interno), sin inventar equivalencias CPF. Los errores privados se
retienen si deja de ser válida la autoridad/versión del grafo.

El contrato es cooperativo; no cuenta CPU ni impide que C omita un callback. No
cambia cgroups, procesos, permisos del host, AUTL o políticas de recibos.

## Ejecución y evidencia

Feature local `native-service-borrowed-c-tests`: cc compila C11 propio con warnings
como errores y lo enlaza estáticamente al test host. No crea un servicio o main
instalado. La raíz llama dos veces a ADD de la misma hoja y consulta contadores
privados. Se verifican CHAR, IND, INT16 y decimal canónico superior a2^53 (echo
exacto, sin afirmar aritmética decimal C), salida24/48, estado compartido de hoja
y aislamiento por job. El flujo completo consume10unidades/3llamadas/5niveles;
los presupuestos menores rechazan con efectos anteriores conservados.

Los negativos cubren firma/ABI incorrectos antes de entrar al hijo, pins y tablas
incompatibles, capacidad/rangos solapados, metadata/retorno nativo inválidos,
error tras efectos, rechazo capturado y scopes desequilibrados. El propio
consumidor C verifica bytes/longitudes centinela ante un callback fallido antes
de devolver el status. También se comprueban autoridades, reemplazo, inputs,
cierre, alias compartido con buffer de salida y reproducción byte a byte de los cuatro headers generados.

45 pruebas únicas PASS (10 nuevas/35 regresiones),2 generadores manuales ignorados.
Regresiones incluyen C ABI1 real, grafo Rust, productor RPG prestado y binder.
Clippy estricto expandido, formato y check TUI se registran en el recibo D07DV.

## Código pendiente y exclusiones

COBOL requiere un bloque propio: Sources/shims de entrada, copybooks y puente de
frame que transporten el Host prestado, más adaptación del estado y Runtime/Lease
existentes. Su API actual utiliza `c::Definition`/ABI1 y no se convierte por cast
ni se declara soportada por este header. No se inició una implementación parcial.
Los grafos de esta tanda comparten un tipo Provider C; combinar C/RPG/COBOL en un
mismo grafo requiere asociación de estado/código explícita posterior. No es un
linker o ABI binaria general.

Empaquetado/comandos/configuración e integración instalados del perfil prestado
siguen pendientes. F09/cinco archivos y equivalentes, AUTL y registro17/sidecars
instalados permanecen intactos. No Worker/CALL, motor Db2, pools físicos,
instalación o aceptación ISO/full/ARM64/musl/reinicio. Code for IBM i/TN5250 futuros
y SLS/TIMI/LIC excluidos conservan su estado.
