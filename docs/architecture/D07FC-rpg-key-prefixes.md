# D07FC — prefijos de componentes de clave RPG

El perfil existente RPGREC1 acepta en CHAIN, SETLL y READE entre uno y todos
los componentes iniciales de la clave declarada. No cambia el esquema del
archivo: la configuración y el OPEN siguen comprobando todos los campos,
claves, direcciones, miembro y modo. No se admiten claves vacías, componentes
de más, componentes fuera de orden ni claves nullable. Cada expresión conserva
la conversión exacta al tipo de su componente antes de enviar una operación.

Es un prefijo de **componentes completos**, no de caracteres dentro de un campo.
En una clave `(DEPT CHAR(2), ID DEC(5,0))`, buscar `'A'` compara el valor CHAR(2)
`'A '`; no selecciona el departamento `'AA'`. No se añade sintaxis `%KDS`,
substring de claves, ALWNULL ni compatibilidad RPG/ABI IBM general.

CHAIN obtiene el primer registro coincidente del acceso. SETLL posiciona sin
consumir ni bloquear y `%EQUAL` indica coincidencia de los componentes enviados.
READE recorre sólo ese grupo; alcanzar otro grupo conserva el buffer y deja EOF
hasta el reposicionamiento explícito existente. El intérprete compara los
componentes tipados y el puerto del caller envía sólo los componentes presentes
por L400RCD, conservando el orden PF/LF, miembro, locks y transacción del caller.

No se infieren valores para completar claves. El OPEN conserva su comprobación
de metadata completa. Un request vacío/excesivo se rechaza localmente sin
despachar ni invalidar la sesión; errores posteriores al envío conservan el
tratamiento de incertidumbre y no provocan reenvío, reconexión o rollback.

Dos programas reutilizan el mismo productor genérico `rpg400c`:

- `prefix_scan`: SETLL/READE por departamento en un LF de dos componentes,
  con grupo existente, grupo vacío, suma decimal exacta y límites entre grupos.
- `prefix_adjust`: CHAIN por departamento en un PF, SQL parametrizado y UPDATE
  sólo sobre el primer registro elegido. COMMIT/ROLLBACK siguen instrucciones
  explícitas del programa o decisiones del caller; no hay cierre transaccional
  automático.

Las fuentes/configuraciones están en `source_tools/tests/record_programs`.
Las pruebas de cuerpos nativos usan Session, JobDriver, Server y wire reales
con tablas, SQL, locks y recibos **sintéticos**. Esto no acredita persistencia ni
aislamiento de un motor real. Los ELFs producidos por CLI se enlazan/inspeccionan;
sus main y la integración instalada no se ejecutan.

El contrato reutilizado es [D04, acceso por registro](D04-record-cursors.md),
que ya admite claves/prefijos, y su referencia funcional IBM de SETLL/CHAIN/READE.
La comparación de componentes de la sesión en memoria es la semántica local
existente; no atribuye ordenación de IBM a ese modelo. No se reintentaron las
fuentes IBM403 ni se adoptó un motor diferente de Db2 para el objetivo pendiente.

Quedan por desarrollar claves nullable y tipos/sintaxis fuera del perfil. Db2,
provisión de destino, instalación y aceptación ISO/full/ARM64/musl/XML permanecen
separados. F09, sus cinco archivos, historial/recuperación y Worker/CALL instalados
no se tocan ni ejecutan. No nuevas dependencias, permisos, servicios o conexiones.

Calificación:310 pruebas seleccionadas PASS, incluidas siete nuevas, sin ignored.
Dos ELFs enlazados/inspeccionados y siete casos negativos de CLI; dos de éstos
capturan primero fuentes nuevas y rechazan tipo/arity de prefijo con la
configuración real antes de crear el output. Clippy estricto core/tests,
frontend/source_tools, formato focalizado y compilación estática TUI PASS.
No se ejecutaron main instalados ni pruebas de motor real.

Recibos locales de Codex Cloud:
`evidence/d07fc-rpg-key-prefix-20261026/qualification.json`.
