# Runtime actual calificado sin DB y RETURN local — 30/10/2026

Se compiló el núcleo actual y la entrada real l400-runtime en una ruta privada,
sin reconstruir dependencias ni alterar el runtime Cargo anterior. Se ejecutó
el proceso real sobre socket Unix/SO_PEERCRED con publicación de fuente,
CRTCLPGM L400CTX(*JOB), selección CLJOB1 y CALL, no sólo el host de pruebas.
Luego se extendió CLJOB1 con RETURN sin parámetros y se recalificó el mismo
perfil/rutas. [Recibo](cl-runtime-return-20261030.json).

## Comportamiento nuevo

RETURN termina únicamente el plan llamado y permite continuar al mismo
llamador, sin ejecutar SQL/mensajes posteriores. La compilación sigue validando
**toda** la fuente y la cota de128 operaciones, incluso después de RETURN;
comandos no implementados no se ocultan como código inalcanzable. Se rechazan
valores/parámetros de retorno, condiciones/variables y demás sintaxis fuera del
subconjunto. No cambia el productor CL nativo ni define ILE/activation groups.

[IBM: Return (RETURN)](https://www.ibm.com/docs/en/i/7.6.0?topic=r-return) y
[paso de control mediante RETURN](https://www.ibm.com/docs/en/i/7.4.0?topic=procedure-using-return-command-pass-control)
describen devolver control al llamador y retirar sólo ese programa/procedimiento
de la pila. En esta sesión se obtuvo el texto indexado oficial; el cuerpo del
primer documento respondió403 y no se reintentó. La implementación local se
limita al retorno sin parámetros, sin inferir valores/activation groups ni un
COMMIT. Mantiene enter_call/leave_call existentes y la fachada del llamador.

TDD: tres pruebas nuevas fallaron antes de implementar RETURN y luego pasaron.
PASS19 focales:15 plan y4 gramática. El consumidor de servicio adicional conserva
job, nivel CALL, transacción activa y cursor SQL previo con puerto sintético;
no ejecuta el segundo SQL ni envía COMMIT/ROLLBACK.

## Calificación del runtime

PASS78 Rust distintos del núcleo:47 host/fachada (incluidos nueve consumidores
integrados),15 plan,4 CALL,4 compilación,4 build records y4 catálogo CMD.
Los15 de plan se repiten dentro de los19 focales; no se suman dos veces.
Clippy directo del núcleo **de producción**, metadata -Dwarnings, formato focal
y diff check PASS. La biblioteca y runtime se compilaron de las fuentes actuales
con rustc1.99.1, default/opt0/debug0 y el grafo e2 ya calificado. La variante RPG
589 ya disponible es la de ese grafo; no se sustituyen rlibs ni fingerprints.
Esto **no** repara ni califica el grafo Cargo aislado con RPG1c6619 pendiente,
root-default/release, Cargo all-targets o eBPF/LLVM opcionales.

El [runner sin DB](../../scripts/test/test_cl_integrated_runtime.py) pasó26
comprobaciones sobre el runtime actual. Antes se habían observado22 sobre8221d04;
son dos calificaciones sucesivas, no48 casos diferentes. El proceso real verifica
UID del kernel, Unicode/comillas, mismo job durante CALL, build record, reemplazo
inválido que conserva payload/OBJID/grants y rechazo SQL sin adaptador configurado.
La extensión verifica RETURN antes del SQL, continuidad del llamador y validación
de fuente inalcanzable. Dos cierres durables y apagados limpios permiten reabrir
el mismo namespace privado y llamar al objeto conservando identidad/bytes.
Los procesos y sockets propios cerraron; se retiró sólo la fixture recién creada.
No PostgreSQL, contraseña, contenedor, segundo contexto SQL o instalación.

Presupuesto conjunto: inicial5,5GiB, crecimiento máximo512MiB, final5GiB,
reserva2/stop3 y300s de ejecución. Compilaciones/pruebas68,555s; pico global
388.882.432B dentro del presupuesto. El runtime actual ocupa41.656.216B y su
biblioteca171.229.870B. Se reutilizaron sus rutas y el slot de tests designado;
se conservan hashes/recibos de versiones anteriores, sin duplicar ELF por bloque,
nueva poda o bundle completo. Los688 archivos protegidos conservaron sus hashes.
Final al corte5.698.674.688B (~5,31GiB); /tmp volvió a su baseline.

## Próxima aceptación y límites

G06v2 sigue parcial/cerrado. El runtime nuevo ya tiene calificación real sin DB;
la participación CALL/PF/SQL en PostgreSQL, cursor PF y commit/rollback reales
requieren nueva aceptación. Se dejó una receta/propuesta privada exacta, aún
**sin aprobación ni ejecución**, derivada del runner anterior conservado:
CLJOB1 explícito, preflight antes de imagen, misma secuencia y límites720s,
SCRAM sintética efímera, socket Unix/network none y limpieza sólo propia.

Su umbral inicial anterior5,625GiB permanece intacto. Al corte faltaban
341.123.072B (~325,3MiB); la receta no autoriza poda ni adquisición. Antes de una
nueva ventana deben satisfacerse capacidad y aprobación específica. El perfil
completo512MiB nuevo tiene umbral inicial5,5GiB; un próximo incremento menor
necesita su propio presupuesto demostrado, sin extrapolar este pico a un rebuild
completo. No se declara todo el desarrollo bloqueado por esa estimación.

No CI remota PASS, aceptación instalada/full, merge/deploy o preliminar completo.
