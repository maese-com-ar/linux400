# D11O — Composición ORDAPP en memoria: DSPF, selección y PRTF

Parcial de F07/F11 y aplicación de referencia §8/A04/A07 del plan original.
D07AL y D07AM calificaron componentes separados; el visor Python sólo presenta
capturas guardadas. Este bloque prueba su composición funcional: fuentes de
pantalla/informe → búsqueda sintética → navegación/edición → validación → informe.
No reemplaza ni modifica el visor de capturas o los escritores ORDAPP existentes.

## Componentes y correcciones necesarias

`examples/order_entry_memory` usa los crates reales por rutas locales, sin
dependencias externas. `Program` analiza las fuentes DDS incluidas y comprueba
tipos, usos, nombres y geometría de todos los bindings antes de abrir la UI.
`App` conserva el catálogo sintético inmutable y dirige QUERY/BROWSE/REPORT/CLOSED.
Las imágenes son `Frame` reales de DSPF; las páginas y totales son `Report` reales
de PRTF. No se construyen respuestas prefabricadas de los renderizadores.

Se resolvió una incompatibilidad de API al componerlos: Enter cerraba DSPF
inmediatamente después de validar tipos, sin permitir rechazar reglas de negocio
y corregir cantidades. `Session::submit_with` valida tipos primero y después
invoca un validador de aplicación puro, antes del cierre. Errores por campo
conservan borradores y enfocan la primera fila afectada, también fuera de página.
Un error del componente devuelve error y conserva el formulario abierto. Sólo
una aceptación completa devuelve Submission y cierra. El Enter previo usa el
mismo mecanismo con validador vacío y conserva su comportamiento.

Los errores de aplicación deben apuntar a campos editables existentes, sin
duplicados, y usar mensajes ASCII imprimibles de 1–256 caracteres; hasta 65536
errores. Una respuesta de validación inválida no modifica el formulario. El
callback debe validar/preparar datos en memoria: no ejecuta escrituras o efectos
externos como parte de este contrato.

PRTF incorpora `Field::decimal_value` y `decimal_text`: coeficiente escalado y
formato exactos según precisión/escala del campo ya compilado. Así la aplicación
calcula precio×cantidad y valida rangos sin duplicar un parser decimal ni usar
float. Los tipos no decimales y coeficientes fuera de rango se rechazan.

## Circuito y consistencia

La [fixture y comandos reproducibles](../../examples/order_entry_memory/README.md)
definen búsqueda exacta ASCII, tres filas de subfile por página, selección por
QTY y límites publicados. Los nombres duplicados conservan IDs; se usa pantalla
132×27 para preservar nombres de 64 caracteres completos. Los campos de salida
no se editan y se comparan contra el catálogo capturado al preparar el informe.

Se construye una propuesta de selección y el informe antes de aceptar el
formulario. Las cantidades deben ser 0–INT_MAX, con hasta ocho filas positivas;
inactivos con QTY positiva y overflow DEC18:2 se rechazan. La cantidad cero excluye
la fila. El caso vacío es informe vacío, no alta de pedido. No hay modificación
de stock o cliente. Se conserva el orden ASCII por ID de la fixture, sin atribuirlo
a LF/SQL o compatibilidad de colación IBM.

La demostración rechaza QTY=-1 en A4, corrige a 4 y conserva ediciones de otras
páginas. Resultado: A1/A2/A3/A4/A7, cinco líneas, QTY total 15, NET total 15.55,
dos páginas PRTF. Incluye validación de un total fuera de rango y corrección,
exactitud más allá de binary64, inactivos, grupo vacío, cancelación y bindings
incompatibles de fuentes reales. Los tests de integración permanecen en proceso.

## Alcance que sigue abierto

Esto no crea programas/archivos catalogados, terminales, jobs, historia, spool,
SQL, persistencia, firmas o credenciales. No ejecuta ni modifica los cinco
archivos F09 pendientes; tampoco reintenta el acceso 403. Las construcciones
DDS adicionales no implementadas de D07AL/D07AM siguen rechazadas.

El siguiente enlace al sistema necesita componentes aún no implementados:
CRTDSPF/CRTPRTF y catalogación, transporte/adaptador de pantalla y bindings de
productores C/CL/COBOL/RPG (el frontend RPG también falta). La prueba completa
por runtime/jobs/historial tocaría el circuito F09 detenido. No se inicia ese
enlace automáticamente. G07/G11 y A04/A07 instalados/multiusuario siguen abiertos.
