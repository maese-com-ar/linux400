# D03A — Contrato granular opt-in (WIP)

## Alcance implementado

`libl400::auth_granular` es una evaluación pura para callers confiables, no un endpoint autenticado ni un formato activo de xattrs. No lee credenciales ambientales, no cambia permisos y no se conecta automáticamente a `messaging::Store`. Su inclusión no altera `auth.rs`, D03, el kernel, QSYSOPR ni autoridades existentes. No acredita compatibilidad completa IBM i ni acepta gates.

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

EXCLUDE representa cero derechos. `Grant` serializa JSON `{ "version": 1, "rights": 9 }` para un remitente. El decoder rechaza versiones futuras, bits desconocidos, campos desconocidos, duplicados, números negativos y campos ausentes. Un registro válido no demuestra identidad ni autorización para instalarlo. Los derechos individuales de objeto aún no tienen endpoints separados.

SendMessage exige OBJOPR+ADD; Read exige OBJOPR+READ; ReplyMessage exige el agregado USE vigente más ADD; RemoveMessage exige USE más DELETE. La ejecución y modificación genérica conservan requisitos explícitos. La precedencia se mantiene: propietario ALL, entrada privada incluso EXCLUDE, unión de grupos presentes incluso todos EXCLUDE, público y finalmente denegación. La unión coincide con el máximo de los agregados actuales; combinaciones granulares pueden reunir derechos entre grupos. Cada operación requiere obtener identidad y grants actuales: no conservar una decisión positiva entre operaciones.

`projection()` devuelve el máximo agregado íntegramente contenido en el grant. Un remitente proyecta EXCLUDE, evitando que la proyección le conceda lectura. Esta proyección conservadora NO basta para habilitar una política activa: el servicio necesita el detalle y el acceso directo/kernel necesita contrato/calificación propios. No escribir proyecciones durante el arranque.

## Migración propuesta, todavía sin activador

1. Bajo lock exclusivo de catálogo y autoridad administrativa autenticada, capturar identidad estable del objeto, propietario y bytes exactos de todos los xattrs de autoridad/version/manifest/grupos, incluidas ausencias. Verificar primero las consistencias v2/v3 actuales. Rechazar versión desconocida, corrupción o metadata parcialmente granular; nunca reparar mediante permisos vacíos.
2. Resolver explícitamente cada perfil/UID y grupo/GID contra el catálogo/NSS confiable. Rechazar nombres sin binding, aliases ambiguos, IDs duplicados o cambios de binding. No inferir IDs de una petición ni convertir faltantes a PUBLIC. Preservar exactamente la precedencia y cada agregado, incluido EXCLUDE. Una propuesta no puede omitir grants originales ni añadir grants ajenos.
3. Preparar un documento granular versionado vinculado a identidad y hash del snapshot, junto con backup byte-exacto y proyección conservadora. Revisar equivalencia de todas las entradas y conservar propietario. Una migración de representación no concede derechos nuevos, ni sustituye la política QSYSOPR por recomendaciones IBM.
4. La aplicación será explícita y journaled: comparar nuevamente snapshot/identidad/bindings bajo el mismo lock; cambios concurrentes invalidan el plan. Escribir formato, marcador de versión y proyección en una transacción recuperable. Lectores legacy deben negar versiones activas que no puedan evaluar; ningún fallback puede devolver una autoridad antigua tras revocación.
5. Rollback explícito requiere que el estado actual coincida íntegramente con el candidato instalado. Una revocación posterior, cambio de propietario/binding o edición granular invalida el rollback: restaurar ciegamente el backup podría restablecer acceso revocado. Recuperación de journal debe decidir mediante identidad y hashes, nunca por fecha.

No se implementó aún un aplicador: sería inseguro activar la representación antes de integrar validación legacy, autoridad de la operación, journal y consumidores kernel. No hay migración automática ni modificación de sistemas existentes. Continuar con parser documental/bindings/planes verificables y fixtures sintéticos; después integrar el servicio de mensajes y la revalidación. Las pruebas de persistencia incierta, revocación concurrente, múltiples UIDs, recuperación y kernel siguen pendientes para esa integración.

## Evidencia del bloque

Siete unit tests verifican 1.250 combinaciones de precedencia legacy, mínimo privilegio del remitente, operador sin administración, EXCLUDE/revocación, unión de grupos y override privado, rechazo de grants inválidos y las 1.024 proyecciones posibles sin escalación. Son pruebas del contrato puro; no acreditan autenticación, autorización de QSYSOPR ni aplicación de migración.
