---
name: orpheus-statescript
description: >-
  Workflows and reference guide for working with the ORPHEUS Overwatch 1.74.0.0.104319
  Rust repository, specifically STU schemas (`types.txt`), large `game_graphs_174.json(.gz)`
  bundles, StateScript VM node dispatch, and `STUConfigVarExpression` bytecode evaluation
  or decompilation. Use when inspecting graph data, tracing StateScript node behavior,
  looking up STU class/field inheritance, or implementing/documenting StateScript systems.
---

# ORPHEUS StateScript & STU Workflow

This skill covers day-to-day exploration and development across ORPHEUS's STU and
StateScript crates (`rust/crates/stu`, `rust/crates/statescript`, `rust/crates/runtime`).
Always follow the repository rules in `AGENTS.md` (especially zero hardcoded graph IDs,
node coordinates, or hero/map GUIDs in production code).

## Key Locations

| Area | Path |
| --- | --- |
| STU schema (`types.txt`) | `rust/crates/stu/data/types.txt` |
| Graph bundle (large, ~40 MB) | `runtime-data/data/game_graphs_174.json.gz` |
| Graph loader & behavior declarations | `rust/crates/statescript/src/script_graph.rs` |
| State node classification | `rust/crates/statescript/src/script_init/vm/nodes/begin_state.rs` |
| State activation handlers | `rust/crates/statescript/src/script_init/vm/nodes/begin_activate.rs` |
| Action / Entry dispatch | `rust/crates/statescript/src/script_init/vm/nodes/mod.rs`, `actions.rs`, `arrays_entities.rs` |
| Retail catalog tables | `rust/crates/statescript/src/script_init/vm/retail_catalog.rs` |
| Shape predicates | `rust/crates/statescript/src/script_init/shapes/{mod,predicates}.rs` |
| Effect & state handlers | `rust/crates/statescript/src/script_init/vm/effects/*.rs` |
| Expression compiler & bytecode VM | `rust/crates/statescript/src/script_expr/{compiled,helpers}.rs`, `evaluator/*.rs` |
| Implemented nodes reference doc | `docs/STATESCRIPT_IMPLEMENTED_NODES.md` |
| StateScript architecture/dev docs | `docs/STATESCRIPT_DEVELOPMENT.md`, `docs/NATIVE_SERVER_ARCHITECTURE.md` |

Detailed format tables live in [references/data-formats.md](./references/data-formats.md).

## Workflows

### 1. Inspecting `game_graphs_174.json(.gz)` Safely

Never read the full ~40 MB JSON file into context. Run a small Python script to extract
only the target graph index, node `pos`, class, or field summary:

```powershell
@'
import gzip, json
with gzip.open("runtime-data/data/game_graphs_174.json.gz", "rt", encoding="utf-8") as f:
    data = json.load(f)
g = data["graphs"][11]
print("index:", g["index"], "nodes:", len(g["nodes"]))
for n in g["nodes"]:
    if n.get("pos") == 42:
        print(json.dumps(n, indent=2))
'@ | python -
```

If an uncompressed copy exists locally, open that directly to avoid repeated gzip decompression.

### 2. Querying STU Schema & Socket Directions

Use `rust/crates/stu/data/types.txt` (do not hardcode hash lists):

- Walk the `parent` chain on `class` entries to resolve inherited fields and type identity.
- Identify StateScript socket objects by having both `$` (STU class name) and a `links` array.
- Determine direction by inheritance:
  - derives from `STUStatescriptInputPlug` → **input**
  - derives from `STUStatescriptOutputPlug` → **output**
- Treat a parent name that is missing from the table (e.g., an unemitted root base) as "no in-table parent", matching `orpheus-stu`.

### 3. Tracing a StateScript Node Class

When asked what a `STU_XXXXXXXX` or `STUStatescript*` class does:

1. Check `docs/STATESCRIPT_IMPLEMENTED_NODES.md` first for a quick lookup.
2. For exact runtime semantics, inspect in dispatch order:
   - **States**: `begin_state.rs` (`classify_state_kind` → stages A/B/C/D → `classify_generic_player_state`) → `begin_activate.rs` → `vm/effects/*.rs`.
   - **Actions / Entries**: `vm/nodes/mod.rs` (`run_node` → `run_node_slow`) → `actions.rs` (`execute_generic_or_unsupported_action`) → `retail_catalog.rs`.
   - **Special routing**: `vm/eval_routing.rs` (e.g., join gates / active query inputs) and `vm/messaging.rs` (entry bindings).
3. Distinguish carefully between:
   - explicit semantic handler
   - `retail_catalog.rs` field-driven fallback (`FieldDrivenState` / `FieldDrivenAction`)
   - shape-guarded `Plain` / no-op continuation
   - non-strict tolerated unknown (never proof of implementation)

### 4. Working with `ConfigVar` & Expression Bytecode

- Entry points: `script_expr/compiled.rs` (flat bytecode compiler & `operand_count`), `script_expr/helpers.rs`, and `script_expr/evaluator/spatial_bytecode.rs`.
- Opcodes `0..=39`, `46..=58`, `60..=71` are handled. Opcodes `40..=45` and `59` are unhandled in the compiled path.
- Keep `operand_count` exact when writing decompilers or inspectors (`10` takes 2 operands; `1..=9`, `11..=14`, `19..=21` take 1 operand; all others take 0).

### 5. Search & Verification on Windows PowerShell

- `rg` may not be installed; use `Select-String` or short Python scripts.
- Do not chain commands with `&&` or `||` in Windows PowerShell 5.1; use `;`.
- After Rust changes, run the relevant checks:

```powershell
cargo test --locked --test code_quality_gates
cargo test --locked -p orpheus-statescript
```

- Separate headless test evidence from original-client acceptance in docs and reports.
