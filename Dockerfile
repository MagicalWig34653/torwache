# The management page is the same on every platform: build it once, natively.
FROM --platform=$BUILDPLATFORM node:24-alpine AS web
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend ./
RUN npm run build

FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY --from=web /src/frontend/dist frontend/dist
RUN cargo build --locked --release -p service

FROM alpine:3.25
RUN mkdir -p /var/lib/torwache /etc/torwache && chown 10001:10001 /var/lib/torwache
COPY CHANGELOG.md /usr/share/torwache/
COPY --from=build /src/target/release/torwache /usr/local/bin/
USER 10001:10001
EXPOSE 8080
HEALTHCHECK --interval=10s --timeout=3s --start-period=5s --retries=3 \
    CMD ["wget", "-q", "-O", "/dev/null", "http://127.0.0.1:8080/healthz"]
ENTRYPOINT ["torwache"]
