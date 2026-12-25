# D07EF — entrada C ABI3 para el grafo de recursos prestados

Primer bloque nativo de D07ED, dentro de R08/R09/R10/F07. El contrato ya fijaba
imports explícitos, A3/E2, recursos del caller y transacciones compartidas. Faltaba
una entrada C que pudiera participar en ese grafo. Este bloque la implementa y
la ejecuta con código propio enlazado estáticamente al host de pruebas.

## Contrato y parte sustancial implementada

`c::resources::registry` asocia fuente/payload propio revisado, descriptor3,
perfil2, requisitos y tablas completas con una entrada C de tres argumentos.
La asociación es unsafe deliberada: el host revisa procedencia, layout del estado
y spans válidos del código que registra. Un hash no autentica código y esto no es
un sandbox C. No se carga una imagen ni se resuelven símbolos arbitrarios.

`l400_service_resources_v1.h` define **ABI3** y Host/NativeEntry propios. Reutiliza
los spans escalares del contrato local, con tag3 y firma `borrowed-resources-v1`.
No se castea una entrada/Host ABI2, ni se modifica su header/representación. Los
generadores anteriores rechazan el contexto3; `c_resources_header` exige éste y
fija firma completa, formales y alias de cada import. Callbacks de scope/trabajo/
import reutilizan la validación existente parametrizada por versión explícita.
Las regresiones conservan también la emisión byte por byte de headers ABI2.

El Host C sólo presta work/enter/leave/invoke durante la entrada síncrona. No
transporta raw SQL, punteros SQL/DSPF, credenciales, una nueva Session, conexiones
ni handles retenibles. El código C llama **imports tipados fijados** a proveedores
Rust propios del mismo perfil3. Éstos usan el Context de D07ED y por tanto la
misma Session/Exchange del caller. Es una ruta nativa útil para orquestar esas
operaciones; no se presenta como ABI directa SQL/DDS C/COBOL/RPG general.

`Provider<S>` admite estado opaco de C o un nodo Rust revisado explícitamente
registrado con el payload exacto. Estado/fábricas/pins y capacidad de recursos
siguen ligados al job/versión. No hay globals ni dispatcher nuevo. Budget y
profundidad son compartidos; rechazo de presupuesto/import o SQL incierto queda
sticky aunque el C capture un status y quiera devolver éxito. Copy-out se acepta
conjuntamente bajo A3; capacidad, firma/ABI erróneas y revocación no copian datos
parciales. Efectos anteriores no se revierten ni repiten.

## Recorrido ejecutado

C11 real llama a un proveedor Rust registrado que consulta mediante Session real,
presenta el resultado con CatalogedExchange/Exchange reales y devuelve el dato
CF a C. La respuesta conserva `9007199254740992.03` sin float; CA devuelve el dato
original SQL y cancelación no acepta el borrador. La transacción permanece activa
al retornar; caller y callee pueden pedir control explícito sobre la misma Session.
El Driver SQL es **sintético y sin motor**. DDS, catálogo/autoridades y handlers
son reales en un root privado; los eventos son finitos, no una terminal humana.

Se verifican los rechazos antes del backend para ABI/firma ajenas, capacidad tras
un SQL ya enviado sin replay/rollback, SQL incierto capturado, A3 tardío, préstamo
cruzado entre jobs, residencia separada y presupuesto común. El propio C verifica
bytes/longitudes centinela tras un callback fallido. No sólo se compiló la entrada:
se ejecutaron sus procedimientos propios en el mismo proceso del fixture.

## Frontera hacia la versión preliminar

| Parte | Estado y acción siguiente |
| --- | --- |
| Entrada C nativa → imports Rust del perfil3 → recursos caller-owned | Implementada y probada en proceso en este bloque. No necesita permiso instalado para estas pruebas. |
| Emisión, empaquetado/CLI y loaders del perfil3; adaptadores COBOL/RPG | Desarrollo aún pendiente. Los productores/imágenes ABI2 actuales no aceptan silenciosamente ABI3. Se requieren contratos y asociación explícitos, no cambiar su tag para simular soporte. |
| ABI directa SQL/DDS nativa | No definida ni implementada aquí; el consumidor C usa exports tipados existentes, no callbacks SQL nuevos. |
| Registro del host con JobSession y aplicación instalada | No probado ni activado. JobSession/Worker/CALL, transporte instalado y espera humana continúan excluidos por la delegación. No se crea una ruta alternativa. |
| F09 | No se reconstruye, reproduce ni propone repetir la operación denegada cuyo evento completo no está disponible. Los cinco archivos siguen intactos. |
| Db2 | Insumos exactos/License Information y contrato API siguen pendientes; ver la [revisión de insumos](../plan/db2-driver-prerequisites-20261024.md#precisión-de-insumos-d07ef-25102026). No se descarga, instala, acepta términos ni conecta un motor. |

La siguiente entrada nativa de otro lenguaje o su productor puede desarrollarse
por componentes bajo las mismas restricciones cuando tenga contrato suficiente.
No implica que la aplicación preliminar instalada ya sea utilizable. No se pide
una autorización genérica de F09/instalación para continuar ese trabajo separado.
ISO/full/ARM64/musl/XML, pools físicos, AUTL y registro17/sidecars conservan sus
límites. SLS/TIMI quedan excluidos, Code for IBM i/TN5250 futuros diferidos.

Calificación: **60 pruebas distintas PASS**,9 nuevas; Clippy estricto, formato
focalizado y compilación TUI PASS. Un generador de headers se ejecutó sólo como
datos; dos generadores manuales antiguos no se ejecutaron. Formato global sigue
**no aprobado**, sin reintento ni reforma de archivos ajenos. GNU Rust1.99.0 y
cc existentes, offline/locked, un trabajo y presupuesto temporal menor que2GiB;
reserva workspace256MiB/tmp512MiB, bundles previos conservados.
