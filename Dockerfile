# syntax=docker/dockerfile:1
FROM scratch AS archive-amd64
ADD --checksum=sha256:61545c17c3120fb7412f896d248b11993af04ec8817aad3649c55b2afb044963 https://bitcoincore.org/bin/bitcoin-core-32.1/bitcoin-32.1-x86_64-linux-gnu.tar.gz /core.tar.gz

FROM scratch AS archive-arm64
ADD --checksum=sha256:7ed37c7373eb6aa3e3f72842596a1afeba1b223717033cade9842b25773e1922 https://bitcoincore.org/bin/bitcoin-core-32.1/bitcoin-32.1-aarch64-linux-gnu.tar.gz /core.tar.gz

FROM archive-${TARGETARCH} AS core-download

FROM rust:1.95-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
RUN cargo build --release --locked

FROM debian:bookworm-slim AS runtime
COPY --chmod=755 scripts/docker-as-owner.sh /usr/local/bin/docker-as-owner
ENTRYPOINT ["docker-as-owner"]

FROM runtime AS node
COPY --chmod=755 scripts/node-health.sh /usr/local/bin/node-health
RUN --mount=from=core-download,source=/,target=/download \
    tar -xzf /download/core.tar.gz -C /usr/local --strip-components=1 \
        bitcoin-32.1/bin/bitcoind bitcoin-32.1/bin/bitcoin-cli bitcoin-32.1/libexec/bitcoin-node
WORKDIR /data/node

FROM runtime AS miner
COPY --chmod=755 scripts/init-miner-config.sh /usr/local/bin/init-miner-config
COPY --from=build /src/target/release/btc-mining-lite /usr/local/bin/
COPY --chmod=755 scripts/docker-miner.sh /usr/local/bin/docker-miner
WORKDIR /data
CMD ["docker-miner"]
