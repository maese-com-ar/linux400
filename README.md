# Linux/400

Linux/400 integra un entorno de operación y desarrollo inspirado en OS/400 sobre Linux. Proporciona bibliotecas, objetos tipados, autoridades, archivos de datos, trabajos y una consola de pantalla verde.

El runtime está desarrollado en Rust. Los objetos utilizan filesystem y xattrs; el servicio de datos puede utilizar PostgreSQL para compartir registros, SQL y transacciones. La política eBPF LSM protege el catálogo en plataformas compatibles.

La distribución está en desarrollo. El [plan de implementación](docs/plan/implementation_plan.md) define el alcance completo; [estado del producto](docs/PROJECT.md) identifica capacidades disponibles y pendientes. No se ofrece compatibilidad binaria con IBM i.

## Desarrollo

Se requiere Linux con xattrs, Rust estable y toolchain C. PostgreSQL y GnuCOBOL son necesarios para los flujos de datos y COBOL. Las pruebas de integración utilizan contenedores Docker.

Usar últimas versiones estables verificadas; pins, auditoría y excepciones de
compatibilidad figuran en [Dependencias](docs/DEPENDENCIES.md).

```sh
cargo build --locked --workspace --exclude l400-ebpf --lib --bins --examples
cargo fmt --all --check
cargo clippy --locked --workspace --exclude l400-ebpf --all-targets -- -D warnings
python3 -B scripts/test/test_workspace.py
cargo test --locked --workspace --exclude l400-ebpf --doc --no-fail-fast -- --test-threads=1
```

El ejecutor `test_workspace.py` genera los insumos nativos C, COBOL y RPG
y ejecuta en serie las pruebas que abren el catálogo y crean procesos.
Requiere `cc`, GnuCOBOL con su biblioteca de desarrollo y los compiladores
del workspace. Para un SDK de COBOL privado usar `L400_COBOL_ROOT` apuntando
al directorio que contiene `usr/bin/cobc`.

El programa eBPF requiere su toolchain específica. No se incluye en la construcción ordinaria de usuario.

## Documentación

| Documento | Contenido |
| --- | --- |
| [Visión del sistema](docs/KERNEL.md) | Objetivo y perfiles de plataforma. |
| [Estado del producto](docs/PROJECT.md) | Alcance implementado y requisitos abiertos. |
| [Plan](docs/plan/implementation_plan.md) | Fases, requisitos y aceptación. |
| [Base de implementación](docs/plan/baseline.md) | Evidencia técnica y limitaciones. |
| [Guía por rol](docs/cheetsheet.md) | Comandos de consola, desarrollo, pedidos y recuperación. |
| [Matriz de comandos](docs/COMMAND_MATRIX.md) | Definiciones del servicio instalado y rutas directas de desarrollo. |
| [Construcción y pruebas](scripts/README.md) | Artefactos, validación e instalación. |
| [Operación](docs/OPERACION.md) | Turno, perfiles, servicios y apagado. |
| [Recuperación](docs/BACKUP_RESTORE.md) | Objetos, disco completo y actualización. |
| [Entrega](docs/ENTREGA.md) | Medios, verificación sin conexión y recepción independiente. |

La [guía de consola](docs/CONSOLE.md) describe los formatos de pantalla y el teclado.

## Componentes

| Componente | Función |
| --- | --- |
| `libl400` | Objetos, autoridades, servicio de ejecución, datos y ABI. |
| `l400-ebpf-common`, `l400-ebpf`, `l400-loader` | Contrato, política kernel y carga supervisada. |
| `cl_compiler/clc`, `c400_compiler`, `cob400_compiler` | Compilación CL, C y COBOL; publicación de programas. |
| `os400-tui` | Sesión, consola, administración y desarrollo interactivo. |
| `l400-ptf-create`, `l400-ptf-server` | Creación y [entrega de mantenimiento firmado](docs/PTF_FORMAT.md#distribución-service). |
| `l400-savsys-transfer` | [Copia local y remota de respaldos cifrados](docs/BACKUP_RESTORE.md#transferencia-opcional-de-una-copia-cifrada) entre estaciones. |
| `scripts` | Construcción, instalación, soporte y pruebas. |

## Perfiles

`dev` permite desarrollar sin protección kernel obligatoria. `degraded` identifica una plataforma con protección parcial. `full` requiere política eBPF activa, BTF, cgroups v2 y almacenamiento persistente con xattrs. ZFS con `xattr=sa` es la configuración preferida de almacenamiento.

La clasificación de plataforma no acredita por sí sola la aceptación del producto. La instalación, recuperación y operación deben verificarse sobre el artefacto entregado.
