# IF literal de CLJOB1 e inventario de capacidad — 30/10/2026

Se implementó en el plan CLJOB1 `IF COND(entero relación entero)
THEN(comando simple)`. La condición es conocida al compilar; se valida el
comando incluso si la condición es falsa y luego se conserva sólo la operación
seleccionada. El consumidor sigue usando el Host existente, sin otra interfaz
SQL, credenciales o aprobación de código nativo.

Relaciones EQ/NE/LT/GT/LE/GE y aliases locales existentes sobre literales i64;
THEN admite RUNSQL literal, SNDPGMMSG literal o RETURN sin parámetros. RETURN
seleccionado termina sólo ese plan; falso permite continuar. Se propagan los
errores originales de la operación seleccionada. Variables, decimales,
composición lógica, IF anidado, ELSE/DO y comandos no implementados se rechazan.
El presupuesto128 cuenta tanto el control IF como su comando, aun si no se
selecciona. Toda la fuente sigue validándose después de RETURN.

[IBM: IF en CL](https://www.ibm.com/docs/es/i/7.6.0?topic=procedure-if-command-in-cl-program)
describe COND/THEN y continuar secuencialmente cuando la condición es falsa.
Este incremento cubre un subconjunto literal explícito; no condiciones dinámicas
ni todo R08/G07. No modifica el compilador CL nativo ni introduce un ABI.

## Validación y frontera del candidato

[Recibo](cl-known-if-capacity-20261030.json). TDD: cinco fallos antes del cambio;
**26 Rust aislados PASS**,22 plan y4 gramática, siete pruebas nuevas. Cubren las
seis relaciones en ambos sentidos y aliases, límites i64, selección/no emisión
SQL, error sin replay, RETURN condicional, preservación del contexto prestado,
validación de ramas falsas/inalcanzables, campos ambiguos y capacidad.
Clippy aislado -Dwarnings y formato PASS. Las constantes de test se ampliaron
luego y volvieron a compilar/ejecutar; las fuentes de producción no cambiaron
respecto de la corrida Clippy.

La prueba compila los módulos reales cl.rs/cl_plan.rs/known_if.rs directamente,
sin el núcleo completo, Cargo, dependencias o runtime. Mantiene la guarda global
existente4,5GiB (archivo/hash original intactos), añade tope4MiB, piso final5GiB
y deadline30s. El máximo muestreado por comando fue2.322.432B; reutiliza una sola
ruta de prueba. No se invocó ni redujo la guarda monolítica5,5GiB o PG5,625GiB.

**El runtime calificado sigue siendo4d2e18e y no contiene IF.** Sus26 controles
previos de daemon real sin DB y78 Rust son evidencia histórica de ese código,
no pruebas del nuevo IF. Los693 archivos del manifiesto protegido, incluidos
runtime/biblioteca/herramientas actuales, conservan sus hashes. No se afirma
calificación daemon del nuevo HEAD, Cargo global/raíz/release o CI remota PASS.

La receta G06 anterior sigue sin aprobación/ejecución. Sus pins de fuente ya no
coinciden con este WIP y el preflight rechazaría antes de imagen/credencial;
no se alteró el manifiesto para hacerlo pasar. Después de recuperar capacidad
aprobada se debe calificar el runtime con IF y preparar una receta nueva.
G06 continúa parcial/cerrado; no nueva tanda o poda en este incremento.

## De dónde salen los327MiB

La cuenta al checkpoint anterior es exacta:

| Componente | Bytes |
| --- | ---: |
| Umbral inicial PG | 6.039.797.760 |
| Disponible antes de calificar el último runtime | 5.922.869.248 |
| Déficit que ya existía | 116.928.512 |
| Crecimiento neto de aquella calificación | 226.119.680 |
| Déficit al checkpoint anterior | 343.048.192 |

En el crecimiento neto,223.821.824B son biblioteca privada, runtime privado,
metadata Clippy y herramienta focal actuales;2.297.856B corresponden al resto
(metadatos, slot de tests reconstruido y objetos Git/evidencia). El bloque IF
actual añade sólo su herramienta focal y recibos. Los archivos actuales son
productos necesarios de la calificación, no copias obsoletas a retirar.

## Opciones concretas, aún sin autorizar

Se preparó un borrador privado exacto con identidad/SHA/inodos/bloques de cuatro
archivos: descarga comprimida LLVM23, runtime privado antiguo de help/enlace,
metadata Clippy antigua y herramienta de15 tests anterior. Suma estimada por
bloques **1.244.024.832B (~1,16GiB)**; son candidatos, no una orden de borrado.
La descarga sola representa1.190.068.224B. Los otros tres aportan53.956.608B,
insuficientes por sí solos. El efecto físico se debe medir después de una
acción futura aprobada, sin prometer equivalencia exacta con st_blocks.

El archivo LLVM23 coincide en bytes/SHA con el
[asset oficial](https://github.com/llvm/llvm-project/releases/tag/llvmorg-23.1.4),
revalidado por la API de GitHub. Se mantienen el SDK23 extraído, su Clang,
SDK22, linker, dependencias y evidencia. Reinstalar desde el paquete exigiría
volver a descargarlo; no se presume acceso futuro garantizado. Las tres salidas
antiguas se pueden regenerar; el runtime actual y el normal Cargo se conservan.

Se excluyó el gran archive normal8d47: estaba explícitamente preservado por el
inventario anterior y no es un duplicado de la biblioteca canónica. También se
conservan rlibs/warm graph, SDK instalados, fuentes y bundles. Nlink2 se excluye
para evitar atribuir recuperación a un solo alias.

La lectura observable no encontró candidatos en uso.133 tareas opacas eran
zombis, clasificadas por stat sin repetir los accesos denegados. No fue posible
inspeccionar FD/maps de cuatro tareas vivas de infraestructura ni otros UID;
no hay una comprobación global de uso. Cualquier solicitud/acción posterior
requiere aprobación nueva, revalidación y excluir candidatos cuya seguridad
no pueda determinarse. No se cambiaron permisos para ampliar visibilidad.
