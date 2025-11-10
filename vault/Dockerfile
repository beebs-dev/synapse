ARG RUNTIME_IMAGE=debian:bullseye-slim
ARG BASE_IMAGE=thavlik/synapse-base:latest

FROM ${BASE_IMAGE} AS builder
COPY common/src common/src
COPY iam/src iam/src
COPY scribe/src scribe/src
COPY fs/src fs/src
COPY vault-client/src vault-client/src
COPY vault/src vault/src
WORKDIR /app/vault
RUN cargo build --release --bin synapse-vault

FROM ${RUNTIME_IMAGE}
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        ca-certificates \
    && rm -rf /var/lib/apt/lists/*
ENV VAULT_ENDPOINT=http://localhost:80
COPY --from=builder /app/target/release/synapse-vault /usr/local/bin/synapse-vault
CMD ["synapse-vault"]
