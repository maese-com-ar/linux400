# D07CR — SEU abre el depurador puro del buffer actual

Brecha original R08/F07 identificada en D07BW: existían motor y vista síncronos
pero faltaba un driver de uso desde SEU. F21 sólo navega referencias. Esta tanda
conecta el editor con el motor puro existente;no añade un lenguaje,servicio,
almacenamiento,registro o ruta de recuperación. Base `d741beff`.

## Desarrollo implementado

- SEU F22(Shift+F10) captura una copia acotada/NUL-free del buffer RPGLE,incluyendo
  cambios sin guardar y modo sólo lectura. Una solicitud se consume una vez;
  mientras está pendiente no cambia el buffer. Regresar conserva texto,cursor,
  undo,modificado y revisión;no hay save/compile para iniciar el depurador.
- `source_tools::debugger::dialog` conduce el diálogo síncrono mediante un callback
  de panel/tecla/EOF/error. El crate sigue sin terminal,archivos,threads o servicio.
  Elegir FREE/COLUMN no inicia ejecución;F5 lo hace explícitamente. Usa iniciales
  de declaraciones y mapa de inputs vacío,anunciados en setup/ayuda.
- Breakpoints antes de iniciar,pasos/next/out/continue,ayuda e inspección reutilizan
  Debugger/View. Una invocación;terminado/detenido/error no admite replay/resume.
  EOF/UI error en pausa devuelve Stop cooperativo del intérprete;no se señaliza
  ningún proceso. Errores de UI no se convierten en éxito ni Continue.
- Screen expone hooks opcionales;App toma la petición y pinta/lee con el terminal
  existente. Comparte geometría centrada80×24/132×27. En ventana ilegible se
  rechazan teclas que puedan iniciar/avanzar;salir/detener sigue disponible.
  Se aplica la traducción común de teclas y se ignoran releases.

La invocación toma únicamente `Program::debug` y valores en memoria. Ese API no
despacha comandos,objetos instalados,SQL o archivos de registro. RPGLE con SQL,
DCL-F o llamada externa falla en setup antes de una ejecución. El acceso a fuente
catalogada conserva su servicio/autoridades previos;no se modifica su contrato.
El editor y sus comandos de compilación/CALL siguen usando sus rutas existentes.

## Evidencia y límites

Antes:una prueba de evento F22 real del editor falló,porque no preparaba el
depurador. Después:88Rust PASS(59 SourceTools,27 editor sin render,2 adaptadores
puros de App),18nuevos. Clippy TUI/lib y SourceTools/targets afectados y formato
PASS. Un clone innecesario y una expectativa de test que confundía Finished interno con Completed visible se corrigieron;sin allows/ignorados.

Los tests verifican antes de F5,snapshot sin guardar,readonly/undo/cursor,una sola
solicitud,breakpoints/pasos/resultados,perfil COLUMN real,ayuda sin avanzar,
EOF/UI error,fallo aritmético sin reejecución,tamaños y teclas no ejecutables en
ventana pequeña. Panels se renderizan en Buffer real80×24/132×27. Regressions
anteriores de carga/bytes/edición y debugger puro/SQL/I/O permanecen aplicables.
No se repiten suites del frontend/musl sin cambios ni se suman rondas preliminares.

Toolchain GNU previa1.99.1,sólo Cargo locked/offline;grupo musl D07CQ cerrado y
sin nueva ejecución. Código TUI completo compilado,pero App::run/terminal real,
PDM/SEU autenticados y runtime instalado no se ejecutaron. Root sintético vacío
antes/después de cada comando;no nuevoQHST,hook de auditoría intacto. No ensayos
F09 ni ejecución de sus cinco archivos pendientes o un equivalente.

## Siguiente aceptación que necesita autorización separada

Escenario concreto aún NO EJECUTADO:sign-on del sistema instalado→PDM abre un
miembro RPGLE autorizado→editar sin guardar→F22→elegir perfil→breakpoint/pasos→
volver a SEU y comprobar buffer/undo conservados y miembro en disco sin cambio;
repetir lectura/cancelación y80×24/132×27 con terminal real. Requiere autorizar ese
ensayo instalado,sus recursos/identidad/entorno y resolver previamente la exclusión
del grafo de servicio/historial F09 por el control correspondiente. Una aprobación
genérica de desarrollo o del grupo musl no lo habilita. No se intenta ahora ni se
extrae una entrada sin log,un launcher alternativo o un servicio para rodearlo.

Esto no impide desarrollo/test de componentes independientes. Quedan realmente
por desarrollar:entrada tipada de inputs en este driver,selección/bindings de los
perfiles SQL/I/O ya existentes,depuración nativa/ILE y resolución de programa
catalogado. Esas tareas tienen contratos/dependencias propias;no todas son F09.
No se inventó una ABI general ni se conectó persistencia por conveniencia.

PF/LF/SQL compartido general,Db2,recursos físicos y pools,journaling/recovery,
mantenimiento firmado operativo y distribución integrada conservan sus brechas.
Code for IBM i/TN5250 son futuros,SLS/TIMI/LIC de IBM no se implementan. Sin nuevos
accesos,credenciales,permisos globales,servicios,instalación,merge/tags/Actions,
despliegue,Andrex o backups. La limpieza sólo retira caché propio regenerable.
