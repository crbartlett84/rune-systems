# Build from the top of the repository: docker build -f apps/runemill/Dockerfile -t runemill .
FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
# Only RuneMill, so none of the desktop apps' libraries are needed.
RUN sed -i 's|^members = .*|members = ["apps/runemill"]|' Cargo.toml && cargo build --release -p runemill && cp target/release/runemill /runemill

FROM debian:trixie-slim
# Jellyfin's ffmpeg comes with NVIDIA, Intel and AMD support built in.
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl gnupg tzdata \
 && curl -fsSL https://repo.jellyfin.org/jellyfin_team.gpg.key | gpg --dearmor -o /usr/share/keyrings/jellyfin.gpg \
 && echo "deb [signed-by=/usr/share/keyrings/jellyfin.gpg] https://repo.jellyfin.org/debian trixie main" > /etc/apt/sources.list.d/jellyfin.list \
 && apt-get update && apt-get install -y --no-install-recommends jellyfin-ffmpeg7 \
 && rmdir /media && apt-get purge -y curl gnupg && apt-get autoremove -y && rm -rf /var/lib/apt/lists/*
COPY --from=build /runemill /usr/local/bin/runemill
ENV PATH=/usr/lib/jellyfin-ffmpeg:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin NVIDIA_DRIVER_CAPABILITIES=compute,video,utility
EXPOSE 8420
VOLUME /config
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s CMD ["runemill", "health"]
STOPSIGNAL SIGTERM
ENTRYPOINT ["runemill"]
