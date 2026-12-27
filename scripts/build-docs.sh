#!/usr/bin/env bash
# Builds the documentation site at target/site/docs and the solver library's API
# reference at target/site/api. CI publishes both next to the browser app. Needs
# Python 3.11 or later.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

site=target/site
venv=target/docs-venv
# A target directory of its own, because target/doc may hold other crates' pages.
api_target=target/api-docs

rm -rf "$site" "$api_target/doc"

python3 -m venv "$venv"
"$venv/bin/pip" install --quiet --disable-pip-version-check -r scripts/docs-requirements.txt
"$venv/bin/zensical" build --clean --strict

RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps -p n_queens_problem --target-dir "$api_target"
cp -R "$api_target/doc" "$site/api"
# rustdoc puts each crate in a directory of its own and writes no page above it.
echo '<!doctype html><meta http-equiv="refresh" content="0; url=n_queens_problem/"><title>N-Queens library reference</title><a href="n_queens_problem/">N-Queens library reference</a>' \
    >"$site/api/index.html"

echo "Built $site/docs and $site/api"
