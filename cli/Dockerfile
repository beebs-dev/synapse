ARG RUNTIME_IMAGE=debian:bullseye-slim
ARG BASE_IMAGE=thavlik/synapse-base:latest

FROM ${BASE_IMAGE} AS builder
COPY common/src common/src
COPY fs/src fs/src
COPY iam/src iam/src
COPY scribe/src scribe/src
COPY vault/src vault/src
COPY search/src search/src
COPY cli/src cli/src
WORKDIR /app/cli
RUN cargo build --release --bin synapse

FROM ${RUNTIME_IMAGE}
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        ca-certificates wget curl \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/synapse /usr/local/bin/synapse
CMD ["synapse"]
