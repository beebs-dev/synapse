ARG RUNTIME_IMAGE=debian:bullseye-slim
ARG BASE_IMAGE=thavlik/synapse-base:latest

FROM ${BASE_IMAGE} AS builder
COPY seer/common/src seer/common/src
COPY common/src common/src
COPY iam/src iam/src
COPY scribe/src scribe/src
WORKDIR /app/scribe
RUN cargo build --release --bin synapse-scribe

FROM ${RUNTIME_IMAGE}
ENV SCRIBE_ENDPOINT=http://localhost:80
COPY --from=builder /app/target/release/synapse-scribe /usr/local/bin/synapse-scribe
CMD ["synapse-scribe"]
