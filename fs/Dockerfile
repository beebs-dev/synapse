ARG RUNTIME_IMAGE=debian:bullseye-slim
ARG BASE_IMAGE=thavlik/synapse-base:latest

FROM ${BASE_IMAGE} AS builder
COPY common/src common/src
COPY iam/src iam/src
COPY scribe/src scribe/src
COPY fs/src fs/src
WORKDIR /app/fs
RUN cargo build --release --bin synapse-fs

FROM ${RUNTIME_IMAGE}
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        ca-certificates \
    && rm -rf /var/lib/apt/lists/*
ENV FS_ENDPOINT=http://localhost:80
COPY --from=builder /app/target/release/synapse-fs /usr/local/bin/synapse-fs
CMD ["synapse-fs"]
