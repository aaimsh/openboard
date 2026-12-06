# OpenBoard Online's server, with `ob`, built from source. compose.yaml builds it; by hand, from
# online/:  docker build -f deploy/Dockerfile -t openboard-online-server .
#
# The image runs as a user without privileges, listens on 8787 and answers Docker's health check
# with `ob-server check`. Settings come from the environment (see crates/ob-server/src/main.rs).

FROM rust:1-trixie AS build
WORKDIR /src
# The whole workspace (cargo reads every member's manifest); .dockerignore leaves out target/
# and docs/. rust-toolchain.toml names the Rust version, which rustup fetches if the image's
# differs.
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p ob-server -p ob-cli --bin ob-server --bin ob \
 && install -d /out \
 && install -m 0755 target/release/ob-server target/release/ob /out/

FROM debian:trixie-slim
# The certificates `ob` checks servers with (the build image has them), and the user it runs as.
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
RUN useradd --system --uid 10001 --user-group --home-dir /nonexistent --shell /usr/sbin/nologin openboard
COPY --from=build /out/ob-server /out/ob /usr/local/bin/
USER openboard
ENV OB_BIND=0.0.0.0:8787
EXPOSE 8787
HEALTHCHECK --interval=10s --timeout=6s --start-period=60s --retries=3 CMD ["ob-server", "check"]
ENTRYPOINT ["ob-server"]
