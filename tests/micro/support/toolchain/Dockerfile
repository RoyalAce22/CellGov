# ps3dev + PSL1GHT toolchain image that builds tests/micro/*.
#
# Wraps the ps3dev umbrella project's prebuilt nightly (ps3toolchain +
# PSL1GHT + ps3libraries) instead of compiling gcc and newlib from
# source, so a build takes minutes. The nightly tag is pinned: every
# microtest ELF comes from the same compiler and PSL1GHT commit.
#
#   docker build -t ps3dev tests/micro/support/toolchain
#
# Bump the pin with
#   docker build --build-arg PS3DEV_NIGHTLY=nightly-YYYY-MM-DD \
#     --build-arg PS3DEV_SHA256=<digest> -t ps3dev tests/micro/support/toolchain
# Tags and each archive's sha256 digest are listed by
# `gh api repos/ps3dev/ps3dev/releases`.
#
# The base image and the archive are named by digest, and the Ubuntu
# packages come from one dated snapshot of the Ubuntu archive
# (snapshot.ubuntu.com), so a move of any of them is a change to this
# file and to `ci.sh micro-build-key`. Bump the base with the index
# digest from `docker buildx imagetools inspect ubuntu:24.04`, and the
# packages with a new UBUNTU_SNAPSHOT (YYYYMMDDTHHMMSSZ, UTC). The
# snapshot must be no older than the base image: an older one lacks the
# versions the base already holds, and apt refuses the install.
ARG PS3DEV_NIGHTLY=nightly-2026-07-26
ARG PS3DEV_SHA256=dcbed747e094c6a382dae5b0aacc322a1d4390d9f2849a7d750a96ea398ee8ab
ARG UBUNTU_SNAPSHOT=20261215T000000Z

FROM ubuntu:24.04@sha256:b70dd3c4c01054b2d52f59986b17a9b070612a0a8eee1bc8a8dde885bd120e18
ARG PS3DEV_NIGHTLY
ARG PS3DEV_SHA256
ARG UBUNTU_SNAPSHOT

ENV PS3DEV=/usr/local/ps3dev
ENV PSL1GHT=/usr/local/ps3dev
ENV PATH=${PATH}:/usr/local/ps3dev/bin:/usr/local/ps3dev/ppu/bin:/usr/local/ps3dev/spu/bin
ENV DEBIAN_FRONTEND=noninteractive

# Runtime deps of the prebuilt gcc/binutils (gmp/mpfr/mpc/elf/zlib), plus
# python3 for tests/micro/support/common/patch_toc.py.
#
# Every source of the base image is pointed at the snapshot, and the
# build fails if any other source is left. The service serves a snapshot
# id later than now as the live archive, so the build refuses an id that
# is not a past UTC time. `--error-on=any` fails it on an index apt could
# not fetch, such as one under an id older than the service's first
# snapshot. The snapshot service is HTTPS only, and the base
# image holds no CA certificates, so apt skips the TLS peer check for
# that one host. apt still checks each index's signature against the
# Ubuntu archive key and each package's hash against the index, as it
# did over plain HTTP.
RUN case "${UBUNTU_SNAPSHOT}" in \
      [0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]T[0-9][0-9][0-9][0-9][0-9][0-9]Z) ;; \
      *) echo "UBUNTU_SNAPSHOT ${UBUNTU_SNAPSHOT} is not YYYYMMDDTHHMMSSZ" >&2; exit 1 ;; \
    esac && \
    if [ "$(echo "${UBUNTU_SNAPSHOT}" | tr -d TZ)" -gt "$(date -u +%Y%m%d%H%M%S)" ]; then \
      echo "UBUNTU_SNAPSHOT ${UBUNTU_SNAPSHOT} is later than now" >&2; exit 1; \
    fi && \
    sed -i -E "s#^URIs: http://(archive|security)\.ubuntu\.com/ubuntu/?\$#URIs: https://snapshot.ubuntu.com/ubuntu/${UBUNTU_SNAPSHOT}/#" \
      /etc/apt/sources.list.d/ubuntu.sources && \
    ! grep -h -E '^(URIs:|deb )' /etc/apt/sources.list /etc/apt/sources.list.d/* 2>/dev/null | \
      grep -v -F "https://snapshot.ubuntu.com/ubuntu/${UBUNTU_SNAPSHOT}/" && \
    apt="-o Acquire::https::snapshot.ubuntu.com::Verify-Peer=false" && \
    apt-get -y $apt update --error-on=any && \
    apt-get -y $apt install --no-install-recommends \
      ca-certificates curl tar xz-utils make python3 \
      libgmp10 libmpfr6 libmpc3 libelf1t64 zlib1g libncurses6 libssl3t64 && \
    apt-get -y clean && rm -rf /var/lib/apt/lists/*

RUN curl -fsSL --retry 3 \
      "https://github.com/ps3dev/ps3dev/releases/download/${PS3DEV_NIGHTLY}/ps3dev-linux-X64.tar.gz" \
      -o /tmp/ps3dev.tar.gz && \
    echo "${PS3DEV_SHA256}  /tmp/ps3dev.tar.gz" | sha256sum -c - && \
    tar -xzf /tmp/ps3dev.tar.gz -C /usr/local && \
    rm /tmp/ps3dev.tar.gz && \
    echo "${PS3DEV_NIGHTLY}" > /usr/local/ps3dev/NIGHTLY_TAG && \
    powerpc64-ps3-elf-gcc --version | head -1 && \
    spu-gcc --version | head -1

WORKDIR /src
CMD ["bash"]
