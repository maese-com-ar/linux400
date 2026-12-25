# D07FJ · Depuración de cálculos desde SEU

En A03 el programador puede aislar un cálculo antes de publicar el programa.
El [procedimiento de F22](../OPERACION.md#probar-un-cálculo-desde-el-editor)
usa el búfer del editor. La sesión inicia con variables locales vacías.
El cursor de ejecución se detiene **antes** de la instrucción marcada.
Al volver al editor se descartan los valores y los puntos de parada.

## Alcance

RPG conserva el depurador de `source_tools`. Para CL, C y COBOL,
`os400-tui/src/screens/str_seu/step` construye instrucciones en memoria.
No accede a un proceso nativo, al catálogo ni al trabajo del servicio.
Los valores mostrados corresponden a la ejecución local, sin reproducir
la presentación física de un registro o los formatos de salida nativos.

- **CL** comparte con `clc` los nodos, la ubicación física de cada comando y
  la validación de declaraciones. Admite PGM sin parámetros, DCL para INT,
  DEC, LGL y CHAR, CHGVAR, IF, DOWHILE, DOUNTIL, LEAVE, ITERATE y RETURN.
  SNDPGMMSG con MSG muestra el valor local.
- **C** admite `int main(void)`, variables `int` de 32 bits inicializadas,
  aritmética entera con división hacia cero, comparaciones, asignación,
  incrementos como instrucciones, if/else y while con llaves, break,
  continue, puts de literal simple y return. Sin punteros ni otras llamadas.
- **COBOL libre** admite elementos 01 y 77 con PIC elemental X o 9,
  signo S y escala V, MOVE, COMPUTE, ADD, SUBTRACT, MULTIPLY, IF/ELSE,
  PERFORM UNTIL, DISPLAY de un valor, STOP RUN y GOBACK. Los ámbitos
  se cierran explícitamente.

Usá una instrucción por línea. Se verifican las referencias a declaraciones
previas y los destinos de los saltos, incluidas ramas sin ejecutar. Los
decimales se calculan con enteros y escala, hasta 18 dígitos en el destino.
Ante pérdida de precisión, desborde o división por cero, la vista muestra
la línea y preserva el valor anterior del receptor. Una operación externa
como CALL, SQL o una apertura de archivo impide iniciar la vista previa.

La fuente admite 1.024 líneas de hasta 512 bytes, 64 KiB en total,
128 variables de nivel superior y 24 bloques anidados como máximo.
El límite de 10.000 pasos por sesión evita bloquear la terminal.
Por debajo de 80×24 sólo se permite volver al editor. La compilación
nativa, el listado y CALL siguen siendo acciones independientes.

## Comprobación

- `cargo test -p clc` comprueba las líneas de comandos y bloques.
- `cargo test -p os400-tui str_seu` comprueba los dos tamaños, paradas
  repetidas, ramas, desbordes y límites.
- `scripts/test/installed_editor_probe.py` crea miembros desde PDM con
  el perfil operador, verifica los valores 6 y 3,60 y luego compila y
  ejecuta los programas de catálogo por separado.
