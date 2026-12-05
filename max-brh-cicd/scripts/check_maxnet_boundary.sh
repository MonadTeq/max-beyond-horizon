#!/usr/bin/env bash
# CI lock for Phase 5.3 (part A): the max_net → max_core dependency is a deliberate
# read-only projection of the simulation into the wire (owner decision, option 2).
#
# It verifies that `max-brh/crates/max_net/src` has no `max_core::` accesses
# outside the allowlist:
#
#   * five projections: `UnitState::from_unit`, `state_sync_for`,
#     `state_sync_tail`, `crc_barrier_for`, `complex_summary_for`;
#   * data imports: `use max_core::unit::UnitInfo`,
#     `use max_core::team::TeamUnits`;
#   * the known cluster of `max_net` src tests (PLAN.md §8, grandfathered):
#     `src/session_tests.rs` and `src/wire/state_tests.rs` are test modules
#     (`#[cfg(test)] #[path = ...] mod tests;`) that build a real `GameUniverse`
#     to exercise the projections. Only their documented fixture calls are
#     allowed (`GameUniverse::default`, `TeamUnits::with_clan` and the matching
#     imports). They are migrated `src/` -> `tests/` "on touch"; a NEW test file
#     or any other `max_core::` access in them is still red.
#
# Note: the facade transport DTOs `NetworkCommand`/`RemoteCommand` are **not**
# allowlisted here, because they live in the lower layer (`max_types::universe`)
# and `wire/network.rs` imports them from there — `max_net` needs no
# `max_core::universe` at all.
#
# Everything else (especially `max_core::events::apply_*`, `GameState` mutations)
# voids the decision: see `max-brh-docs/development/PLAN-refactor.md` Phase 5.3 and
# `architect-rules.md`.
#
# How the file is read:
#   * comment lines (`//`, `///`, `//!`) are skipped — they are not calls;
#   * the contents of `#[cfg(test)] mod tests { ... }` (the file tail) are skipped:
#     tests do not ship in the production path;
#   * the current function is tracked, so multi-line signatures
#     (`pub fn state_sync_for(\n    state: &max_core::game::GameState, ...)`)
#     belong to their own function rather than to the previous one.
#
# Run: bash max-brh-cicd/scripts/check_maxnet_boundary.sh
# Exit code: 0 — the boundary holds, 1 — forbidden accesses found.
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
SRC="$ROOT/max-brh/crates/max_net/src"

if [ ! -d "$SRC" ]; then
    echo "check_maxnet_boundary: нет каталога $SRC" >&2
    exit 2
fi

# awk scanner: prints violations and exits 1 if there are any.
# The second argument is 1 for the known test cluster (PLAN.md §8), where the
# documented GameUniverse/TeamUnits fixtures are allowed.
scan() {
    awk -v known="$2" '
        BEGIN {
            split("from_unit state_sync_for state_sync_tail crc_barrier_for complex_summary_for", names, " ")
            for (i in names) {
                allowed[names[i]] = 1
            }
            in_test = 0
            current = ""
            bad = 0
        }
        {
            line = $0

            # Tests in the file tail are not part of the max_net production path.
            if (in_test) {
                next
            }
            if (line ~ /^[ \t]*#\[cfg\(test\)\]/) {
                in_test = 1
                next
            }

            # Comments (including doc comments) are not calls.
            if (line ~ /^[ \t]*\/\//) {
                next
            }

            # End of a function/impl: drop the context at indentation 0..4.
            if (line ~ /^[ ]{0,4}\}[ ]*$/) {
                current = ""
            }

            # Start of a function: `fn name(` with any qualifiers.
            if (match(line, /(^|[ \t])(pub([ \t]*\([^)]*\))?[ \t]+)?(const[ \t]+)?(async[ \t]+)?(unsafe[ \t]+)?fn[ \t]+[A-Za-z0-9_]+/)) {
                name = line
                sub(/.*fn[ \t]+/, "", name)
                sub(/[^A-Za-z0-9_].*/, "", name)
                current = name
            }

            if (line !~ /max_core::/) {
                next
            }

            # Allowed imports of simulation data.
            if (line ~ /^[ \t]*(pub[ \t]+)?use[ \t]+max_core::(unit::UnitInfo|team::TeamUnits)([;{ \t]|$)/) {
                next
            }

            # Known test cluster (PLAN.md §8): only the documented fixtures.
            if (known && line ~ /max_core::universe::GameUniverse::default\(\)/) {
                next
            }
            if (known && line ~ /^[ \t]*use[ \t]+max_core::universe::GameUniverse;/) {
                next
            }
            if (known && line ~ /max_core::team::TeamUnits::with_clan\(/) {
                next
            }
            if (known && line ~ /^[ \t]*use[ \t]+max_core::team::TeamUnits;/) {
                next
            }

            # Allowed five read-only projections.
            if (current in allowed) {
                next
            }

            printf "%s:%d: %s\n", FILENAME, FNR, line
            bad++
        }
        END {
            exit (bad > 0)
        }
    ' "$1"
}

status=0
checked=0

# Known cluster of `max_net` src tests (PLAN.md §8, grandfathered): test modules
# that build a real `GameUniverse`. Migrated `src/` -> `tests/` "on touch"; the
# list may only shrink, a new test file is not allowlisted.
KNOWN_TESTS=(
    "max-brh/crates/max_net/src/session_tests.rs"
    "max-brh/crates/max_net/src/wire/state_tests.rs"
)

is_known_test() {
    local rel="${1#"$ROOT"/}"
    local item
    for item in "${KNOWN_TESTS[@]}"; do
        if [ "$rel" = "$item" ]; then
            return 0
        fi
    done
    return 1
}

while IFS= read -r file; do
    checked=$((checked + 1))
    known=0
    if is_known_test "$file"; then
        known=1
    fi
    if ! scan "$file" "$known"; then
        status=1
    fi
done < <(find "$SRC" -type f -name '*.rs' | sort)

if [ "$status" -ne 0 ]; then
    cat >&2 <<'EOF'

check_maxnet_boundary: НАРУШЕНИЕ границы max_net → max_core.

Зависимость max_net → max_core разрешена только как read-only проекция
симуляции в провод (решение владельца, вариант 2, Ф5.3):

  UnitState::from_unit, state_sync_for, state_sync_tail,
  crc_barrier_for, complex_summary_for
  + use max_core::unit::UnitInfo / max_core::team::TeamUnits.

Новые вызовы max_core, вызовы apply_* и мутации GameState из max_net
запрещены без пересмотра решения
(max-brh-docs/development/PLAN-refactor.md Ф5.3, architect-rules.md).
EOF
    exit 1
fi

printf 'check_maxnet_boundary: OK — %d файлов max_net/src, граница соблюдена.\n' "$checked"
