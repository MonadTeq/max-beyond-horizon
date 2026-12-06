#!/usr/bin/env bash
# Render the JUnit XML of a nextest run into a self-contained HTML report.
#
# Ar5 (docs/qa/test-infrastructure-design.md §7.2/D8): a thin wrapper in the
# nightly.sh style around the stdlib-only converter junit_to_html.py. It takes
# one or more JUnit XML files (or directories of them) plus an output directory,
# writes index.html there, and copies the raw XML under raw/ so the report
# directory (the CI artifact) is self-contained.
#
# Usage:
#   bash cicd/scripts/test-report.sh game-client/target/nextest/report \
#       game-client/target/nextest/junit-default.xml ...        # CI (dir first)
#   bash cicd/scripts/test-report.sh target/nextest/report/junit-report.xml
#                                                               # local (file)
#
# Exit code: 0 = report written (also for an empty input set), 2 = usage error.
set -euo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

python="${PYTHON:-}"
if [[ -z "$python" ]]; then
  if command -v python3 >/dev/null 2>&1; then
    python="python3"
  elif command -v python >/dev/null 2>&1; then
    python="python"
  else
    echo "test-report: python3 or python is required" >&2
    exit 2
  fi
fi

exec "$python" "$script_dir/junit_to_html.py" "$@"
