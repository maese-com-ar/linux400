# Revalidación de la fuente de decisión Db2 — 23/10/2026

La instrucción recibida para esta revisión recuerda el objetivo original de
reemplazar PostgreSQL por DB2 Community no productivo. Exige acreditar una
instrucción posterior explícita antes de tratar Db2 como opcional; una limitación
técnica no autoriza cambiar ese objetivo.

## Fuente exacta encontrada

`docs/architecture/D04D-db2-optional.md`, incorporado en
`b892336ae7be8fa66c0c463ef5cb9af320e47ddc` (19/10/2026 01:28:28UTC), atribuye al
usuario del19/10 la frase:

> ah, ok, veno que no anda en ARM64, sigamos con postgres y pongamos eso como un feature posible

El identificador registrado es `Sentinel_fddea5fb517481918a37432ae8726c6c`.
[Documento histórico exacto](https://github.com/andrescastiglia/linux400/blob/b892336ae7be8fa66c0c463ef5cb9af320e47ddc/docs/architecture/D04D-db2-optional.md).
Esta es la fuente de las menciones «Db2 opcional» de D07BM; no fue una decisión
nueva tomada durante ese desarrollo. D04D y su cita se conservan sin reescribir.

La propuesta previa `evidence/db2-transition-proposal/PROPUESTA-DB2.md`, fuera del
árbol Git, está registrada en VERIFICATION.json de19/10 01:00:50UTC con SHA256
`0877fc6154feceb93f98d4613d2f512820642d24dd54e78fdb4e79c7e4d18683`.
Es análisis/propuesta: su recibo no acredita autorización ni ejecución de una
migración, aceptación de licencia, instalación o pruebas de motor Db2.

## Límite de la verificación y tratamiento vigente

Se intentó cotejar la cita con la conversación mediante Personal Context. La
respuesta fue `Personal context is unavailable for this conversation.` No hubo
reintento, identidad alternativa ni acceso a credenciales. El repositorio aporta
una atribución concreta; la fuente primaria de conversación no pudo revisarse
aquí. No se presenta esa atribución como una revalidación independiente de la
instrucción original o de su contexto temporal completo.

Hasta confirmar la instrucción posterior, el trabajo aplica la regla conservadora
recibida: **PostgreSQL es soporte implementado actual y DB2 Community no productivo
queda pendiente del objetivo**, sin dar por aceptada su exclusión u opcionalidad.
No se instala ni migra por esta revisión, ni se infiere compatibilidad o
incompatibilidad absoluta ARM64 de la frase. Edición/licencia, plataforma, driver,
recursos, importación y aceptación real siguen sin calificar.

D07BN desarrolla depuración del intérprete RPG en memoria, independiente del
motor de datos. No modifica configuración PostgreSQL, datos, permisos, servicios,
credenciales o requisitos para hacer viable su prueba. La confirmación de fuente
queda identificada y no bloquea desarrollo independiente legítimo.
