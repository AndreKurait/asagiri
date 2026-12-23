#!/bin/sh
# Run from the source tree to build. Dependency caches may be shared between
# revisions; workspace crates are always rebuilt, so a cache cannot select
# the wrong engine for the live tests or the performance comparison.
set -eu
if [ "$#" -ne 4 ]; then
  echo "usage: build-linux.sh BIN_DIR TARGET_DIR REGISTRY_DIR tests|build" >&2
  exit 2
fi
output=$1
target=$2
registry=$3
mode=$4
case "$mode" in tests|build) ;; *) exit 2 ;; esac
mkdir -p "$output" "$target" "$registry"
output=$(cd "$output" && pwd -P)
fixtures="${output}-fixtures"
cgroup_fixtures="${output}-cgroup-startup"
source_commit=$(git rev-parse HEAD)
target=$(cd "$target" && pwd -P)
registry=$(cd "$registry" && pwd -P)
free_kib=$(df -Pk "$target" | awk 'END { print $4 }')
if [ "$free_kib" -lt 3145728 ]; then
  echo "Build guard: fewer than 3 GiB free" >&2
  exit 1
fi
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
set -- docker run --rm --tmpfs /tmp
if [ "$mode" = tests ]; then
  mkdir -p "$fixtures" "$cgroup_fixtures"
  set -- "$@" --privileged -v "$fixtures:/fixtures" -v "$cgroup_fixtures:/cgroup-startup"
fi
# The quoted program expands its variables inside the build container.
# shellcheck disable=SC2016
"$@" -v "$PWD:/src:ro" -v "$output:/out" -v "$target:/t" \
  -v "$registry:/usr/local/cargo/registry" -w /src -e CARGO_TARGET_DIR=/t \
  -e CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=cc \
  -e "ASAGIRI_CGROUP_STARTUP_COMMIT=$source_commit" \
  -e CARGO_INCREMENTAL -e CARGO_PROFILE_DEV_DEBUG -e CARGO_PROFILE_TEST_DEBUG \
  "${ASAGIRI_CI_RUST_IMAGE:-rust:1.99.1-alpine}" sh -ec '
    # e2fsprogs(-extra): the asagiri-init root tests make, check and grow
    # ext4 images (mkfs.ext4, e2fsck, resize2fs). python3: the plugin
    # install test runs a mock plugin and the UI test a minifier with it.
    apk add --no-cache -q build-base e2fsprogs e2fsprogs-extra python3
    set -- "$1" crates/*-init/Cargo.toml
    [ "$#" -eq 2 ] && [ -f "$2" ]
    mode=$1
    engine=${2#crates/}; engine=${engine%/Cargo.toml}; engine=${engine%-init}
    # Every workspace crate is compiled afresh, so a shared target directory
    # never gives one checkout the build of a crate from another: the sources
    # of a second checkout can be older than the outputs of the first, and
    # Cargo then takes those outputs as current. Only registry dependencies
    # are reused. Each comparison baseline cleans the crates it has.
    clean_workspace() {
      set --
      for manifest in crates/*/Cargo.toml; do
        name=$(sed -n "s/^name = \"\(.*\)\"\$/\1/p" "$manifest" | head -n 1)
        [ -n "$name" ]
        if grep -qx "name = \"$name\"" Cargo.lock; then
          set -- "$@" -p "$name"
        fi
      done
      [ "$#" -gt 0 ]
      cargo clean --locked "$@"
      cargo clean --locked --release "$@"
    }
    clean_workspace
    if [ "$mode" = tests ]; then
      export ASAGIRI_REQUIRE_SHARED_ROOT_TEST=1
      export ASAGIRI_REQUIRE_MOUNTED_FILE_VIEW_TEST=1
      export ASAGIRI_REQUIRE_MANY_LAYER_TEST=1
      export ASAGIRI_REQUIRE_VOLUME_OWNER_TEST=1
      export ASAGIRI_REQUIRE_CGROUP_KILL_TEST=1
      cargo test --locked -p "$engine" -p "$engine-init" -p "$engine-proto" -p "$engine-image" -p "$engine-vmm"
      # This standalone test needs to be PID 1 in a fresh cgroup namespace,
      # so Cargo compiles it and the separate runtime step executes it.
      cgroup_test=
      for candidate in /t/debug/deps/cgroup_startup-*; do
        if [ -f "$candidate" ] && [ -x "$candidate" ]; then
          [ -z "$cgroup_test" ]
          cgroup_test=$candidate
        fi
      done
      [ -n "$cgroup_test" ]
      cp "$cgroup_test" /cgroup-startup/cgroup-startup
      (cd /cgroup-startup && sha256sum cgroup-startup > SHA256SUMS)
      sha256sum Cargo.toml Cargo.lock "crates/$engine-init/Cargo.toml" \
        "crates/$engine-init/src/main.rs" "crates/$engine-init/src/layer_tar.rs" \
        crates/"$engine-init"/src/linux/*.rs "crates/$engine-init/tests/cgroup-startup.rs" \
        "crates/$engine-proto/Cargo.toml" crates/"$engine-proto"/src/*.rs > /cgroup-startup/SOURCES.sha256
      rustc --version > /cgroup-startup/RUSTC_VERSION
      rustc --edition=2024 -C opt-level=1 -C panic=abort tests/wsl-daemon-fixture.rs -o /fixtures/asagiri-daemon-fixture
      # Desktop migration is a separate module: Linux asagiri image import
      # forwards to the Docker rootfs importer. Compile the migration module as a
      # test-only entrypoint without changing the installed Linux command.
      cargo build --locked -p "$engine" --example import-fixture
      cp /t/debug/examples/import-fixture /fixtures/asagiri-import-fixture
      sha256sum "crates/$engine/examples/import-fixture.rs" \
        "crates/$engine/src/import.rs" "crates/$engine/src/client.rs" \
        "crates/$engine/src/client/health.rs" "crates/$engine/src/client/health_response.rs" \
        "crates/$engine/src/flavor.rs" "crates/$engine/src/diag/ops.rs" > /fixtures/IMPORT_SOURCES_SHA256SUMS
      (cd /fixtures && sha256sum asagiri-daemon-fixture asagiri-import-fixture > SHA256SUMS)
    fi
    cargo build --release --locked -p "$engine" -p "$engine-init"
    cp "/t/release/$engine" "/t/release/$engine-init" /out/
    clean_workspace
    cd /out
    sha256sum "$engine" "$engine-init" > SHA256SUMS
  ' asagiri-ci "$mode"
test "$(git rev-parse HEAD)" = "$source_commit"
printf '%s\n' "$source_commit" > "$output/SOURCE_COMMIT"
if [ "$mode" = tests ]; then
  printf '%s\n' "$source_commit" > "$fixtures/SOURCE_COMMIT"
  printf '%s\n' "$source_commit" > "$cgroup_fixtures/SOURCE_COMMIT"
fi
# The cache action runs as the runner user, while the compiler runs as root.
if [ "$(uname -s)" = Linux ]; then
  sudo chown -R "$(id -u):$(id -g)" "$target" "$registry"
fi
