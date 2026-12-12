trap 'echo saiu' EXIT
set -e; f() { false; echo nao-devia; }; if f; then echo if-ok; fi; echo depois-if
( set -e; false; echo nao ) ; echo "subshell rc=$?"
set +e; set -u; ( echo "${NADA}" ) 2>/dev/null; echo "nounset rc=$?"
set -o pipefail 2>/dev/null && { false | true; echo "pipefail rc=$?"; }
