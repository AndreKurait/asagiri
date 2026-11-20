# shellcheck shell=sh
# Which bug a check guards, from tests/regressions.tsv. Sourced by the
# suites; their t and code helpers call asagiri_guard NAME on a failure, which
# prints, for a listed check, a line such as
#
#     guards: #621  a container start hung for ever when it ran beside docker system df
#
# and nothing for any other check.

ASAGIRI_REGRESSIONS=${ASAGIRI_REGRESSIONS:-$(cd "$(dirname "$0")" && pwd)/regressions.tsv}

asagiri_guard() {
  [ -r "$ASAGIRI_REGRESSIONS" ] || return 0
  awk -F '\t' -v n="$1" '$1 == n { printf "    guards: %s  %s\n", $2, $3 }' "$ASAGIRI_REGRESSIONS"
}
