# Copyright (c) 2026 Erick Bourgeois, quartier
# SPDX-License-Identifier: Apache-2.0

# Controller image. Static musl binary, distroless base, non-root.
#
# BINARY_FROM selects where the binary comes from. `container` (the default, `make image`)
# compiles it inside the image from the source tree, so nothing but a container runtime is
# needed. `host` copies `dist/quartier-controller`, built by the host's cargo (`make dist`), so
# CI and the kind tier reuse the host's build and still ship exactly this runtime stage.
ARG BINARY_FROM=container
# The compile stage's toolchain image. A moving tag until it carries a digest: pin it here
# as <tag>@sha256:<digest>, from `crane digest docker.io/library/rust:1-slim`.
ARG RUST_IMG=rust:1-slim
# The runtime base, what the published image is. A moving tag until it carries a digest:
# pin it here, from `crane digest cgr.dev/chainguard/static:latest`.
ARG STATIC_BASE=cgr.dev/chainguard/static:latest

FROM ${RUST_IMG} AS build-container
RUN rustup target add x86_64-unknown-linux-musl && apt-get update && apt-get install -y --no-install-recommends musl-tools && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
RUN cargo build --locked --release --target x86_64-unknown-linux-musl -p quartier-controller \
    && cp target/x86_64-unknown-linux-musl/release/quartier-controller /quartier-controller

FROM scratch AS build-host
COPY dist/quartier-controller /quartier-controller

FROM build-${BINARY_FROM} AS build

FROM ${STATIC_BASE}
COPY --from=build /quartier-controller /usr/bin/quartier-controller
USER 65532:65532
ENTRYPOINT ["/usr/bin/quartier-controller"]
