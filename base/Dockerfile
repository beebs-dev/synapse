ARG BASE_IMAGE=rust:1-slim-bullseye

FROM ${BASE_IMAGE} AS chef
RUN cargo install cargo-chef
COPY . /app
WORKDIR /app
RUN cargo chef prepare --recipe-path recipe.json

FROM ${BASE_IMAGE}
RUN apt-get update \
    && apt-get install -y \
    pkg-config libssl-dev build-essential cmake zlib1g libzstd-dev \
    && rm -rf /var/lib/apt/lists/* \
    && apt-get clean

RUN cargo install cargo-chef
WORKDIR /app
COPY Cargo.toml .
COPY Cargo.lock .

COPY iam-client iam-client
COPY vault-client vault-client
COPY common/Cargo.toml common/Cargo.toml
COPY fs/Cargo.toml fs/Cargo.toml
COPY iam/Cargo.toml iam/Cargo.toml
COPY vault/Cargo.toml vault/Cargo.toml
COPY --from=chef /app/recipe.json recipe.json
RUN cargo chef cook --release --recipe-path recipe.json
