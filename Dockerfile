# The dedicated server. Build from the repository root:
#   docker build -t tumblefire-server .
#   docker run --rm -p 7777:7777 tumblefire-server --bot-fill 4
# To let people join with a code (LILYPAD_SERVER), and keep that code, it needs one volume:
#   docker run --rm -e LILYPAD_SERVER -e LILYPAD_IDENTITY=/data/lilypad.key -v tumblefire:/data ...
# It speaks plain ws://; put a TLS-terminating proxy in front for wss:// (see docs/server.md).

FROM rust:1.97-slim-bookworm AS build
WORKDIR /src
# The client is a workspace member, so cargo wants to see it, but it is not compiled.
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p tumblefire-server --bin tumblefire-server \
    && cp target/release/tumblefire-server /usr/local/bin/

# The notices of all that is inside, as in the archives of the server. The image of Rust has no Python,
# so this one borrows its cargo.
FROM python:3.13-slim-bookworm AS notices
WORKDIR /src
ENV CARGO_HOME=/usr/local/cargo RUSTUP_HOME=/usr/local/rustup
COPY --from=build /src .
COPY tools/package/crate_licenses.py tools/package/
RUN --mount=type=bind,from=build,source=/usr/local/rustup,target=/usr/local/rustup \
    --mount=type=bind,from=build,source=/usr/local/cargo/bin,target=/usr/local/cargo/bin \
    --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    PATH="$CARGO_HOME/bin:$PATH" python3 tools/package/crate_licenses.py > /licenses.txt

FROM debian:bookworm-slim
ARG VERSION=dev
# `source` also links the package on ghcr.io to the repository.
LABEL org.opencontainers.image.title="Tumblefire server" \
      org.opencontainers.image.version="$VERSION" \
      org.opencontainers.image.documentation="https://github.com/PNRxA/tumblefire/blob/main/docs/server.md" \
      org.opencontainers.image.source="https://github.com/PNRxA/tumblefire" \
      org.opencontainers.image.description="Tumblefire dedicated server"
# /data is for any user (--user), as a new volume takes over who may write there.
RUN useradd --system --no-create-home tumblefire && mkdir -m 1777 /data
COPY --from=build /usr/local/bin/tumblefire-server /usr/local/bin/
COPY --from=notices /licenses.txt /usr/share/doc/tumblefire-server/
USER tumblefire
EXPOSE 7777
ENTRYPOINT ["tumblefire-server"]
