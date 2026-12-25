# Linux/400 · Integración del 25 de diciembre de 2026

El par de medios de laboratorio 0.2.0 procede del commit
`eed3e8e666fae2bd61eac7f74a4466db947e3758`. Ambos superaron la
instalación, el mantenimiento con interrupción, la restauración funcional
y el retorno a una instalación anterior. En la primera prueba de volumen
ambos excedieron el presupuesto de latencia. Ambos cumplieron los seis
límites en la repetición. **La entrega sigue abierta.**

Este registro continúa los [hitos H0–H11](integracion-20261223.md) y
el [informe anterior](integracion-20261224.md). La aceptación se rige por
los [requisitos](requirements.md) y el [registro de controles](gates/README.md).

## Medios comprobados

| Perfil | SHA-256 de la ISO | Kernel | Instalación UEFI |
| --- | --- | --- | --- |
| full | `6d3568d58e9eb7795d0e25933ecea81e353cad0d2844a7d5ff0243e15e92586d` | 7.3.11-0-lts | 51 controles |
| degraded | `dc094fdf640c7b7f74d2d6949df9acfddf7b16e9dce44bb447d5fa8ba232c6cc` | 7.3.11-0-virt | 49 controles |

- **H0 y H9.** Se verificaron los cinco archivos de cada inventario
  de sumas. Cada medio identifica 247 paquetes Cargo y 42 de construcción.
  El perfil full identifica 145 de usuario y 33 entradas de kernel.
  En degraded se registraron 136 y 31. Consultar las
  [dependencias y diferencias por plataforma](../DEPENDENCIES.md).
- **H1–H6.** Se ensayaron permisos entre sesiones, desarrollo desde el
  editor, ejecución de los cuatro lenguajes, PostgreSQL 19.0, ventas
  concurrentes, cierre batch, spool, servicios y operación de consola.
  El disco full superó 183 comprobaciones de la prueba instalada.
  La prueba adicional del disco degraded superó 167 tras corregir dos
  supuestos de ZFS del verificador. La prueba de UID sobre ext4 comprueba
  el montaje y la migración de identidad. Se conserva la distinción entre
  las pruebas instaladas y los ensayos privados de bindings.
- **H7 y H8.** Se repitieron el guardado cifrado y la recuperación
  de la aplicación en otra VM, la interrupción de una PTF firmada y la
  vuelta al nivel anterior. En ambos perfiles la migración desde
  `0073ca52aa5a71a27ca2bc80748290b077024651` pasó del catálogo de
  comandos 103 y SQL 7 al 116 y SQL 8. El retorno se verificó arrancando
  de nuevo el disco anterior. En full se observaron ZFS con `xattr=sa`,
  BTF, 25 hooks BPF LSM y cgroups v2. Degraded declara las capacidades
  ausentes y conserva las comprobaciones del servicio.

## H10 · Primera medición en cada instalación

La prueba de [capacidad](../architecture/installed-capacity.md) se ejecutó
desde `1085c7f29ee0a88d88719dd77fd87c74a0663d95` sobre copias privadas
de los discos. KVM, cuatro vCPU, 8 GiB, almacenamiento no rotativo,
1.000.000 de registros y 1.000 salidas. Hubo 20 sesiones y diez trabajos
batch simultáneos. Las dos mediciones pidieron 600 segundos de carga mixta.
En cada una se confirmaron 30 transacciones y se deshicieron nueve.
Se comprobaron los 120 efectos del batch, las claves de las transacciones
y la integridad de los datos y las salidas tras reiniciar los servicios.

| p95 local en ms | Máximo | full | degraded |
| --- | ---: | ---: | ---: |
| Eco 80×24 | 100 | **115,49** | 26,39 |
| Eco 132×27 | 100 | **154,83** | 32,81 |
| Navegación 80×24 | 100 | 63,26 | 26,10 |
| Navegación 132×27 | 100 | 40,70 | 29,42 |
| Consulta por clave | 1.000 | **1.505,97** | **1.484,34** |
| Listado de salidas | 1.000 | 625,16 | 507,02 |

`--verify-only` reprodujo ambos rechazos de N04. En el host había también
trabajo de desarrollo y otro ensayo de carga. Esa coincidencia no determina
la causa. Las mediciones SSH del ensayo de instalación, sin la carga de
referencia, se mantienen aparte. El mayor p95 de eco fue 71,69 ms en full
y 22,83 ms en degraded.

| Evidencia local | SHA-256 |
| --- | --- |
| RESULT.json de full | `de77e56a6408fcfaff3d914f5d587156edf6dbd40c2c5a5f88f88276704ec295` |
| RESULT.json de degraded | `72e79e821155448ab284988b0e5209cee9d4c6893fe86790cfd717e28d846bfd` |
| Revisión conjunta con ambos ensayos | `7b3c04501d61366ae18fd0feeccd8b4e8047a8b9935fc505a1c40c23182849b9` |

## H10 · Segunda medición sobre los mismos discos

Se repitió la prueba de 600 segundos con la misma sonda de
`1085c7f29ee0`, la misma carga y los mismos límites. Durante el intervalo
de medición de latencia se evitaron compilaciones en el host. El otro
ensayo prolongado continuó en una VM aparte. Se registraron la frecuencia
de CPU y la memoria del host en ese intervalo. Esas observaciones no
permiten asignar el cambio de latencia a una causa única.

| p95 local en ms | Máximo | full | degraded |
| --- | ---: | ---: | ---: |
| Eco 80×24 | 100 | 4,75 | 15,23 |
| Eco 132×27 | 100 | 3,72 | 31,71 |
| Navegación 80×24 | 100 | 5,67 | 16,41 |
| Navegación 132×27 | 100 | 3,22 | 15,02 |
| Consulta por clave | 1.000 | 87,57 | 771,85 |
| Listado de salidas | 1.000 | 53,83 | 380,79 |

Se confirmaron 30 transacciones y se revirtieron nueve por perfil.
Cada instalación mantuvo la identidad de diez procesos batch y las 20
sesiones durante las mediciones. La revisión sin arranque reprodujo las
dos salidas y el revisor conjunto reconoció N03 y N04 en esta repetición.
La variación respecto del primer ensayo exige conservar ambas series y
comprobar los picos horarios durante N05. Los ensayos de diagnóstico
reducidos se mantienen fuera de estas dos series.

| Evidencia de repetición | SHA-256 |
| --- | --- |
| RESULT.json de full | `d38fd6f54902a1a15890a67c3cb7be85688a4426a3186cc281b0d79ff09c9ef8` |
| RESULT.json de degraded | `1454840a40a80fd156ba6dcdf1c29a0c09f29aee0f847f0727d8b4065063d59e` |
| Revisión conjunta | `6d6b313f92f966b6f7ac0ec2f50b8a4062e872cacb43aaca49f8568384209337` |
| Declaración local sin firma | `f6a4efd7d6d48782dd07c6f0c6efff65a78e528c1deb12aba7a43c5c04094a9e` |

## H10 y H11 · Criterios pendientes de este corte

El informe de esta primera serie, obtenido con el revisor de `0aeccf3ae6c8`,
reconoce N03 en los dos perfiles. El segundo, obtenido con el revisor de
`75ba07138fef`, añade N04. Quedan N05 y N06 en ambos.
N05 exige 86.400 segundos tras la preparación y N06 exige la pérdida
del disco con 10 GiB lógicos y cotejo del diario. Los ensayos de otra
revisión permanecen identificados por separado.

Las mismas 15 declaraciones de licencia requieren una decisión del titular
en ambos inventarios. La planilla local se generó sin participantes ni
resultados. N07 requiere tres usuarios experimentados e independientes,
al menos un 90 % de autonomía y todos los recorridos críticos sin shell.
Quedan la revisión de los responsables, la firma de los medios y la
autorización de publicación. No se publicaron imágenes.
