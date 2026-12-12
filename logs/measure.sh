#!/usr/bin/env bash
# nv-rs#1242: time one representative test-binary build (warm build, then three
# touch-rebuilds) under CI-like env. usage: measure.sh <name> [VAR=value ...]
set -u
wt=/home/omnigent/Projects/JorisJonkers-dev/nv-rs-worktrees/ci-1242-build-speed-2
ca=/nix/store/d56p3jpksslx6pqypzl53xidcxxrz2kc-nss-cacert-3.131.1/etc/ssl/certs/ca-bundle.crt
export CARGO_HTTP_CAINFO=$ca GIT_SSL_CAINFO=$ca SSL_CERT_FILE=$ca
# CI parity: fork-build.yml root env. CARGO_PROFILE_TEST_DEBUG=0 too, because the
# host injects line-tables-only and CI reaches 0 through dev -> test inheritance.
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
name=$1; shift
export CARGO_TARGET_DIR=$wt/target-$name
cd "$wt/repo" || exit 1
mkdir -p "$wt/logs"
TIMEFORMAT='%3R'
one() { # label [VAR=value ...]
  label=$1; shift
  { time env "$@" cargo test --locked -p engine --test typed_fade --no-run >"$wt/logs/$name-$label.log" 2>&1; } 2>"$wt/logs/$name-$label.time"
  rc=$?
  echo "$name $label rc=$rc $(cat "$wt/logs/$name-$label.time") s"
}
one warm
for i in 1 2 3; do
  touch crates/engine/tests/typed_fade.rs crates/engine-typed/src/lib.rs
  one "r$i"
done
du -sh "$CARGO_TARGET_DIR" | sed "s/^/$name target-dir: /"
