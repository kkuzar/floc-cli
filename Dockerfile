FROM rust:1-bookworm AS rust-build
WORKDIR /src
COPY rust/ .
RUN cargo build --locked --release -j 2

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends git && rm -rf /var/lib/apt/lists/* \
    && git config --system safe.directory /repo
COPY --from=rust-build /src/target/release/floc-rust /usr/local/bin/
WORKDIR /repo
