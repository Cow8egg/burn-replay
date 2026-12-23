FROM rust:1.100.1-alpine@sha256:1906bb6dd3d6de828a5b0707f06fb35c1f1de4e79c3bceb0193df54e7caa6d32 AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
COPY fixtures/ fixtures/
RUN host="$(rustc -vV | sed -n 's/^host: //p')" && \
    RUSTFLAGS="-C target-feature=+crt-static" cargo build --locked --release --target "$host" && \
    cp "target/$host/release/burn-replay" /binary

FROM scratch
COPY --from=build /binary /burn-replay
USER 65532:65532
ENTRYPOINT ["/burn-replay"]
CMD ["demo"]
