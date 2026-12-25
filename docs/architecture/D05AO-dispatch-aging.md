# D05AO — Aging por oportunidades confirmadas de despacho

Continuación R05/F05 de43a7f924661f99a47a16fec3aaee88542c4aa986.
AGESTEP(1..1000|*NONE) de L400CRTJOBD/L400REVJOBD mide oportunidades elegibles
perdidas por punto de mejora. Creación omitida deshabilita; revisión omitida
conserva, *NONE limpia sólo la nueva revisión. JOBPTY base y RUNPTY no cambian.

Cada admisión captura aging_step y empieza con crédito0. Prioridad efectiva:
`JOBPTY - floor(credit/AGESTEP)`, con crédito acotado a `(JOBPTY-1)*AGESTEP`
(máximo98000). Desempate por número FIFO. Sin política se conserva la selección
anterior. No se inventa antigüedad para jobs legacy.

El claim calcula candidatos usando los filtros vigentes: Queued, calendario
debido, cola liberada, SBS activo, slots y recursos declarados. El ganador pasa
a Starting y cada otro candidato elegible con aging gana un crédito, en una
única escritura atómica durable. Ninguna consulta, tick sin claim, hold/release,
job futuro o sin recursos gana crédito. Held conserva el crédito previo. El
crédito pertenece a la oportunidad confirmada, aunque el launch posterior falle.
Persistencia incierta bloquea el scheduler; reopen interrumpe intentos activos,
sin reenviarlos ni repetir créditos. La garantía es condicional: un job que
permanece elegible alcanza prioridad1 tras como máximo `(JOBPTY-1)*AGESTEP`
claims perdidos y FIFO lo elige antes de nuevos prioridad1. No es una garantía
de tiempo de pared, cuota CPU o equivalencia IBM.

JOBD4 exige step presente/válido y queueID; lineage optativo según creación o
revisión. JOBD1..3 rechazan el campo. Clear generaJOBD3 con lineage. Policy se
captura/revalida por ID/digest antes de ejecución, sin refrescar admisiones.
Routing conserva aging de JOBD aunque la clase ganadora cambie RUNPTY/límites.
CLS4/RTGE2 no cambian. Scheduler14 conserva policy/dispatch_age acoplados y
valida quantum, tope y base. Legacy1..13 migra con ausencia; cualquier campo
efectivo en job/template se rechaza antes de migrar. Metadata64 añade AGESTEP al
final de parámetros de creación/revisión, sin alterar índices existentes.
ABI C/COBOL, protocolo, tipos y catálogo no cambian.

WRKJOB/WRKACTJOB añaden JOBPTY, EFFECTIVE_JOBPTY, AGESTEP, AGECREDIT, RUNPTY y
NICE_TARGET. El par step/crédito es NULL al deshabilitar; prioridad/nice es NULL
al heredar. Nice target es configuración, no medición actual. El decoder acepta
legacy sin todo el grupo y rechaza grupos parciales, incoherentes o fuera de
rango, incluso tablas vacías con headers incompletos. TUI de detalle muestra
base/efectiva, oportunidades y target; una respuesta inválida purga caché.

Validación Cloud x86_64/UID real:974 tests Rust distintos (973 en gate completo,
228→229 unidades TUI en corrida posterior;256 tests TUI totales, sin sumarlos de
nuevo),89 Python,36 checks nativos aging y30 RUNPTY, Clippy/formato/build, terminal
80x24, seis rechazos de peers no mapeados y RC/DDS67/smokes/backup frío/upgrade.
C real comprueba nice; DTAQ registra FIRST,SECOND,OLD,THIRD. Held no acumula;
crédito parcial1 sobrevive restart sin job activo y luego llega a2. Revisión,
clear, pinning, routing y payload adulterado se verifican antes de efectos C.
Pantallas80x24/132x27 muestran prioridades y purgan crédito ante grupo parcial.
Pruebas core usan fixtures explícitos para calendario, presupuesto, errores de
persistencia y crash/reopen; no simulan protección ARM64 ni identidades ajenas.

Evidencia: `evidence/job-dispatch-aging-20261019/VALIDATION.json` en el checkpoint
externo al árbol Git. Se conservan intentos iniciales: error de Clone sólo en
fixture de Response y Clippy push_str de carácter; corregidos y gates finales
verificados. Contrato previo inmutable en esa carpeta.

Siguen pendientes recursos/cgroups reales y operación completa de F05; retención,
ABI/lenguajes generales, journal/recovery/backups coordinados y aceptación
instalada de ISO/autenticación/C/batch/PG/persistencia/reinicio del alcance
original. No pruebas ARM64/BPF/ZFS, otra UID positiva, SCHED_BATCH real ni nueva
instancia PG. Cuotas externas actuales no verificadas, sin publicación remota,
instalaciones, credenciales, contenedores ni cambios del host. Integración futura
a develop; PR17 draft preservado, sin main/tag/release. Continuar trabajo
independiente después del checkpoint.
