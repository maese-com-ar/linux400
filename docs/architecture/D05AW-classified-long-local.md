# D05AW — Revalidación local de batch largo

Esta verificación usa las capacidades existentes D05AF/D05AG/D05AN; no añade
otra política de duración ni modifica el runtime. Base: `9213acccc446119f3e49fb2375bb76c050a71ce6`.

`scripts/test/test_classified_long_local.py` compila un programa C desde SRC con
el servicio autenticado y utiliza una DTAQ privada para observar sus efectos.
El runtime privado tiene presupuesto de host45s, CLS TIMEOUT40/CPUSEC2/MEMMB128,
RUNPTY99 y JOBD explícitos. El proceso informa UID/PID/nice reales. Tras cerrar
el cliente original, otro cliente observa el mismo PID y start ticks, incluido
hold/release. A los31s sigue Running/CURRENT en WRKJOB y WRKACTJOB; termina una
vez a los35s con Exit(0), conserva nice19 y libera la reserva AS declarada128MiB.
El daemon conserva su nice original.

La misma ejecución con clase TIMEOUT1 falla por deadline, reap del proceso y
sin efecto END. Un job Queued admitido bajo host45/class40 conserva su captura
al reiniciar con host30 y falla antes de spawn por el límite actual inferior.
Un segundo reinicio conserva los resultados terminales, número siguiente y
ausencia de replay. Son15 comprobaciones nativas, sin PostgreSQL ni contenedores.

El primer recorrido completó los diez checks de ejecución real y falló por
una expectativa incorrecta del fixture: Queued no consume reserva AS activa.
Se corrigieron el fixture y la redacción D05AG: la clase se exige al admitir,
la reserva comienza en Starting y se conserva en RunningHeld. No se cambió
esa política. Se conserva el fallo y el recorrido completo corregido.

La prueba acredita x86_64 Cloud con UID real del usuario y stores privados.
No acredita recursos agregados del kernel/cgroups, CPU consumida por35s,
transacción PostgreSQL, IBM elapsed semantics, otra UID del host, ARM64 protegido,
Sign On instalado, ISO, instalación, persistencia de disco/power loss ni reboot.
Los1039 Rust/90 Python y gates anteriores se referencian con sus hashes: no se
repitieron ni se cuentan como nuevas pruebas ante un cambio sólo de fixture/docs.

Evidencia: `evidence/classified-long-local-20261019/` del checkpoint externo al
árbol de fuentes. Contrato, primer FAIL, aclaración de reserva, PASS corregido,
15 checks, comandos y tiempos monotónicos quedan preservados. La corrección de
alcance de los gates Docker anteriores permanece vigente.
