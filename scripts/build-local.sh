#!/usr/bin/env bash
# Local build & verification script for Waystones NCLR ABI 1 WASM (.hmod).
#
# Usage:
#   # Option A: Build against a local clone of NativeCraftLauncherRust/NCLR
#   NCLR_DIR=/path/to/NCLR bash scripts/build-local.sh
#
#   # Option B: Build against an unpacked NCLR ABI 1 SDK directory
#   NCLR_SDK_DIR=/path/to/nclr-sdk bash scripts/build-local.sh
set -euo pipefail

MOD_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TOOLCHAIN="${RUST_TOOLCHAIN:-1.99.1}"

python3 "${MOD_ROOT}/scripts/validate_resources.py" "${MOD_ROOT}"

export RUSTUP_TOOLCHAIN="${TOOLCHAIN}"
echo "Using toolchain: $(rustc -vV | head -n 1)"

if [ -n "${NCLR_DIR:-}" ]; then
    NCLR_DIR="$(cd "${NCLR_DIR}" && pwd)"
    HORIZON_DIR="${HORIZON_DIR:-${NCLR_DIR}/.local/horizon-build}"
    TARGET_DIR="${NCLR_TARGET_DIR:-${HORIZON_DIR}/target}"

    if [ ! -d "${HORIZON_DIR}/crates/horizon-mod-api" ]; then
        echo "Preparing Horizon engine tree at ${HORIZON_DIR}..."
        (cd "${NCLR_DIR}" && HORIZON_DIR="${HORIZON_DIR}" bash scripts/prepare-horizon.sh)
    fi

    TOOL="${TARGET_DIR}/fast/cargo-horizon-mod"
    VERIFIER="${TARGET_DIR}/fast/nclr-wasm-verify"
    if [ ! -x "${TOOL}" ] || [ ! -x "${VERIFIER}" ]; then
        echo "Building cargo-horizon-mod and nclr-wasm-verify..."
        cargo +"${TOOLCHAIN}" build \
            --manifest-path "${HORIZON_DIR}/Cargo.toml" \
            --target-dir "${TARGET_DIR}" \
            --profile fast \
            -p cargo-horizon-mod \
            -p horizon-mod-wasm --features release-verifier --bin nclr-wasm-verify
    fi

    STAGE="$(mktemp -d "${TMPDIR:-/tmp}/waystones-stage.XXXXXX")"
    trap 'rm -rf "${STAGE}"' EXIT
    rsync -a --exclude .git --exclude .github --exclude target --exclude dist --exclude scripts --exclude '*.hmod' "${MOD_ROOT}/" "${STAGE}/"

    python3 - "${STAGE}/Cargo.toml" "${HORIZON_DIR}/crates/horizon-mod-api" <<'PY'
import re, sys
from pathlib import Path
p = Path(sys.argv[1])
api = sys.argv[2]
p.write_text(re.sub(r'horizon-mod-api\s*=\s*\{[^}]+\}', f'horizon-mod-api = {{ path = "{api}" }}', p.read_text(), count=1))
PY

    (cd "${STAGE}" && unset CARGO_TARGET_DIR && "${TOOL}" horizon-mod build --wasm)
    mkdir -p "${MOD_ROOT}/dist"
    cp "${STAGE}/target/horizon-mod/waystones.hmod" "${MOD_ROOT}/dist/waystones.hmod"

    echo "Verifying against ${NCLR_DIR}/ios/wasm-std..."
    "${VERIFIER}" "${NCLR_DIR}/ios/wasm-std" --load-only "${MOD_ROOT}/dist/waystones.hmod"
    echo "SUCCESS: ${MOD_ROOT}/dist/waystones.hmod"
elif [ -n "${NCLR_SDK_DIR:-}" ]; then
    SDK="$(cd "${NCLR_SDK_DIR}" && pwd)"
    TOOL="${SDK}/sdk-tree/target/fast/cargo-horizon-mod"
    if [ ! -x "${TOOL}" ]; then
        cargo +"${TOOLCHAIN}" build --manifest-path "${SDK}/sdk-tree/Cargo.toml" -p cargo-horizon-mod --profile fast --locked
    fi

    STAGE="$(mktemp -d "${TMPDIR:-/tmp}/waystones-stage.XXXXXX")"
    trap 'rm -rf "${STAGE}"' EXIT
    rsync -a --exclude .git --exclude .github --exclude target --exclude dist --exclude scripts --exclude '*.hmod' "${MOD_ROOT}/" "${STAGE}/"

    python3 - "${STAGE}/Cargo.toml" "${SDK}/sdk-tree/crates/horizon-mod-api" <<'PY'
import re, sys
from pathlib import Path
p = Path(sys.argv[1])
api = sys.argv[2]
p.write_text(re.sub(r'horizon-mod-api\s*=\s*\{[^}]+\}', f'horizon-mod-api = {{ path = "{api}" }}', p.read_text(), count=1))
PY

    (cd "${STAGE}" && unset CARGO_TARGET_DIR && "${TOOL}" build --wasm)
    mkdir -p "${MOD_ROOT}/dist"
    cp "${STAGE}/target/horizon-mod/waystones.hmod" "${MOD_ROOT}/dist/waystones.hmod"

    if [ -f "${SDK}/tools/verify_mod.py" ]; then
        python3 "${SDK}/tools/verify_mod.py" "${MOD_ROOT}/dist/waystones.hmod" --lock "${SDK}/sdk-lock.json" --std-dir "${SDK}/std"
    fi
    echo "SUCCESS: ${MOD_ROOT}/dist/waystones.hmod"
else
    echo "Please set either NCLR_DIR=/path/to/NCLR or NCLR_SDK_DIR=/path/to/nclr-sdk" >&2
    exit 1
fi
