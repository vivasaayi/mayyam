FROM debian:bookworm-slim@sha256:734a72b3d6142a71993b4bc580ca01d8ca687f77a2c422d96a961d3376b179bc
RUN apt-get update && apt-get install -y --no-install-recommends nginx ca-certificates curl postgresql-client libssl3 && rm -rf /var/lib/apt/lists/*
ARG REVISION
LABEL org.opencontainers.image.revision=$REVISION
COPY deploy/nginx.conf /etc/nginx/nginx.conf
COPY --chmod=755 deploy/start /opt/mayyam/start
COPY frontend/build/ /opt/mayyam/web/
RUN chmod -R a+rX /opt/mayyam/web
COPY --chmod=755 deploy/out/mayyam /opt/mayyam/mayyam
USER 10001:10001
WORKDIR /tmp
ENTRYPOINT ["/opt/mayyam/start"]
