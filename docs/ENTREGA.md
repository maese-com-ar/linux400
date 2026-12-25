# Entrega y verificación sin conexión

El paquete vincula los dos medios, las fuentes y las instrucciones de
operación con la revisión técnica. Prepararlo no firma los archivos.
Una firma válida acredita esos bytes y la clave admitida por la política
local. La autorización de publicación y la aceptación de la jornada se
registran por separado.

## Estación de preparación

1. Conservar las instalaciones probadas y sus archivos originales.
   Completar el [registro de calificación](plan/gates/README.md). Guardar
   la salida JSON de `candidate_review.py` en `$REVIEW`. La salida 1
   identifica pendientes y sirve para un ensayo privado. La salida 2
   indica datos inválidos. Para una entrega pública se necesitan una
   revisión sin pendientes y las aprobaciones correspondientes a esos
   mismos artefactos.
2. Generar con `candidate_review.py --operator-notes "$NOTES"` la
   [guía del operador](plan/gates/entrega-operador.md) junto con el
   informe de esos mismos medios. Verificar que la huella del informe
   coincide con la de `$REVIEW`. Completar la guía con los datos de la
   versión, las limitaciones y las instrucciones vigentes. Mantener la
   línea `L400-REVIEW-SHA256` del borrador. El preparador y el verificador
   rechazan una referencia duplicada o que corresponda a otra revisión.
   Si cambia el informe, volver a generar las notas y revisar las decisiones.
   Revisar las licencias y avisos de cada componente.
   Adjuntar los textos y referencias aprobados en ese documento. Dejar
   fuera secretos, registros de participantes, ubicaciones internas e
   identidades de las máquinas de prueba.
3. Usar una estación de confianza con el historial del commit revisado,
   los [insumos comprobados](DEPENDENCIES.md), directorios privados y
   espacio para ambas copias. `$FULL` y `$DEGRADED` son los directorios
   de evidencia de la versión. Usar destinos nuevos en cada ejecución.

```sh
umask 077
python3 -B scripts/build/release_attestation.py verifier "$VERIFIER"
python3 -B scripts/build/release_attestation.py prepare "$HANDOVER" \
  --full "$FULL" --degraded "$DEGRADED" --review "$REVIEW" --notes "$NOTES"
```

El archivo `RELEASE` se crea al final. Si falta, conservar el diagnóstico
y repetir en una carpeta nueva. El expediente de revisión queda con QA.
La entrega contiene su huella y la lista de pendientes. El preparador
comprueba el manifiesto de cada perfil registrado por el revisor y copia
sus cinco archivos. Relee las copias, compara los insumos compartidos y
vincula los manuales, las herramientas de transferencia y las fuentes obtenidas por `git archive` del
commit exacto. Un cambio de versión, binario o manifiesto requiere otra
revisión. Cambiar las notas también invalida la firma.

## Firma y custodia

El responsable de publicación recibe los medios aceptados y compara con
el registro independiente el commit, la versión, los SHA-256 del candidato,
del informe y de `RELEASE`, las licencias y las decisiones de cada perfil.
Ante una discrepancia se detiene la entrega. Después de la autorización,
la estación de firma externa genera una firma Ed25519 separada de 64 bytes
sobre **todo** `RELEASE` sin modificar finales de línea. Incluye la línea
de dominio `Linux/400 distribution Ed25519 v1` y el JSON UTF-8. La clave
privada permanece en la estación de firma.

Seguridad entrega por un canal de confianza el verificador portátil y su
SHA-256, la huella esperada de `RELEASE`, la clave pública Ed25519 en
formato PEM y la política local. El operador guarda la política en un
archivo regular propio o de root, sin escritura de grupo ni de terceros.
La primera línea es `L400-RELEASE-TRUST-V1`. Cada línea siguiente contiene
`allow` o `revoke`, un espacio y el SHA-256 hexadecimal en minúsculas de
la clave pública DER SubjectPublicKeyInfo. Usar una sola entrada por clave.
Mantener separadas las claves y políticas de distribución, PTF y rescate.

## Verificación en destino

En Linux con Python 3.11 o superior, `/proc` y OpenSSL con Ed25519
instalado en `/usr/bin/openssl`, trabajar sobre una copia de sólo lectura.
Verificar el SHA-256 del verificador por el canal acordado antes de
ejecutarlo. Mantener la firma separada, la política y la clave pública
fuera del directorio recibido. Conservar la salida en el acta del operador.

```sh
python3 -I -B "$VERIFIER" verify "$HANDOVER" \
  --statement-sha256 "$EXPECTED_RELEASE_SHA256" \
  --public-key "$PUBLIC_KEY" --trust-policy "$POLICY" --signature "$DETACHED"
```

Sólo avanzar si la salida es cero, el campo `signature` vale `VERIFIED`,
los pendientes están vacíos y la autorización externa identifica la
misma entrega. El campo `publication` siempre vale `NOT_AUTHORIZED`
porque la herramienta no otorga permisos. Si se rechaza la comprobación,
aislar el paquete y conservar las huellas. Solicitar otra copia por el
canal de distribución. Nunca aceptar una nueva clave sugerida por el medio.

Tras verificar, leer `release-notes.md` y abrir
`manuals-and-ordapp.tar` en un directorio vacío. Los manuales, fuentes
de pedidos y cierre están en `docs`, `examples/order_entry` y
`examples/order_close`. Los documentos históricos de arquitectura son
material de consulta. Aplicar sólo las instrucciones identificadas para
esta versión en las notas. El operador independiente registra el primer
arranque, el uso de la aplicación y la restauración desde la entrega.

### Estación externa de mantenimiento

Después de verificar la entrega, usar las fuentes extraídas de
`manuals-and-ordapp.tar` en una estación Linux aislada. Se requieren Python
3.11 o posterior con TLS 1.3, `renameat2` y OpenSSL. Preparar las herramientas
en esa carpeta. No se necesita un checkout ni acceso a Internet.

```sh
umask 077
python3 -I -B scripts/build/build_ptf_server.py ./l400-ptf-server.pyz
python3 -I -B scripts/build/build_ptf_server.py --tool savsys ./l400-savsys-transfer
```

Para PTF en una estación x86_64 copiar junto al primer ejecutable el
validador estático `/opt/l400/bin/l400-ptf-create` del medio verificado,
con el nombre `l400-ptf-create`. Seguir la [guía de distribución](PTF_FORMAT.md#distribución-service)
usando `service=(./l400-ptf-server.pyz)`. El intercambio con
[GitHub Releases](PTF_FORMAT.md#github-releases) requiere conexión y un
token privado sólo en la estación que publica o descarga. La
[transferencia cifrada de SAVSYS](BACKUP_RESTORE.md#transferencia-opcional-de-una-copia-cifrada)
sólo requiere la segunda herramienta. Cargar las políticas, certificados
e identidades de cada estación mediante el procedimiento independiente
de seguridad.
