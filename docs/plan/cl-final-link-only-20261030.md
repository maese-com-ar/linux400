# Enlace final y daemon actual sin DB — 30/10/2026

Se completó el productor legítimo del rlib y el enlace del daemon del código
954210c, incluida la corrección del contexto de ejecución SQL. **Ese binario
final pasó las 37 comprobaciones sin DB.** Se reutilizaron los mismos slots
del candidato; no se reconstruyeron ni repitieron los 162 tests del core o
Clippy, cuyos productos conservaron sus hashes.

## Recuperación exacta y fase autorizada

Tras revalidar identidad, bytes y SHA del manifiesto aprobado, se eliminaron
únicamente los 20 temporales del intento detenido: 16 objetos, un archivo y
tres metadatos. No se retiraron directorios ni otros archivos. El df recuperó
346.128.384 B y dejó aproximadamente 6,113 GiB disponibles. La limitación de
visibilidad de archivos abiertos por otros UID ya informada se mantuvo; no se
reintentaron accesos exe/fd/maps denegados ni se afirmó visibilidad global.

La etapa anterior permaneció STOPPED_CAPACITY con sus contadores intactos.
La nueva fase de sólo biblioteca/enlace, explícitamente autorizada después
de la limpieza, mantuvo los límites: inicio mínimo 5,5 GiB, piso final 5 GiB,
reserva 2 GiB, crecimiento máximo 512 MiB y 300 s acumulados de ejecución.
No se rearmó un rlib manualmente desde fragmentos ni se alteraron fingerprints.
Rust 1.99.1/default/opt0/debug0/strip=debuginfo y el grafo e2 calificado fueron
los mismos del core validado. No se reconstruyeron dependencias o SDK.

El rlib terminó con exit0 en 15,711 s; enlace y help del runtime pasaron. La
fase acumuló 16,718 s, con pico muestreado 349.196.288 B (333,0 MiB), debajo
de 512 MiB. La verificación final dejó 6.563.434.496 B libres. Al completar
normalmente, rustc retiró sus temporales nuevos; no quedaron archivos de
compilación residuales en el directorio de productos.

## Evidencia y alcance

| Producto | Bytes | SHA256 |
| --- | ---: | --- |
| rlib final |174632178|`9a607995dffb925f197b383b24703510f7fd54a0d8361630482ec0fc7f5fc5b1`|
| daemon final |41822800|`3328a055948261294dc0318309a26bef10bac8f5f2098e18a3236dc8a6c82455`|

Las 37 comprobaciones se ejecutaron sobre ese hash del daemon: UID real del
kernel, fuente/CRTCLPGM/CALL, UTF-8, RETURN, IF/ELSE y lógica conocidos,
INT/aritmética, DOWHILE cero/tres vueltas, SQL no seleccionado, retorno desde
bucle, reapertura y conservación de objeto/autoridades. PARM por wire y fuente
parametrizada siguieron rechazados; el rechazo no reemplazó el programa.
SQL seleccionado sin adaptador continuó fallando cerrado.

Los dos procesos terminaron con exit0, con cierre durable de sus jobs, retiro
de sockets y fixture eliminado. No se configuró DB ni se crearon credenciales.
No se suman como casos nuevos a los 37 del binario anterior: esta repetición
califica ahora el binario correspondiente al código final.

Los 162 tests y Clippy corresponden al mismo código 954210c. Incluyen los ocho
consumidores autenticados del préstamo Resource con puerto físico sintético;
esta fase no los repitió. El daemon sin DB no ejecuta ese puente contra PG.
Los hashes de los 693 archivos protegidos, baseline 4d2, SDK, ejecutable de
tests y metadata Clippy se conservaron. Fuentes y productos finales quedan
recuperables mediante el checkpoint independiente, sin otro bundle completo.

Esto cierra el bloqueo del enlace final. G06 permanece parcial y cerrada;
backend real, Cargo global/root-default/release/RPG, CI, instalación y perfiles
full/BPF/ZFS/cgroups/cross-UID siguen pendientes. La admisión de parámetros
no se habilita. No se fusiona ni despliega PR17 ni se modifica su descripción.
El [contrato del Host autenticado](cl-authenticated-resource-host-20261030.md)
y el plan preliminar conservan sus límites y pendientes funcionales.
