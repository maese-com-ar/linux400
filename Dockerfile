# Ubuntu 26.10. Keep development builds independent of a moving tag.
FROM ubuntu:26.10@sha256:29ac5e68db830ab61b7d77c1ffdb78c73f0631de88a5d77bf4399868f64f38dd

# Prevenir interacciones bloqueantes y consolidar ENV
ENV DEBIAN_FRONTEND=noninteractive \
    RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    LLVM_SYS_231_PREFIX=/opt/llvm \
    L400_BPF_CLANG=/opt/llvm/bin/clang \
    PATH=/usr/local/cargo/bin:/opt/bpf-linker/bin:/opt/llvm/bin:$PATH

# 1. Instalar Toolchain del Sistema + ca-certificates (CRÍTICO)
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential \
    ca-certificates \
    curl \
    git \
    pkg-config \
    zstd \
    libzstd-dev \
    libxml2-dev \
    libedit-dev \
    libffi-dev \
    libncurses-dev \
    libelf-dev \
    zlib1g-dev \
    libdb-dev \
    && rm -rf /var/lib/apt/lists/*

COPY scripts/build/fetch_native_tool.sh /usr/local/bin/
RUN fetch_native_tool.sh llvm /opt/llvm && fetch_native_tool.sh bpf-linker /opt/bpf-linker

# 2. Instalar Rust via rustup
# Se usa el PATH definido en ENV para que rustup sea reconocido inmediatamente
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y \
    --default-toolchain 1.100.1 && \
    # Usamos la ruta completa o confiamos en el ENV PATH definido arriba
    /usr/local/cargo/bin/rustup component add rust-src

WORKDIR /linux400

CMD ["/bin/bash"]
