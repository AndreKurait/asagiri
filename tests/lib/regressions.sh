# shellcheck shell=sh
# Which bug a check guards, from a tab-separated table (check name, bug,
# what broke) named by ASAGIRI_REGRESSIONS; Asagiri keeps no table of its
# own, so by default this prints nothing. Sourced by the suites; their t and
# code helpers call asagiri_guard NAME on a failure, which prints, for a
# listed check, a line such as
#
#     guards: Kiri-621  a container start hung for ever when it ran beside docker system df
#
# and nothing for any other check.

ASAGIRI_REGRESSIONS=${ASAGIRI_REGRESSIONS:-}

asagiri_guard() {
  [ -n "$ASAGIRI_REGRESSIONS" ] && [ -r "$ASAGIRI_REGRESSIONS" ] || return 0
  awk -F '\t' -v n="$1" '$1 == n { printf "    guards: %s  %s\n", $2, $3 }' "$ASAGIRI_REGRESSIONS"
}
