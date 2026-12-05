# r0-measure — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

The crate is a single binary: `src/main.rs` is the binary root (`crate` for the
binary) and declares every other module. The source of truth for the module
rules is [`hard-requirements.md` §2](../../../docs/development/hard-requirements.md).

## Modules

| File | Module | Purpose |
|---|---|---|
| `src/alloc.rs` | `crate::alloc` | Tracking global allocator: exact, repeatable heap numbers for the render-memory measurements. |
| `src/inventory.rs` | `crate::inventory` | Asset inventory and the HD volume at render scale ×2/×4. |
| `src/main.rs` | `crate` | `r0-measure` — the R0 HD-remaster measurements CLI (memory, inventory, transcode). |
| `src/transcode.rs` | `crate::transcode` | KTX2 → RGBA8 transcoder benchmark (R0, item 3). |
| `src/vram.rs` | `crate::vram` | Render memory of the current 640×480 mode (R0, item 1). |

## Tests

None: the crate is a measurement binary, it has no unit-test modules in `src/`
and no `tests/` directory.
