# Preparación CL integrada y build script CL/dev — 30/10/2026

Primer incremento hacia CALL integrado, todavía sin activar un nuevo endpoint.
`compiler::cl_plan` valida un programa completo antes de efectos y ejecuta una
secuencia cerrada sobre un único host prestado. Acepta PGM/ENDPGM sin parámetros,
RUNSQL SQL('literal') y SNDPGMMSG MSG('literal'), compartiendo tokenización,
comentarios y comillas CL existentes. Conserva SQL y mensajes sin reinterpretar
variables dentro del literal; retorna el error original al primer fallo, sin
replay, cierre de contexto o COMMIT/ROLLBACK implícitos.

La [fuente primaria IBM RUNSQL](https://www.ibm.com/support/pages/run-sql-runsql-new-command)
establece ejecución en la activation group del invocador/programa, SQL de hasta
5000 bytes, diagnóstico al llamador y ausencia de COMMIT/ROLLBACK implícitos.
El host integrado local debe conservar su contexto ya abierto; esto no acredita
compatibilidad completa con activation groups IBM. Las cotas locales son fuente
64KiB, 128 operaciones y mensaje4096bytes; esta última es capacidad local y no
una afirmación de toda la semántica SNDPGMMSG IBM.

Variables, parámetros, IF/MONMSG, CALL anidado, RETURN, controles de transacción,
continuaciones y parámetros adicionales quedan rechazados en esta preparación.
No se ignoran comandos desconocidos ni se deriva a ELF/shell. El parser SQL y
la entrega autorizada de mensajes corresponden al adaptador existente del host,
no a una simulación dentro del plan. Las operaciones y el vector son privados;
no hay Deserialize, formato catalogado ni nuevo testigo de admisión.

## Pruebas locales

TDD: pruebas escritas antes del módulo; el primer compile registró módulo ausente.
PASS15 Rust con rustc1.99.1 directo, opt0/debug0:11 del plan y4 de la gramática
compartida. Cubren contexto/cursor/transacción del host de prueba, textos exactos,
error SQLSTATE original, error de mensaje sin repetir SQL, validación completa,
rechazo de argumentos/sintaxis/dinámicos y límites medidos en bytes. Son unidades
con host de prueba, no SQL real o aceptación de CALL. Clippy directo -Dwarnings,
formato del módulo y diff check PASS. No Cargo global/raíz/release calificado.

## Siguiente paso Cargo, acotado

Cinco pruebas Python de los dos guards PASS. El gate nuevo permite sólo la
invocación Cargo original del build_script_build6ea4951798b01bbb, default/dev,
RPG70833 y cc36ba exactos; probes permitidos, núcleo/runtime y features nativas
opcionales rechazados antes de ejecutar rustc. Argumentos sin reescribir.
El script tiene dos trabajos default: generar el módulo RPG de order_adjustment
y compilar el adaptador C PRTF. Sus ramas nativas adicionales son opt-in.

Se compiló realmente el ejecutable del build script; Cargo emitió su artefacto
fresh=false. **No se ejecutó el script ni sus generadores**: el paso siguiente
fue otra dependencia RPG normal, variante1c66191c1ce979a2, y el gate la detuvo
antes de rustc. Cargo global101, no PASS del runtime. El primer comentario de
progreso que situó la parada ante l400/generadores fue corregido tras el log.
RPG70833 es la dependencia de build;1c6619 es otra selección del grafo consumidor,
no se intercambian rlibs o fingerprints para cubrirla.

Presupuesto propio96MiB, piso final5,5GiB, deadline180s; ejecución0,452s,
pico muestreado14.000.128B y final6.008.889.344B. Guardas anteriores, reserva2GiB
y stop3GiB intactos. Sin otra poda, imagen, ventana SCRAM o cambio de permisos.
El runtime CL/dev0f4 anterior permanece protegido.

## Pendientes concretos

1. Calificar la dependencia RPG1c6619 con su invocación original y un presupuesto
   propio; después ejecutar el build script antes de estimar el núcleo. No
   confundir la restauración70833 o el script compilado con Cargo completo.
2. Conectar el plan a publicación/selección explícitas del objeto CL con captura
   estable de bytes/OBJID, autoridades y catálogo existentes. Nunca convertir
   un ELF legacy en resource3 ni aceptar datos como aprobación de código.
3. Adaptar RUNSQL y mensajes a la misma instancia Job/Session y fachada retenida,
   con cancelación y respuestas CPF originales. Revisar selección y aceptación
   antes/después, sustitución de objeto, batch y canal sin relajar gates.
4. Probar primero ese consumidor local; sólo después proponer otra aceptación
   real PG, que requiere nueva autorización. G06v2 sigue parcial y cerrado:
   el rechazo legacy/segundo contexto continúa vigente. No CI remota PASS,
   merge, deploy o preliminar completo.
