# Política eBPF de Linux/400

El código sigue el contrato v2.5 mediante trece hooks LSM para apertura, ejecución, atributos reservados y cambios de nombre, eliminación o enlaces de objetos etiquetados y altas en bibliotecas.

El allowlist incluye *JOBD/*CLS/*RTGE con índices anteriores conservados. La verificación histórica de VM corresponde a v2.3 y no califica esta extensión v2.5, attachment/proveniencia del binario o perfil full. El servicio exige un status de loader del mismo contrato; consultar [política kernel](../docs/architecture/kernel-policy.md) para evidencia y límites. No basta actualizar el texto de un status.

La política reconoce tipos completos, UID efectivo, grupos primarios y suplementarios, propietario y `*PUBLIC`. Distingue lectura y escritura. Sólo los objetos `*PGM` con atributo `C`, `CL` o `ELF` pueden ejecutarse. Las exclusiones privadas prevalecen sobre concesiones de grupo y públicas. Los atributos `user.l400.*` sólo pueden ser modificados por la cuenta de servicio configurada, incluso en archivos sin catalogar.

## Construcción

Desde la raíz, con Rust nightly, `rust-src`, `bpf-linker` y Clang 21 con target BPF disponibles (`L400_BPF_CLANG` permite seleccionar el compilador):

```bash
cargo +nightly build -Z build-std=core -p l400-ebpf --target bpfel-unknown-none --release
```

La configuración del repositorio conserva BTF y la ABI de las funciones externas del kernel. No sustituir sus opciones de enlace por una compilación sin BTF.

## Verificación

```bash
L400_KERNEL_IMAGE=/ruta/al/vmlinuz ./test_e2e_bpf.sh
```

La prueba requiere QEMU/KVM, BusyBox estático, compilador C con enlace estático y binarios de loader y runtime previamente construidos. Se ejecuta en una VM descartable; no modifica los LSM del host.

El [contrato de la política](../docs/architecture/kernel-policy.md) describe reglas, evidencia y pendientes. Las pruebas de apertura y ejecución no certifican el perfil completo de la distribución.
