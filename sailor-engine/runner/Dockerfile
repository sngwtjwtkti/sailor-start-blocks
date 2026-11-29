# Headless judge runner. Builds the engine and runs the recorder + judge loop; no GPU or display needed.
# Not built in the authoring sandbox (no Docker there). CI builds the same binary with cargo directly.
FROM rust:1-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends g++ cmake pkg-config && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY sailor-engine/engine-core ./sailor-engine/engine-core
RUN cargo build --release --manifest-path sailor-engine/engine-core/Cargo.toml

FROM debian:bookworm-slim
COPY --from=build /src/sailor-engine/engine-core/target/release/engine-core /usr/local/bin/sailor
COPY sailor-engine/runner/run.sh /usr/local/bin/run-judge
RUN chmod +x /usr/local/bin/run-judge
ENTRYPOINT ["run-judge"]
