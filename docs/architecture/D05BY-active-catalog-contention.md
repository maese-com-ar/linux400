# D05BY — Contención de catálogo con C y batch activos,21/10/2026

D05BX evitó lecturas de catálogo en sondeos sin candidato. Conservó fallos con
C activo sin certificar su causa RPC. Este incremento trata ese circuito original
F05/F08: RCVDTAQ con WAIT positivo, asociación del worker y mutaciones de fuentes
competían por el catálogo y devolvían error ante una ocupación transitoria.

## Reproducción antes del cambio

Cuatro pruebas nuevas fallaron con el producto anterior: recepción FIFO/keyed
WAIT1 bajo writer30ms, asociación bajo writer30ms y CRTDTAQ bajo reader30ms.
El filtro también seleccionó una prueba anterior que pasó; ese quinto resultado
no es una prueba nueva. La primera reproducción nativa con12ADDPFM pasó y se
conserva: la carrera era intermitente. Un fixture más fuerte copia64miembros
fuente bajo una exclusión y luego agrega12miembros mientras C espera en DTAQ
WAIT10, CLS.TIMEOUT15 y un segundo job permanece encolado. El SDK anterior falla
tras23checks, Exit12; la nueva instrumentación registra exactamente:

```
NATIVE_RPC code=3202 detail=Catalog busy; queue attempt not executed
request=RCVDTAQ DTAQ(QGPL/PROFREL) RCVFMT(*HEX) MAXLEN(1) WAIT(10)
```

Esto establece una reproducción actual; no inventa el código que faltaba en el
log histórico de D05BX. No hubo fallas de cuota ni cambios de seguridad.

## Espera antes de efectos y presupuesto único

RCVDTAQ analiza WAIT0..30 sin buscar o mutar objetos. WAIT positivo fija un único
vencimiento monotónico a la entrada; incluye adquirir catálogo y cada sondeo
vacío, sin reiniciar el reloj. Ante WouldBlock espera hasta2ms por paso sin
retener store/cola. Con el guard vuelve a revisar kernel, pending, NSS, grants,
identidad y forma de cola. Cancelación, poison y vencimiento impiden consumir;
WAIT0 conserva CPF3202 inmediato. No reintenta un error de backend, flush,
mutación o transporte y no reconecta ni repite una recepción incierta.

La asociación batch usa la misma adquisición cancelable, valida nuevamente
perfil/NSS/grupos/JOBD/JOBQ/SBS/IDs/pins y comprueba cancelación antes de grabar.
Asociación y CALL comparten el límite efectivo capturado host/CLS. Los deadlines
anidados sólo pueden acortarlo. Una prueba con CLS.TIMEOUT1, catálogo ocupado
300ms y C SLEEP0.8s exige fallo por elapsed execution deadline exceeded; crear
un segundo presupuesto al terminar la asociación habría dejado pasar ese C.
No se amplían WAIT10, CLS15 ni límites nativos del fixture integrado.

Todas las mutaciones exclusivas de fuentes/objetos usan el arbitraje de1s que
ya tenían GRTOBJAUT/RVKOBJAUT. La operación se ejecuta una sola vez después de
obtener el write guard. Timeout sin efecto devuelve CPF3202; cancelación y lock
poisoned fallan cerrados. Los errores después de entrar al comando se conservan.
No hay nueva espera bajo store/cola ni inversión del orden catálogo→store.

Contención persistente todavía vence. Esto no garantiza fairness, throughput,
latencia de I/O atómico ni interrupción de backend a mitad de un efecto. La
identidad dinámica de una sesión genérica mantiene el contrato previo; la cola
y asociación realizan las revalidaciones explícitas existentes tras adquirir.
CMD85/scheduler16/transporte1/CABI/kernelpolicy2.6 y Cargo.lock sin cambios.

## Verificación local y conservación

El core final pasa1263Rust (11nuevas),125Python, fmt, build offline, Clippy
estricto y terminal. Los36checks del circuito nativo fortalecido pasan con la
corrección. Los dos primeros asserts nuevos de CRTDTAQ asumían un archivo; el
store sled es un directorio: se corrigió el fixture a directorio y xattr*DTAQ.
Un nombre de constante del assert se corrigió por el diagnóstico del compilador.
Ambos fallos están conservados, y el core completo final usa las entradas
corregidas. No se suman ejecuciones repetidas como casos distintos.

La primera tanda de regresiones pasó10suites antes de que el guard de capacidad
interrumpiera FIFO:12ejecutables estáticos excedían el pico estimado de512MiB.
Se conserva el log parcial sin atribuir PASS al test interrumpido. La reserva
fija512MiB no se redujo; el reparto temporal contempla576MiB de pico dentro del
mismo total720MiB. Se conserva la evidencia de preparación de archivo fallida
antes de cualquier unlink y se utiliza un destino diferente al corregirla.

La suite CL keyed acumulaba más de20binarios estáticos y un segundo corte de
capacidad se conserva sin PASS parcial. Se archivaron/restauraron14outputs
completos antes de retirar sólo esas copias mediante leases. Quedan fuentes,
base, logs y compilación parcial. El fixture ahora retira cada binario local de
uso único después de subprocess.run y lease exclusiva, registrando SHA/fuente,
intent/success fsync. Los programas delayed y catalogados conservan su ciclo
previo. No se cambia una selección, expectativa o timeout para lograr el PASS.
Los dos archivos opcionales de recuperación no son bases fuente/SDK ni se
incluyen como dependencias requeridas. Se financió un cierre workspace160MiB
por el archivo real70MiB y los máximos64MiB SDK/4MiB fuente, sin bajar256MiB.

PASS771checks/17regresiones y RC compuesto10.525s, reusando el core307
inalterado. Los27artefactos SDK restaurados repiten el mismo circuito activo
36PASS en32.028s, sin recompilar. El cierre D05BY registra manifiestos y la
restauración fuente independiente del mismo entorno Cloud. El
respaldo de fuentes depende de la base fuente verificada; el de27artefactos SDK
depende de su base nativa. No son archivos autónomos ni un backup operativo del
producto. Ninguna base/cadena, Gitobjects/refs, fuente, evidencia única o dato
de fixture se descarta para crear capacidad.

Ocho commits locales previos conservados; esta tanda agrega un cierre local.
Último push confirmado514c653b a las03:05:29UTC. GETPR17HTTP401 a las03:07
permanece sin reintento; PATCH dependiente y push nuevo no ejecutados. El cuerpo
PR congelado se conserva; remoto y cuotas actuales desconocidos. Destino de
integración autorizado: develop; PR17draft. No merge, tag, release ni deploy.

No ejecutado: ISO instalada completa (autenticación/C/batch/PG/instalación/
persistencia/reinicio), ARM64 real CPYOBJ/RestrictSUIDSGID, perfil full BPF/ZFS/
cgroups, identidades de otrosUID, Oracle/PG externos, reboot físico/powerloss,
migración, recuperación coordinada y pruebas de carga prolongadas. No se da por
cerrado F05–F13. Sólo fixtures sintéticos del mismo Codex Cloud; sin Andrex,
producción, credenciales nuevas, permisos del host, gasto ni CI manual.
