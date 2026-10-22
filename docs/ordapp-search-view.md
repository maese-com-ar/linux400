# Vista de resultados ORDAPP

La búsqueda existente devuelve líneas `ORDSEARCH_ROW` y `ORDSEARCH_PAGE`.
El formateador presenta una captura completa como tabla y muestra cómo continuar
por ID. Acepta el texto del mensaje o una respuesta JSON exitosa de versión1.

```sh
python3 scripts/test/order_entry_search_support.py \
  --type C --key Same --limit 1 < salida.txt
```

`salida.txt` puede contener, por ejemplo:

```text
ORDSEARCH_ROW {"type":"C","id":"C1","name":"Same","active":"Y","rev":"1"}
ORDSEARCH_PAGE {"type":"C","key":"Same","count":1,"more":true,"after":"C1"}
```

La vista muestra el grupo consultado, cantidad de filas, límite, columnas
ID/NOMBRE/ACTIVO/REV y una continuación:

```text
Hay mas resultados. Continuar despues del ID: C1
Siguiente consulta:
CALL PGM(ORDAPP/FINDRUN) PARM('C' 'Same' 'C1' '1')
```

Para mostrar la página siguiente se usan sus mismos parámetros y `--after C1`
sobre la captura correspondiente. El ID es exclusivo y proviene de la última
fila emitida. No hay un número total de páginas en este protocolo. Una última
página muestra `Fin de los resultados del grupo`; un grupo vacío muestra además
`Sin resultados para esta consulta`.

- `--type C`: clientes por nombre exacto; columnas ID/NOMBRE/ACTIVO/REV.
- `--type A`: artículos por nombre exacto; agrega PRECIO.
- `--type O`: pedidos de un cliente; columnas ID/CLIENTE/NETO/LINEAS/ESTADO/REV.
- `--key`: para C/A, nombre exacto ASCII imprimible de 1–64 caracteres;
  para O, ID de cliente de 1–10 caracteres `A-Z`, `0-9` o `_`.
- `--limit`: entero 1–20, sin signo ni ceros iniciales; predeterminado `10`.
  Debe ser el mismo límite usado en la consulta capturada.
- `--after`: ID exclusivo de 1–10 caracteres `A-Z`, `0-9` o `_` usado para
  obtener esa página; se omite o se pasa vacío en la primera consulta.

Se conserva el uso de mayúsculas de los nombres: la búsqueda es exacta, no por
prefijo. Los espacios internos se conservan; el padding de espacios finales de
argumentos CL se elimina. Para un nombre que comienza con guion, usar
`--key=-Nombre`.

Después de obtener y guardar la nueva página del ejemplo inicial:

```sh
python3 scripts/test/order_entry_search_support.py \
  --type C --key Same --after C1 --limit 1 < siguiente.txt
```

No se vuelve a pasar `salida.txt` con otro AFTER: se presenta la captura de la
consulta correspondiente. El ID de continuación no necesita seguir existiendo.
Las páginas no forman un snapshot: cambios entre consultas pueden alterar sus
filas. Si una continuación devuelve cero filas, la vista muestra el final del
grupo con el ID usado para llegar a él.

Importes y revisiones conservan sus strings exactos. Los nombres de más de32
caracteres se abrevian en las filas; la clave completa aparece encima de la tabla.
Los identificadores, importes y estados se muestran completos. Los apóstrofes
se duplican en el texto de continuación CL.

Se valida toda la página antes de imprimir: grupo, filas, tipos, conteo,
continuación y JSON completo. Los argumentos inválidos se rechazan antes de leer
la captura, con la opción y su formato esperado. Una entrada inválida produce un
mensaje y código 2, sin tabla parcial. Si el JSON está incompleto, el mensaje pide
la página completa. La captura admite hasta 65536 caracteres. `--help` describe las
opciones, sus valores predeterminados y ejemplos de primera página y continuación.
Es una vista de datos guardados; el `CALL` sugerido es texto para el usuario.

Validación pura:

```sh
PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=scripts/test python3 -m unittest \
  test_order_search_protocol test_order_search_presentation
```
