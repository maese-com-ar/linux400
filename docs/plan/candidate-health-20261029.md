# Salud agregada del candidato Cloud — 29/10/2026

La [tanda posterior Aya/loader/BPF](aya-loader-bpf-validation-20261029.md) actualiza
Aya, repite757 pruebas Rust distintas y compila/analiza el objeto BPF offline.
Auditoría directa sin unresolved; LLVM opcional y calificación kernel siguen abiertos.

Checkpoint histórico. La [validación posterior de dependencias](userspace-dependency-upgrade-20261029.md)
completa la prioridad1 de esta lista y repite la regresión con752 pruebas Rust
distintas; sólo Aya sigue en `unresolved`, con la excepción LLVM aún pendiente.

Se volvió a medir `56df24dc2e0e90367003ab1027cd68b4c9fc9b54` como conjunto,
antes de elegir otro incremento. **Regresión funcional PASS; auditoría de últimas
versiones FAIL por cinco actualizaciones reales pendientes.** No es el gate
completo ni aceptación instalada de Linux/400.

## Corridas del mismo head

| Selección | PASS |
| --- | ---: |
| RPG completo, incluido productor nativo de informe | 29 |
| Caller COBOL records | 14 |
| SQL embebido | 21 |
| Biblioteca frontend completa | 48 |
| Vistas/decodificación de jobs | 8 |
| Compilador CL, backend predeterminado | 94 |
| Biblioteca TUI completa | 354 |
| **Total Rust distinto** | **568** |

El focal nativo está incluido en29; READ por clave está incluido en48, los
cursores RPG en29 y ENDJOB en354. No se suman de nuevo filtros o corridas previas.
Todos los tests seleccionados terminaron sin fallos ni ignorados.

También PASS: formato focalizado de todos los archivos Rust cambiados desde
la base recuperada, auditor estático COBOL con cuatro comprobaciones C syntax-only,
y Clippy estricto de frontend, caller, TUI y CL. Rust1.99.1; Cargo offline/locked,
sin features LLVM/BPF/COBOL opcionales. El productor RPG se ejecuta en proceso
con su perfil privado explícito; main ELF sólo compilado/inspeccionado.
TUI usa la escalación temporal de sockets ya autorizada. Los tres lockfiles
permanecen idénticos. [Recibo agregado](candidate-health-20261029.json).

## Coherencia revisada entre incrementos

- READ por clave conserva los offsets del layout validado y sólo decodifica
  RECORD KEY no nullable. WRITE/REWRITE siguen validando campos e indicadores
  completos. Los spans y Context/Context2 se conservan; el bridge sigue rechazando8.
- El fixture RPG guarda claves/RRN observados, separado del current/lock de una
  transacción. Eliminar una fila no obliga a localizarla otra vez; SETLL conserva
  el límite y EOF sigue agotado. Es coherencia del fixture con D04, no ejecución PG.
- El runner nativo selecciona artefactos de los mensajes Cargo actuales, separa
  el perfil normal del build-dependency y verifica sus hashes antes/después.
  El informe y SQL/records comparten los consumidores existentes.
- La confirmación ENDJOB usa identidad ya revalidada y vuelve a aplicar el mismo
  can_end del dominio actual. La prueba positiva conserva número, modo y estado
  observado, sin deducir salida a partir del acuse ni controlar un PID nuevo.
- Las94 pruebas CL conservan los contratos previos de parsing, declaraciones,
  aritmética/lógica exactas, monitores y generación C. No se agregaron operaciones
  CL o semántica IBM a partir de fuentes incompletas.

No se encontraron regresiones adicionales en estas selecciones. Los cambios
posteriores de esta entrega afectan sólo al auditor Python, sus tests y documentación;
las fuentes Rust medidas siguen idénticas al head anterior.

## Defecto reproducido y corregido en la auditoría

El auditor requerido por AGENTS comparaba el texto de la declaración con el
número de versión, por lo que `=1.0.154` no se reconocía como pin actual aun
cuando la metadata oficial indicaba1.0.154. La
[referencia oficial de Cargo](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#comparison-requirements)
documenta el comparador exacto. Se retira sólo ese prefijo y whitespace de la
comparación; el reporte conserva la declaración original. No se convierten
comparadores arbitrarios en versiones ni se implementa un resolvedor SemVer nuevo.
La excepción explícita LLVM22 también admite ese spelling exacto sin presentarla
como actualización completada.

TDD con manifests/lockfiles TOML y respuestas oficiales finitas: la fase roja
reprodujo el error de pins exactos y excepción LLVM; **cuatro tests Python PASS**
después. Los pins viejos y requisitos no evaluados siguen sin declararse actuales.
La corrida real corregida consultó29 crates y el manifiesto Rust: los cinco
falsos positivos desaparecieron, los cinco desfases genuinos permanecieron.
[Auditoría oficial fechada](dependency-audit-20261029.json).

## Próximos bloques, orden y dependencias concretas

| Orden | Trabajo pendiente | Dependencia / criterio para avanzar |
| --- | --- | --- |
| 1 | Actualizaciones userspace: cc1.9.0→1.10.0, rustix1.1.5→1.1.6, unicode-width0.2.2→0.2.3, xattr1.6.1→1.7.0. | Bloque coherente de manifests/locks y pruebas de generación C, UID/FD, xattrs/catálogo y render/ancho de celdas. Compatibilidad de las versiones nuevas todavía por validar; no se cambiaron pins en esta medición. |
| 2 | Aya0.14.0→0.16.0 y LLVM23 opcional. | Aya sale del rango0.14; requiere revisión de loader/BPF y su toolchain/gate separado. LLVM mantiene ABI22/resolución221.1.1 con excepción existente, sin calificación nativa23. Un bump aislado no acepta esos perfiles. |
| 3 | DELETE COBOL y DDS condicionado/SFLCTL. | Faltan reglas primarias completas enumeradas en las revisiones existentes. Páginas403 y secciones PDF502 no se reintentaron. Se necesitan fuentes accesibles/materializadas antes de fijar sintaxis, FILE STATUS, posición, indicadores y lifecycle. DELETE sigue rechazado. |
| 4 | Driver Db2 real. | SDK/headers/libdb2 exactos, plataforma, hashes, términos y contrato API completos de los [prerrequisitos](db2-driver-prerequisites-20261024.md). Sin esos insumos no se inventan bindings ni se adopta un driver simulado. |
| 5 | Backend durable17 y aceptación del sistema. | Faltan coordinación de estados activos/inciertos y efectos con runtime/sesiones/pools/logs. Mantener el gate y las exclusiones de Scheduler/Manager/F09. Instalación, journal/recuperación global, PTF y calificación física siguen separadas. |

El mapa [R01–R15/F01–F13](development-blocks-20261027.md) permanece abierto.
La corrección del auditor es un defecto concreto del control de mantenimiento,
no otra capacidad de producto ni el cierre de esas dependencias.
Sin nuevos endpoints IBM, motores externos, jobs reales, Oracle, cambios de
seguridad, descripción PR, merge, promoción o despliegue.
