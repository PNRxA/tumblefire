# The dedicated server. Build from the repository root:
#   docker build -t tumblefire-server .
#   docker run --rm -p 7777:7777 tumblefire-server --bot-fill 4
# It speaks plain ws://; put a TLS-terminating proxy in front for wss:// (see docs/server.md).

FROM rust:1.97-slim-bookworm AS build
WORKDIR /src
# The client is a workspace member, so cargo wants to see it, but it is not compiled.
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p tumblefire-server --bin tumblefire-server \
    && cp target/release/tumblefire-server /usr/local/bin/

FROM debian:bookworm-slim
ARG VERSION=dev
# `source` also links the package on ghcr.io to the repository.
LABEL org.opencontainers.image.title="Tumblefire server" \
      org.opencontainers.image.version="$VERSION" \
      org.opencontainers.image.documentation="https://github.com/PNRxA/tumblefire/blob/main/docs/server.md" \
      org.opencontainers.image.source="https://github.com/PNRxA/tumblefire" \
      org.opencontainers.image.description="Tumblefire dedicated server"
RUN useradd --system --no-create-home tumblefire
COPY --from=build /usr/local/bin/tumblefire-server /usr/local/bin/
USER tumblefire
EXPOSE 7777
ENTRYPOINT ["tumblefire-server"]
