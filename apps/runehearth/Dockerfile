# Build from the top of the repository: docker build -f apps/runehearth/Dockerfile -t runehearth .
FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev gcc make
WORKDIR /src
COPY . .
# Only RuneHearth, so none of the desktop apps' libraries are needed.
RUN sed -i 's|^members = .*|members = ["apps/runehearth"]|' Cargo.toml && cargo build --release -p runehearth && cp target/release/runehearth /runehearth

FROM alpine:3
COPY --from=build /runehearth /usr/local/bin/runehearth
EXPOSE 8430
VOLUME /data
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s CMD ["runehearth", "health"]
ENTRYPOINT ["runehearth"]
