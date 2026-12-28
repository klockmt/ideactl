#!/bin/sh
# Runs every check. Nothing here changes the running system: no root, no profile
# switch, no network. Usage: ./check.sh
set -eu
cd "$(dirname "$0")"

bun install --frozen-lockfile --silent
bun x prettier --check --log-level warn .
bun x tsc
bun test

if command -v cc >/dev/null; then
    policy_test=$(mktemp)
    cc -Wall -Wextra -Werror -o "$policy_test" module/fan_policy_test.c
    "$policy_test"
    rm -f "$policy_test"
else
    echo "cc: not installed, the fan policy test was skipped"
fi

if command -v shellcheck >/dev/null; then
    git ls-files -co --exclude-standard | xargs grep -lE '^#!/bin/(ba)?sh' | xargs shellcheck
    shellcheck --shell=bash --exclude=SC2034,SC2154 packaging/PKGBUILD
else
    echo "shellcheck: not installed, skipped"
fi
