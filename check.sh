#!/bin/sh
# Runs every check. Nothing here changes the running system: no root, no profile
# switch, no network. Usage: ./check.sh
set -eu
cd "$(dirname "$0")"

scripts/fetch-opentui
cargo fmt --check
cargo clippy --quiet --locked --all-targets -- --deny warnings
cargo test --quiet --locked

if command -v cc >/dev/null; then
    module_test=$(mktemp)
    for source in module/*_test.c; do
        cc -Wall -Wextra -Werror -o "$module_test" "$source"
        "$module_test"
    done
    rm -f "$module_test"
else
    echo "cc: not installed, the tests of the kernel module were skipped"
fi

if command -v shellcheck >/dev/null; then
    git ls-files -co --exclude-standard | xargs grep -lE '^#!/bin/(ba)?sh' | xargs shellcheck
    shellcheck --shell=bash --exclude=SC2034,SC2154 packaging/PKGBUILD
else
    echo "shellcheck: not installed, skipped"
fi
