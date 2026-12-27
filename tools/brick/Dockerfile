# ARM64 cross-compile image for Linux handhelds (TrimUI Brick / Knulli, Anbernic / muOS / ROCKNIX).
# Notice: no libsdl2-dev:arm64 required — domtracker dlopens the handheld's native libSDL2-2.0.so.0 at runtime.
FROM rust:1-bookworm

RUN apt-get update && apt-get install -y --no-install-recommends \
    g++-aarch64-linux-gnu gcc-aarch64-linux-gnu binutils-aarch64-linux-gnu \
    && rm -rf /var/lib/apt/lists/*

RUN rustup target add aarch64-unknown-linux-gnu

ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
ENV CXX=aarch64-linux-gnu-g++
ENV AR=aarch64-linux-gnu-ar
