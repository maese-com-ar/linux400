# D03A — Contrato granular opt-in (WIP)

## Alcance implementado

`auth_granular` conserva la evaluación pura; `service::authority` agrega un documento granular opt-in para MSGQ, evaluación ligada a UID/perfil y GID/etiqueta, y migración explícita journaled. `auth.rs` niega lectores/mutaciones legacy sobre metadata granular y evalúa identidades tipadas mediante proyección conservadora. [D05B](D05B-inquiries.md) enlaza el servicio de inquiries autenticadas. No hay activación automática ni endpoint remoto de migración; se ejecutaron únicamente fixtures temporales/sintéticos. La activación en configuraciones reales requiere autorización separada. No se modificó QSYSOPR existente ni se acredita compatibilidad completa IBM i/kernel/full o aceptación de gates.

La necesidad procede de [IBM Support: Restricting Users to the QSYSOPR Message Queue](https://www.ibm.com/support/pages/restricting-users-qsysopr-message-queue), verificada el 2026-10-08: agregar a la cola puede habilitarse mediante OBJOPR+ADD sin lectura; responder exige USE+ADD; retirar mensajes exige USE+DLT. CHANGE permite al operador responder sin exigir ALL. La tabla siguiente conserva explícitamente los agregados Linux/400; no afirma equivalencia general de todos los tipos IBM.

| Bit | Derecho | USE | CHANGE | ALL |
| --- | --- | --- | --- | --- |
| 1 | Object operation | Sí | Sí | Sí |
| 2 | Data read | Sí | Sí | Sí |
| 4 | Data execute | Sí | Sí | Sí |
| 8 | Data add | No | Sí | Sí |
| 16 | Data update | No | Sí | Sí |
| 32 | Data delete | No | Sí | Sí |
| 64 | Object manage | No | No | Sí |
| 128 | Object existence | No | No | Sí |
| 256 | Object alter | No | No | Sí |
| 512 | Object reference | No | No | Sí |

EXCLUDE representa cero derechos. `Grant` serializa JSON `{ "version": 1, "rights": 9 }` para un remitente. El decoder rechaza versiones futuras, bits desconocidos, campos desconocidos, duplicados, números negativos y campos ausentes. Un registro válido no demuestra identidad ni autorización para instalarlo. El documento activo `user.l400.auth.granular` agrega version=1, object_id, owner/owner_uid, users UID/perfil/grant, groups GID/perfil/grant y public opcional. AUTH version=4, flat y manifest SHA-256 deben coincidir exactamente con el documento y el objeto; grupos legacy deben estar ausentes. Parser acotado a 32 KiB con campos/IDs/perfiles duplicados, versiones o bits desconocidos rechazados. MSGQ debe ser archivo regular sin aliases/symlinks, con identidad persistente y propietario consistente. Los derechos individuales de objeto aún no tienen endpoints separados.

SendMessage exige OBJOPR+ADD; Read exige OBJOPR+READ; ReplyMessage exige el agregado USE vigente más ADD; RemoveMessage exige USE más DELETE. La ejecución y modificación genérica conservan requisitos explícitos. La precedencia se mantiene: propietario ALL, entrada privada incluso EXCLUDE, unión de grupos presentes incluso todos EXCLUDE, público y finalmente denegación. La unión coincide con el máximo de los agregados actuales; combinaciones granulares pueden reunir derechos entre grupos. Cada operación requiere obtener identidad y grants actuales: no conservar una decisión positiva entre operaciones. Coincidir sólo UID o sólo perfil niega la entrada privada; un grupo con GID presente y etiqueta incorrecta aporta EXCLUDE, nunca desaparece permitiendo caer en PUBLIC más permisivo.

`projection()` devuelve el máximo agregado íntegramente contenido en el grant. Un remitente proyecta EXCLUDE, evitando que la proyección le conceda lectura. Esta proyección conservadora NO basta para habilitar una política activa: el servicio necesita el detalle y el acceso directo/kernel necesita contrato/calificación propios. No escribir proyecciones durante el arranque.

## Migración explícita WIP, sin activación remota/automática

1. Bajo lock exclusivo de catálogo y autoridad administrativa autenticada, capturar identidad estable del objeto, propietario y bytes exactos de todos los xattrs de autoridad/version/manifest/grupos, incluidas ausencias. Verificar primero las consistencias v2/v3 actuales. Rechazar versión desconocida, corrupción o metadata parcialmente granular; nunca reparar mediante permisos vacíos.
2. Resolver explícitamente cada perfil/UID y grupo/GID contra el catálogo/NSS confiable. Rechazar nombres sin binding, aliases ambiguos, IDs duplicados o cambios de binding. No inferir IDs de una petición ni convertir faltantes a PUBLIC. Preservar exactamente la precedencia y cada agregado, incluido EXCLUDE. Una propuesta no puede omitir grants originales ni añadir grants ajenos.
3. Preparar un documento granular versionado vinculado a identidad y hash del snapshot, junto con backup byte-exacto y proyección conservadora. Revisar equivalencia de todas las entradas y conservar propietario. Una migración de representación no concede derechos nuevos, ni sustituye la política QSYSOPR por recomendaciones IBM.
4. La API `Migration::apply` exige contexto autenticado coincidente y obtiene lock exclusivo del catálogo; aplica mediante journal: comparar nuevamente snapshot/identidad/bindings bajo el mismo lock; cambios concurrentes invalidan el plan. Escribir formato, marcador de versión y proyección en una transacción recuperable. Lectores legacy deben negar versiones activas que no puedan evaluar; ningún fallback puede devolver una autoridad antigua tras revocación.
5. Rollback explícito requiere que el estado actual coincida íntegramente con el candidato instalado. Una revocación posterior, cambio de propietario/binding o edición granular invalida el rollback: restaurar ciegamente el backup podría restablecer acceso revocado. Recuperación de journal debe decidir mediante identidad y hashes, nunca por fecha.

`Migration::prepare` conserva snapshot exacto e identidad dev/inode sin mutar; exige metadata legacy canónica/recalculada y bindings resolubles, sin aliases duplicados. `apply` re-prepara bindings bajo el lock antes del journal. `rollback` requiere snapshot del candidato íntegro, administración vigente y bindings todavía iguales. Métodos necesitan un contexto del broker, no identidad recibida por wire. El caller debe suministrar el mismo lock del runtime; no hay comando público que los invoque.

El plan reversible está en memoria; el journal/audit conserva bytes anteriores de las acciones. Reconstrucción de planes y tooling de rollback después de reinicio siguen pendientes. Se prueba recuperación de una aplicación parcial inyectada sobre un journal real, no corte eléctrico ni migración de producción. Administración/UI de grants granulares, recuperación incierta específica mediante proceso terminado y contrato kernel/full permanecen abiertos. Lectura/mutación legacy de un documento activo falla en lugar de sobrescribir o conceder derechos extra. No convertir un remitente append-only en USE para resolver acceso directo.

## Evidencia del bloque

Siete unit tests verifican 1.250 combinaciones de precedencia legacy, mínimo privilegio del remitente, operador sin administración, EXCLUDE/revocación, unión de grupos y override privado, rechazo de grants inválidos y las 1.024 proyecciones posibles sin escalación. Son pruebas del contrato puro. El bloque posterior agrega diez pruebas de formato/evaluación/migración: journal/contexto/lock, compatibilidad owner/público, rollback byte-exacto, revocación, bindings ambiguos/cambiados, UID/GID con PUBLIC permisivo, corrupción/proyección y recuperación de aplicación parcial. Las pruebas de migración usan contexto confiable de fixture; el endpoint se verifica por separado con SO_PEERCRED real y ACLs sintéticas. Ninguna prueba aplica una migración a QSYSOPR ni acredita full.
