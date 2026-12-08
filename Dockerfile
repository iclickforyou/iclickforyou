# Stage 1: Build WASM bundle + native Rust backend
FROM rust:slim AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    curl ca-certificates pkg-config build-essential \
    && rm -rf /var/lib/apt/lists/*

RUN rustup target add wasm32-unknown-unknown \
    && curl -fsSL https://github.com/rustwasm/wasm-pack/releases/download/v0.13.1/wasm-pack-v0.13.1-x86_64-unknown-linux-musl.tar.gz \
    | tar -xz -C /tmp \
    && mv /tmp/wasm-pack-v0.13.1-x86_64-unknown-linux-musl/wasm-pack /usr/local/bin/wasm-pack

WORKDIR /app
COPY Cargo.toml ./
COPY src ./src
COPY index.html ./
COPY demo ./demo
COPY _next ./_next

RUN wasm-pack build --target web \
    && cargo build --release --bin snapbridges-wasm

# Stage 2: Minimal runtime image
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /app/target/release/snapbridges-wasm /app/snapbridges-wasm
COPY --from=builder /app/index.html /app/index.html
COPY --from=builder /app/pkg /app/pkg
COPY --from=builder /app/demo /app/demo
COPY --from=builder /app/_next /app/_next

RUN mkdir -p /app/data
VOLUME ["/app/data"]

ENV PORT=8080
EXPOSE 8080

CMD ["/app/snapbridges-wasm"]
