# D07BB — VALUE, locales, retornos y backend nativo RPG

Actualización posterior: [D07CC](D07CC-rpg-local-structures.md) incorpora estructuras calificadas locales usando las mismas activaciones/tipos. Las restricciones de D07BB sobre su ausencia son históricas; no cambia aquí la ABI/ILE ni la integración instalada.

Base 834d3fb9b7acafd519f92e4d4ff21ef52e3fe4c6, mismo linux400 Codex Cloud,
23/10/2026. Continúa procedimientos F07/R09 del [plan original](../plan/implementation_plan.md),
sobre el control de flujo D07BA. No es compatibilidad completa de fuentes IBM i,
ILE, módulos o programas instalados.

## Contrato tipado del subconjunto

```text
Resultado = Calcular(Precio:Cantidad);
dcl-proc Calcular;
    dcl-pi *n packed(10:2);
        Precio packed(8:2) value;
        Cantidad int(5) value;
    end-pi;
    dcl-s Importe packed(10:2);
    Importe=Precio*Cantidad;
    return Importe;
end-proc;
```

Los parámetros requieren VALUE explícito: copia de entrada, sin copy-out ni
referencia inferida. Máximo16 parámetros/argumentos, separados por dos puntos.
Las clases de argumentos se validan estáticamente; las conversiones de entrada,
resultado y destino usan el contrato exacto existente: sin truncar texto, perder
dígitos decimales o salir de INT(5) firmado16. Se evalúan argumentos antes de
entrar al callee. Se admiten CHAR/PACKED/INT(5)/IND. No se agregan tipos o un ABI
packed externo por usar esos valores lógicos.

DCL-S local precede al cuerpo, con inicializador literal opcional. Cada llamada
crea una activación nueva, incluso en recursión; un local o parámetro puede
ocultar un global escalar sin modificarlo. El callee ve sus propios locales y
los globales, nunca los locales de su caller. Los locales no aparecen en
variables/headers/records globales. Se rechazan duplicados y colisiones con
procedimientos/estructuras. No hay locales STATIC o estructuras locales.

DCL-PI *N declara el resultado; la interfaz vacía void previa sigue siendo opcional.
RETURN expresión requiere un resultado compatible y se convierte en el sitio del
RETURN. RETURN sin valor sirve para void o main. Un procedimiento tipado debe
retornar en todos los caminos de caída posibles según el análisis estructural;
no se inventa un resultado default. El destino del caller se asigna sólo al
terminar y convertir correctamente la llamada. Errores conservan ese destino;
los efectos globales ya ejecutados no se revierten automáticamente.

Referencias primarias públicas contrastadas por índice, sin reintentar403:
[DCL-PI](https://www.ibm.com/docs/ssw_ibm_i_74/rzasd/freeinterface.htm),
[subprocedimientos/VALUE](https://www.ibm.com/docs/en/i/7.5.0?topic=cycle-subprocedure-definition),
[resultados](https://www.ibm.com/docs/en/i/7.4.0?topic=definition-return-values),
[almacenamiento automático](https://www.ibm.com/support/pages/explanation-message-mch4429-rc2).
Nuestro contrato interno resuelve las firmas del mismo fuente después del parse;
no implementa DCL-PR externo ni promete equivalencia general de prototipos IBM.
La política de conversiones exactas y las restricciones siguientes son decisiones
publicadas del perfil Linux/400, no una afirmación de toda la semántica IBM.

Formas de llamada: Nombre(args); para void o Destino=Nombre(args); para resultado.
Se rechaza descartar un resultado o asignar uno void. Aún no se admiten llamadas
dentro de otras expresiones/condiciones/argumentos/RETURN o compound assignment;
se usa un local intermedio. También se rechazan referencia/default/CONST, defaults
de parámetros, EXPORT/EXTPROC/ILE, arrays, parámetros opcionales y retornos múltiples.
Los límites de fuente/tokens/sentencias, procedimientos32 y pasos/profundidad se
mantienen compartidos; no se configura seguridad o recursos del host.

## SQL e interpretación

El intérprete tiene scopes independientes de locales y globales, con el mismo
HostFrame global y Session. SQL sobre hosts globales sigue funcionando dentro de
procedimientos. Hosts SQL locales (incluidos NULL indicators y DECLARE/FETCH) se
rechazan al precompilar; no se ligan accidentalmente a un global del mismo nombre.
No se simula un binding de activación SQL que todavía no existe.

[sql_typed_procedures.rpgle](../../rpg_frontend/examples/sql_typed_procedures.rpgle)
consume el cursor mediante DOW y ReadLine(), y calcula Amount(Price:Qty) usando
VALUE, Cost local y RETURN packed. Con respuestas sintéticas del contrato produce
Total25.00 y conserva Price12.50/Qty2; NULL y EOF no vuelven a acumular la fila.
Se usan parser/intérprete/Session/binding reales, pero no se ejecuta un motor SQL.
SQLSTATE CHAR(5) sigue siendo opt-in global y no se inventan variables o códigos.

## Backend nativo sin SQL

Se implementó lowering de DOW/DOU, LEAVE/ITER, RETURN y procedimientos tipados a
funciones Rust compiladas: estado global con campos tipados, argumentos VALUE
propios y locales automáticas por función. No hay parse/AST ni llamada al
intérprete al ejecutar el módulo generado. Los helpers de decimal/coerción son
los mismos operadores tipados ya usados, no un ejecutor de sentencias.

Los argumentos se calculan antes de prestar el estado global al callee. El
presupuesto de pasos/profundidad es común al main y funciones, con enter/leave
equilibrados también al retornar error; NativeProgram::execute_with_limits usa
los mismos límites/diagnósticos del intérprete. ITER en DOU llega a la condición
final. Grupos demostrablemente de una vuelta se emiten como bloques etiquetados,
conservando los sitios de consumo de pasos. Los restantes son bucles nativos.

El código generado admite inicializaciones/reachability/labels propios del fuente
RPG mediante lints Rust específicos; no se deshabilitan lints Clippy para pasar
la calificación. Se corrigieron formas de paréntesis, retorno Result y unit binding
que Clippy detectó en la primera emisión. Se mantiene el contrato C global v1;
no se exporta una firma C/ILE por cada procedimiento interno. La frontera nativa
entrega resultados al finalizar; el caller C conserva su contrato de outputs
sin cambios parciales ante error.

[typed_procedures.rpgle](../../rpg_frontend/examples/typed_procedures.rpgle) se
genera/compila/ejecuta: Total25.00, recursión Sum6, CHAR/IND, parámetros mutados sin
copy-out, locales reiniciadas y resolución léxica (Probe104 leyendo global5 desde
un callee aunque su caller tenga parámetro99). El ejemplo nativo también verifica
bucles, grupos de una vuelta, límites y error en el mismo RETURN que el intérprete.
Todos los programas con SQL, incluso oculto en bucles/procedimientos no llamados,
se rechazan antes de emisión nativa. SQL nativo no se implementó.

## Calificación y límites

PASS:132 tests Rust:69 frontend,49 sesión y14 ejemplo nativo.13 nuevos; la batería
nativa incluye regresiones pertinentes al reemplazo del lowering y el caller C
real existente (compilado con -Werror). Se verifican recursión, activaciones,
paridad de valores/diagnósticos y fuentes generadas. Clippy all-targets -D warnings
y formato en los tres crates PASS; core sin features PASS. Sin nuevas dependencias
Rust de registry ni cambios de bibliotecas host.

NO EJECUTADO: dos pruebas PG live ignoradas. No se buscan endpoints, conectan
servicios, leen credenciales o crean roles/servidores. Db2, SQL de motor real,
conexión autenticada del job, PF/LF/SQL integrado, aislamiento/locks y aplicación
instalada siguen pendientes. Driver libpq opcional cargó cliente17.11 sin conexión.
No se acepta F07/ISO/full/ARM64 por estas pruebas. Referencia/CONST, llamadas de
expresión generales, hosts SQL locales, SQL nativo, I/O y ABI/ILE permanecen como
brechas originales; no se atribuyen todas al bloqueo F09.

Los cinco archivos F09 permanecen intactos y su código/ensayo excluido no se
reintenta. Sin runtime/jobs/historial/spool/terminal, cambios de permisos/seguridad,
merge/tags/despliegue/CI externo/PR editado o backups nuevos. Aviso libxml212/209
heredado y XML no calificado. Evidencia mínima en evidence/d07bb-rpg-typed-procedures-20261023
del scratch persistente Cloud; fuentes recuperables por blobs del commit publicado
en la misma WIP. Se conserva reserva y se elimina sólo el target propio sin uso.
