#!/bin/bash
# Start a multi-architecture Buildx environment (amd64 / arm64)
# based on the Linux/400 development environment

set -e

echo "=== Configuring QEMU for multiple architectures ==="
docker run --rm --privileged multiarch/qemu-user-static --reset -p yes

echo "=== Testing ARM64 through QEMU ==="
docker run --rm -it --platform linux/arm64 ubuntu:26.04 uname -m

echo "=== Starting Buildx ==="
# Create the builder if missing and select it
docker buildx create --name linux400_builder --use || docker buildx use linux400_builder

echo "=== Building and packaging the multi-architecture Docker image ==="
# Build for x86_64 (LAM) and ARM64 (TBI) together
# Change "acastiglia" to use a different Docker Hub namespace

docker buildx build \
    --platform linux/amd64,linux/arm64 \
    -t acastiglia/linux400-build-env:latest \
    --push .

echo "Build complete!"
echo "Start a local development container with:"
echo "docker run --rm -it --privileged -v \$(pwd):/linux400 acastiglia/linux400-build-env:latest"
