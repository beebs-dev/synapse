ARG RUNTIME_IMAGE=debian:bullseye-slim
ARG BASE_IMAGE=thavlik/synapse-base:latest

FROM ${BASE_IMAGE} AS builder
COPY common/src common/src
COPY fs/src fs/src
COPY iam/src iam/src
WORKDIR /app/iam
RUN cargo build --release --bin synapse-iam

FROM ${RUNTIME_IMAGE}
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        ca-certificates \
    && rm -rf /var/lib/apt/lists/*
ENV IAM_ENDPOINT=http://localhost:80
COPY --from=builder /app/target/release/synapse-iam /usr/local/bin/synapse-iam
CMD ["synapse-iam"]
