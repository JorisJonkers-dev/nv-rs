#!/usr/bin/env bash
# Fork-only (JorisJonkers-dev/nv-rs). The measure step of fork-coverage.yml: line coverage of one or more components,
# one after the other in one job, each into its own folder `out/<component>/` (lcov.info, and on a pull request
# base.info and baseline.txt), which the workflow uploads as the artifact `cov-<component>` (docs/fork/COVERAGE.md).
#
#   PARTS         JSON list of {"component": NAME, "args": "the cargo test arguments"} (coverage_report.py plan)
#   IGNORE        the --ignore-filename-regex of cargo llvm-cov
#   EVENT         the workflow event; the base is looked up only for `pull_request`
#   BASE, PR_HEAD the pull request's base and head commit; REPO owner/name; GH_TOKEN for gh
#   MEASURE_BASE  not empty (the label ci:coverage-base): measure the merge base where no nightly lcov applies
#
# The base of a component is the merge base of the pull request: the lcov of the nightly (or manual) run that
# measured exactly that commit; else the lcov of the newest nightly on an ancestor when no commit between it and the
# merge base reaches the component (coverage_report.py carry: components.py's selection, as the build skips such a
# component); else nothing: the component's delta is left out. MEASURE_BASE measures the merge base in that case, and
# with no nightly run at all the merge base is measured too (the gate then only informs). A base that exists and
# cannot be fetched (the run list, the selection or a download failed) is "base failed:" with the reason: it is never
# reported as a change of the component.
#
# One component that fails (its tests or its base) does not stop the others; the script then ends with exit 1.
set -euo pipefail

: "${PARTS:?}" "${IGNORE:?}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# The tests replace the report script with a stub.
report_py="${COVERAGE_REPORT_PY:-$here/coverage_report.py}"
root="$PWD"
summary="${GITHUB_STEP_SUMMARY:-/dev/null}"
event="${EVENT:-}"
failures=0
mb="" last_run="" last_sha="" list_failed="" runs_read=""

# measure COMPONENT ARGS DIR: the whole output goes to a file: the tail alone left a crashed test binary unnamed
# (nv-rs#1030). When the run fails, the lines that name the failing tests, panics and signals are printed from it.
measure() {
  local comp="$1" args="$2" dir="$3" status=0 log
  log="$(mktemp "${TMPDIR:-/tmp}/cov-test.XXXXXX")"
  # shellcheck disable=SC2086 # the arguments are a word list
  cargo llvm-cov --locked --no-fail-fast --lcov --output-path "$dir/lcov.info" --ignore-filename-regex "$IGNORE" $args >"$log" 2>&1 || status=$?
  tail -n 40 "$log"
  if [ "$status" -ne 0 ]; then
    echo "failing tests of $comp (cargo llvm-cov exit $status):"
    grep -nE '^failures:|^---- |FAILED|panicked at|SIG[A-Z]+|signal:|error: test failed|Running ' "$log" | tail -n 200 || true
    echo "::error title=Coverage of $comp::cargo llvm-cov ended with exit $status"
    return 1
  fi
  cargo llvm-cov report --summary-only --ignore-filename-regex "$IGNORE" | tail -n 3 || true
}

# The nightly runs, read once for all components.
read_runs() {
  [ -z "$runs_read" ] || return 0
  runs_read=1
  mb="$(git merge-base "$BASE" "$PR_HEAD" || echo "$BASE")"
  if ! gh run list -R "$REPO" --workflow fork-coverage.yml --branch fork --status success --limit 100 \
    --json databaseId,headSha,event,conclusion >"$root/runs.json"; then
    echo '[]' >"$root/runs.json"
    list_failed="the list of the nightly runs could not be read"
  fi
  read -r last_run last_sha < <(jq -r '[.[] | select(.event != "pull_request")][0] | "\(.databaseId // "") \(.headSha // "")"' "$root/runs.json") || true
}

# fetch RUN COMPONENT DIR: that run's lcov of the component as DIR/base.info.
fetch() {
  rm -rf "$root/baseline"
  gh run download "$1" -R "$REPO" -n "cov-$2" -D "$root/baseline" || return 1
  [ -f "$root/baseline/lcov.info" ] || return 1
  cp "$root/baseline/lcov.info" "$3/base.info"
}

base_checkout() {
  [ -d "$root/../base" ] || git worktree add --detach "$root/../base" "$mb"
}

# baseline COMPONENT ARGS DIR: writes DIR/baseline.txt and, when a base applies, DIR/base.info.
baseline() {
  local comp="$1" args="$2" dir="$3" failed exact verdict kind="none" run="" sha=""
  read_runs
  failed="$list_failed"
  exact="$(python3 -I "$report_py" pick-run --runs "$root/runs.json" --merge-base "$mb")" || exact=""
  if [ -n "$exact" ]; then
    if fetch "$exact" "$comp" "$dir"; then
      echo "the last nightly run, run $exact, on the merge base ${mb:0:10}" >"$dir/baseline.txt"
      return 0
    fi
    failed="the download of cov-$comp from the nightly run $exact on the merge base ${mb:0:10} failed"
  fi
  if [ -n "$last_run" ]; then
    # This commit's script, run in the merge base's checkout so the selection is the merge base's own (its
    # components.py, component map and crate graph).
    if ! base_checkout; then
      kind="error"
      failed="${failed:-the checkout of the merge base ${mb:0:10} failed}"
    elif verdict="$(cd "$root/../base" && python3 -I "$report_py" carry --runs "$root/runs.json" --merge-base "$mb" --component "$comp")"; then
      read -r kind run sha <<<"$verdict" || true
    else
      kind="error"
      failed="${failed:-the selection of what changed since the last nightly failed (coverage_report.py carry)}"
    fi
  fi
  if [ "$kind" = carried ]; then
    if fetch "$run" "$comp" "$dir"; then
      echo "the nightly run $run on ${sha:0:10}, $comp unchanged up to the merge base ${mb:0:10}" >"$dir/baseline.txt"
      return 0
    fi
    failed="the download of cov-$comp from the nightly run $run on ${sha:0:10} failed"
  fi
  if [ -n "${MEASURE_BASE:-}" ] || { [ -z "$last_run" ] && [ -z "$failed" ]; }; then
    echo "measuring the merge base ${mb:0:10}"
    if ! base_checkout; then
      echo "base failed: the checkout of the merge base ${mb:0:10} failed" >"$dir/baseline.txt"
      echo "::error title=Coverage base of $comp::the checkout of the merge base ${mb:0:10} failed"
      return 1
    fi
    # shellcheck disable=SC2086 # the arguments are a word list
    (cd "$root/../base" && cargo llvm-cov --locked --no-fail-fast --lcov --output-path "$root/$dir/base.info" --ignore-filename-regex "$IGNORE" $args 2>&1 | tail -n 5) || true
    if [ -z "$last_run" ]; then
      echo "the base commit ${mb:0:10}, measured in this run" >"$dir/baseline.txt"
    else
      echo "the merge base ${mb:0:10}, measured in this run (the last nightly, run $last_run, was on $last_sha)" >"$dir/baseline.txt"
    fi
  elif [ -n "$failed" ]; then
    echo "base failed: $failed" >"$dir/baseline.txt"
    echo "::error title=Coverage base of $comp::$failed"
    return 1
  elif [ "$kind" = changed ]; then
    echo "not measured: $comp changed between the last nightly (run $run on ${sha:0:10}) and the merge base ${mb:0:10}; the label ci:coverage-base measures it" >"$dir/baseline.txt"
  else
    echo "not measured: no nightly run on an ancestor of the merge base ${mb:0:10} (the last nightly, run $last_run, is on ${last_sha:0:10}); the label ci:coverage-base measures it" >"$dir/baseline.txt"
  fi
}

count="$(jq 'length' <<<"$PARTS")"
{ echo "| Component | Measure (s) | Base (s) | Base |"; echo "| --- | ---: | ---: | --- |"; } >>"$summary"
for ((i = 0; i < count; i++)); do
  comp="$(jq -r ".[$i].component" <<<"$PARTS")"
  args="$(jq -r ".[$i].args" <<<"$PARTS")"
  dir="out/$comp"
  mkdir -p "$dir"
  echo "=== coverage of $comp: cargo llvm-cov $args"
  start=$SECONDS
  measure "$comp" "$args" "$dir" || failures=$((failures + 1))
  took=$((SECONDS - start))
  note="" base_took=0
  if [ "$event" = pull_request ]; then
    start=$SECONDS
    baseline "$comp" "$args" "$dir" || failures=$((failures + 1))
    base_took=$((SECONDS - start))
    note="$(cat "$dir/baseline.txt" 2>/dev/null || echo "no base recorded")"
    echo "base of $comp: $note"
  fi
  echo "| $comp | $took | $base_took | $note |" >>"$summary"
done
if [ "$failures" -ne 0 ]; then
  echo "$failures step(s) failed; the report names what was not measured"
  exit 1
fi
