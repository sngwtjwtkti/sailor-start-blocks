FROM rust:1.86-bookworm AS build
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config libx11-dev libxi-dev libxrandr-dev libxcursor-dev libxinerama-dev \
    libxkbcommon-dev libwayland-dev libvulkan-dev libudev-dev \
    && rm -rf /var/lib/apt/lists/*
COPY sailor-engine/engine-core ./sailor-engine/engine-core
COPY sailor-engine/engine-worker ./sailor-engine/engine-worker
RUN cargo build --release --manifest-path sailor-engine/engine-core/Cargo.toml
RUN cargo build --release --manifest-path sailor-engine/engine-worker/Cargo.toml

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates libx11-6 libxi6 libxrandr2 libxcursor1 libxinerama1 \
    libxkbcommon0 libwayland-client0 libwayland-cursor0 libwayland-egl1 \
    libvulkan1 libudev1 \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/sailor-engine/engine-core/target/release/engine-core /usr/local/bin/sailor-engine-core
COPY --from=build /src/sailor-engine/engine-worker/target/release/sailor-engine-worker /usr/local/bin/sailor-engine-worker
ENV HOST=0.0.0.0:8080 SAILOR_ENGINE_BIN=/usr/local/bin/sailor-engine-core
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/sailor-engine-worker"]
