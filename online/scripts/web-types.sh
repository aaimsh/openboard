#!/usr/bin/env bash
# Writes the web app's TypeScript types from the Rust types they mirror (ts-rs), one file per type,
# into web/src/lib/types/: the records, snapshot, events and live frames (ob-shared), and the
# sign-in bodies and answers (ob-server). Never edit those files; change the Rust type and run this.
# CI runs it and fails when the result differs from what is committed.
#
# It also writes the cases the web app's tests check its ports of the shared rules against
# (crates/ob-shared/tests/web_spec.rs) into web/tests/spec/.
#
# ts-rs says it ignores two serde attributes: `alias` (only read when parsing) and `other` (the
# catch-all `Unknown` kinds, which the server never sends).
set -euo pipefail
cd "$(dirname "$0")/.."
out="$PWD/web/src/lib/types"
rm -rf "$out"
export TS_RS_EXPORT_DIR="$out" TS_RS_LARGE_INT=number
cargo test --locked -q -p ob-shared --features ts --lib export_bindings > /dev/null
cargo test --locked -q -p ob-server --features ts --lib export_bindings > /dev/null
echo "web/src/lib/types: $(find "$out" -name '*.ts' | wc -l) files"
spec="$PWD/web/tests/spec"
rm -rf "$spec"
OB_SPEC_DIR="$spec" cargo test --locked -q -p ob-shared --test web_spec > /dev/null
echo "web/tests/spec: $(find "$spec" -name '*.json' | wc -l) files"
