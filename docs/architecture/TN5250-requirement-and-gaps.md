# Feature futuro R17 — TN5250 real sobre TCP/IP: contrato, brechas y A13

23/10/2026, D07CA. [Requisito y fuente de Andrés](../plan/client-compatibility-requirements-20261023.md).
Estado vigente D07CB: **diferido por el usuario**, fuera del alcance y criterio de cierre de la versión actual. [Decisión y backlog](../plan/future-client-features.md). Se conserva como meta futura interoperar con un cliente TN5250 real sin winax/SNA/APPC; no se cancela ni se implementa ahora. Este análisis especifica pruebas futuras; no implementa servidor/codec ni abre sockets.

## Referencias y alcance técnico

| Fuente primaria | Uso y límite |
| --- | --- |
| [RFC 854](https://www.rfc-editor.org/rfc/rfc854.html), [856](https://www.rfc-editor.org/rfc/rfc856.html), [885](https://www.rfc-editor.org/rfc/rfc885.html), [1091](https://www.rfc-editor.org/rfc/rfc1091.html) | Telnet, BINARY, EOR y TERMINAL-TYPE: parser incremental, comandos/subnegociación y negociación en cada dirección. |
| [RFC 1205](https://www.rfc-editor.org/rfc/rfc1205.html), §§2–5 | Interfaz TN5250: acuerdo BINARY/EOR/TTYPE, GDS y relación con el flujo 5250. Es Informational; **no define todo el data stream** y remite a SA21-9247. |
| [RFC 1572](https://www.rfc-editor.org/rfc/rfc1572.html) y [4777](https://www.rfc-editor.org/rfc/rfc4777.html) | NEW-ENVIRON, atributos de sesión/device/CCSID/lenguaje, respuestas, colisiones, auto-sign-on y sesiones impresora. 4777 es Informational y **reemplaza 2877**; no usar 2877 como versión vigente. |
| [RFC 1143](https://www.rfc-editor.org/rfc/rfc1143.html) | Método Q para evitar bucles de negociación; candidato de implementación, no obligación de elegir ese algoritmo concreto. |
| IBM, *5494 Remote Control Unit Functions Reference*, SC30-3533-04, Release 3.1, quinta edición agosto de 1995, capítulos15–16 | Comandos/órdenes/formatos del display stream y teclado/AIDs. [Copia archivada](https://ardent-tool.com/5494/SC30-3533-04_5494_Remote_Control_Unit_Functions_Ref_Rel_3_1_1995.pdf), autor IBM, alojamiento no IBM. SHA256 `8f3b1836d23de8dee9506a2e7e0ad2ac2806bfdc4aa4febb032ff04c4178f848`, 25.957.707 bytes. Referencia técnica histórica; no equivale a probar todas las extensiones de IBM i actual ni autoriza redistribuir el libro. |

La ingestión web de ese manual excedió su límite de tamaño; se leyó una copia
pública acotada localmente, sin eludir una denegación. El documento no se incorpora
al repositorio. La página IBM de configuración TLS Telnet devolvió **403**, no se
reintentó; otro PDF `public.dhe.ibm.com/.../v5r2/pt_PT/dsm.pdf` devolvió **502**.
La política de TLS actual de IBM no quedó verificada por esas fuentes. No se
supone que los cifrados históricos del RFC4777 sean una política segura vigente.

El record-type histórico `0x12A0` se describe como SNA GDS en RFC1205. Es un campo
del registro transportado por Telnet/TCP: **no exige implementar SNA/APPC**.
Tampoco se precisa winax. Compatibilidad de cable y nombres/CCSID sería una obligación futura
distinta de copiar SLS/LIC/TIMI o ejecutar binarios IBM; éstos siguen excluidos.

## Capas que se deben implementar y verificar

| Capa | Contrato requerido | Brecha al SHA base D07BZ |
| --- | --- | --- |
| TCP/sesión | Máquina de estados por conexión, límites/buffers/backpressure/timeouts definidos, desconexión limpia, estado aislado; no asumir que un read TCP es un record | No identificado un servidor/listener TN ni contrato de sesión de cable. No se activa ninguno aquí. |
| Telnet | IAC/comandos/subnegociación con escape, aceptación/rechazo por opción/dirección, TTYPE conocido, BINARY y EOR acordados antes de datos; fragmentos/coalescencias y opciones desconocidas sin loops | No codec/negociador TN encontrado en fuentes Rust/Toml/Shell/Python inspeccionadas. SSH PTY es otro protocolo. |
| Framing TN5250 | Longitud big-endian, cabecera GDS fija/variable, opcode y payload, IAC duplicado y `IAC EOR`. La longitud TN se interpreta antes del escape Telnet y no cuenta delimitador EOR; validar límites y cabeceras | No decoder/encoder wire identificado. No inferir por serializer DDS o ANSI. |
| Buffer/pantalla | Clear unit/alternate, Write To Display y control; dirección/cursor, repetición/borrado, atributos y campos, controles de formato/entrada, input/output y teclado/inhibit, read input/modified/immediate según contrato | Modelos DSPF, validación, subfiles y eventos D07/ORDAPP existen en proceso. Falta adaptación al estado y órdenes 5250 reales. |
| Entradas | Bytes/cursor/AID correctos, campos protegidos/editables, longitudes/numéricos/errores, MDT y diferencias CA/CF cuando definidas, Enter/F1–F24/Help/Roll/Reset/Attention y edición del cliente | Eventos del modelo no acreditan AIDs/teclado en cable. No deducir gramática DDS condicionada desde este manual. |
| Modelo y encoding | Nombre TTYPE/dimensiones realmente aceptadas (24×80, 27×132 donde corresponda), atributos/color y CCSID/mapa/conversión de campos; bytes EBCDIC no confundir con UTF-8/ANSI | Contrato de perfiles/modelos/CCSID todavía por fijar. Anunciar capacidades exige implementarlas y probarlas; no silently fallback. |
| Extensiones | NEW-ENVIRON/DEVNAME/CCSID/lenguaje, nombres en colisión y startup responses; query/read/saved screen/structured fields y capacidades extendidas según perfil negociado | No soporte observado. Diferenciar DISPLAY/PRINTER y capacidades de hardware/extensiones; no anunciar una modalidad que no se soporta. |
| Identidad/aplicación | Sign-on/sign-off y sesión de aplicación con autoridad existente; integrar DSPF/flujo de negocio sin exponer shell ni perder contexto | TUI de acceso SSH no es sign-on TN ni integración instalada DSPF. No ejecutar F09/instalar rutas equivalentes para cubrirlo. |
| Cliente oficial IDE | Code for IBM i abre shell SSH xterm y ejecuta `/QOpenSys/pkgs/bin/tn5250`, con mapa/modelo/DEVNAME/connectionString; ese cliente conecta por TCP a TN | Cliente remoto/ruta, canal autorizado y servidor faltantes. Que el usuario vea ANSI por SSH después del emulador no convierte TUI directa en TN. |

La búsqueda estática de `tn5250`, `telnet`, `winax`, SNA y APPC en los tipos de
fuente anteriores no encontró implementación al commit base. Es evidencia negativa
acotada, no una prueba de interoperabilidad ni garantía sobre todas las dependencias.
R01/R10 actuales son componentes aprovechables; R17 sigue **diferido y sin implementar**, fuera de la versión actual.

Las órdenes/structured fields y funciones opcionales de hardware del manual deben
quedar clasificadas en una matriz de capacidades con referencia y prueba, con
rechazos/negociación correctos. El R17 futuro no ordena emular todos los periféricos IBM;
sí exige TN5250 real. Esa distinción no permite recortar el **100% de R16**, omitir
configuraciones terminal del cliente oficial o anunciar modelos/capacidades falsos.
El perfil interoperable de producto y decisiones pendientes deben fijarse antes
de construir; este análisis no da por suficiente una demo de sólo texto.

## Transporte seguro y autenticación: decisiones separadas

TCP/Telnet básico no aporta confidencialidad. TLS, verificación de certificado,
trust store, listeners/binds/puertos, política de texto claro, identidad y
credenciales/auto-sign-on se diseñan y aprueban por separado. RFC4777 documenta
variantes históricas de password substitutes, Kerberos y atributos; describirlas
no autoriza activar mecanismos débiles ni generar credenciales/certificados.
No se fija aquí un endpoint de usuario, ni se asume permitido publicar un servicio.

El perfil SSH interactivo actual continúa rechazando exec/SFTP. R16 necesita una
decisión explícita de acceso de desarrollo para su cliente/terminal; no se
desactiva la restricción ni se reemplaza una operación F09 denegada. Instalar
servicios, modificar firewall o ampliar acceso exige aprobación específica previa.

## A13 futura: interoperabilidad real y evidencia

La [matriz de casos](../plan/client-compatibility/tn5250-acceptance.tsv) enumera
negociación, framing, pantallas, entradas, modelos, encoding, sesión y enlace IDE.
Todos los casos están **NOT_EXECUTED**. Casos de auth/TLS/extensiones requieren
cerrar sus decisiones y acceso antes de ejecutarse; no se convierten en PASS por
estar bloqueados. La matriz es un punto de partida de pruebas, no un codec.

Cliente candidato fijado para reproducir A13:
[tn5250/tn5250](https://github.com/tn5250/tn5250/tree/b8448fecd2825bc8e1aa3361371844fb8f25697d),
commit `b8448fecd2825bc8e1aa3361371844fb8f25697d`, licencia observada LGPL-2.1.
**No se descargó/compiló/instaló/ejecutó el cliente por esta revisión**. Registrar
build/version/dependencias/licencia antes de probar; no afirmar que ya hay un
binario calificado. Un segundo cliente independiente mejora evidencia; IBM ACS
sólo con acceso/licencia existentes y aprobación correspondiente, sin compras.

A13 deberá conservar, con datos sintéticos y acceso aprobado: versión de cliente
y servidor, perfil/modelo/CCSID, transcript de negociación y records decodificados,
acciones de teclado, pantalla/campos y resultado de negocio independiente. Probar
fragmentación por cada frontera IAC/header/record, coalescencia, bytes IAC en datos,
errores/longitudes/órdenes y rechazo de capacidades no negociadas. Los negativos
no sustituyen el recorrido positivo de aplicación desde un emulador real.

Ejecutar también desde VS Code con el **VSIX oficial R16**, siguiendo su shell SSH
y lanzamiento real tn5250→TCP→Linux/400; verificar mapa, modelo, DEVNAME, tamaño,
teclas y retorno de campos al programa. No bastan una captura verde, Frame de
Ratatui, socket de eco ni fixtures que simulen resultados. Correlacionar A12/A13
con R01/R10 y gates de instalación/perfil requeridos; la aceptación local de
componentes no certifica ISO/full, multiusuario o integración instalada.

Resultado actual: análisis/requisitos **PASS documental**, implementación TN y
aceptación con cliente **NOT_EXECUTED / pendientes**. No se abrió ningún puerto,
modificó firewall, habilitó servicio, cambió acceso o tocó el circuito F09.
