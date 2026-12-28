# ORPHEUS STU & StateScript Data Formats

Quick reference for `rust/crates/stu/data/types.txt`, `game_graphs_174.json(.gz)`, and
`STUConfigVarExpression` bytecode (build `1.74.0.0.104319`).

## 1. `types.txt` Format

- `class <hex_hash> <name> <parent_or_-> <size>`
- `field <hex_hash> <name> <kind> <reader> <offset> [default]`
- `enum <name> <underlying>` followed by `member <value> <member_name>`
- `reader` values: `-`, `embed`, `inline`.
- `default` prefixes: `s:` (string), `v:x,y,z` (vector), or decimal literal.
- `types.txt` is global STU schema (~5,255 classes, ~14,194 fields, ~512 enums), not exclusively StateScript.

## 2. `game_graphs_174.json(.gz)` Shape

Top-level keys (15): `version`, `graphs`, `bodies`, `entities`, `persistent_projectiles`,
`roots`, `missing`, `mode_scripts`, `mode_variables`, `mode_rulesets`,
`asset_categories`, `asset_textures`, `junkenstein`, `status_graph_dependencies`,
`projectile_graph_dependencies`.

Each `graphs[i]` entry contains:

- `index`: game graph ID (low 48 bits of `0x0580...` asset GUID)
- `header`, `fields`, `items`, `containers`, `nodes`, `unknown_nodes`, `states`, `entries`, `remote`, `sync_vars`

Each `nodes[j]` entry contains:

- `pos`, `class`, `uid`, `rid`, `remote`, `state`, `client_only`, `server_only`, `fields`

Common `fields` encodings:

| Pattern | Meaning |
| --- | --- |
| `"$": "<STUClass>"` | STU class name of the serialized object |
| `"0x..."` | Asset / identifier GUID string |
| `{"node": pos}` / `{"item": pos}` | Graph-local node/item reference |
| `{"$": "<PlugClass>", "links": [[targetPos, targetField], ...]}` | Socket with outgoing links |
| `{"$": "teVec3", "X": ..., "Y": ..., "Z": ...}` | Vector value (`teVec2`, `teVec3A`, `teVec4`, `teQuat`, `teColorRGB(A)`) |
| `{"$": "teUUID", "Value": "..."}` | UUID |
| `{"$": "map"}` | Map marker |

Key header flags on nodes:

- `m_2BBEEAB8` truthy → state node (`Node::is_state()`)
- `m_ADEB6E05` truthy → action node (`Node::is_action()`)
- `m_0B1AA8CA.item` → owning container / group item index

## 3. Common `ConfigVar` Wrappers

- `STUConfigVarBool`, `STUConfigVarInt`, `STUConfigVarFloat`: literal values in `m_value`
- `STUConfigVarDynamic`: variable reference (`m_identifier`, `m_60DB8F99` = entity scope when truthy)
- `STU_919FD47C`, `STUConfigVarExpression`, `STUConfigVarExpressionData`: bytecode expression
- `STU_B5A0CAF0`: owner entity (`owner()`)
- `STU_3832D36C`: ruleset query (`ruleset(m_value)`)
- `STU_3ACE35FB`: stack allowance check (`stackAllows(m_E50CF556)`)
- `STU_58AA0A3B`: non-null predicate (`(m_value != null)`)
- `STU_06610EBC`: config var list (`m_configVars`)

## 4. Expression Bytecode Opcodes

Operand counts:

- **2 operands**: `10` (`LoadParentVar(depth, dynIndex)`)
- **1 operand**: `1..=9`, `11..=14`, `19..=21`
- **0 operands**: all others

Supported opcode ranges (`script_expr/compiled.rs`):

| Opcode(s) | Meaning |
| --- | --- |
| `0` | Halt |
| `1` | Jump |
| `2`, `3` | Short-circuit `&&` / `\|\|` |
| `4`, `5` | Branch pop if falsy / truthy |
| `6` | Push float (from `m_D99EF254`) |
| `7` | Push identifier (from `m_dynamicVars`) |
| `8`, `9` | Load variable |
| `10` | Load parent variable `(depth, dynIndex)` |
| `11`, `12` | Load dynamic parent variable (Instance / Entity) |
| `13` | Load parameter |
| `14` | Eval nested `m_configVars[arg]` |
| `15`, `16` | Entity member |
| `17` | Index |
| `18` | Length |
| `19`, `20` | MakeMap / MakeArray (`count`) |
| `21` | ParentEntity (`depth`) |
| `22` | ConcatArray |
| `23..=28` | Arithmetic |
| `29`, `30` | Negate / Not |
| `31`, `32` | Load dynamic variable (Instance / Entity) |
| `33..=36` | Compare (`<=`, `<`, `>=`, `>`) |
| `37`, `38` | Equality (`==`, `!=`) |
| `39` | Sqrt |
| `46..=48`, `49` | Trig (degrees) / Atan2 (degrees) |
| `50`, `51`, `52` | Magnitude/Abs, HorizontalMagnitude |
| `53`, `54` | Distance / HorizontalDistance |
| `55`, `56`, `57`, `58` | Dot, Cross, Normalize, MakeVector |
| `60..=62` | VectorComponent X / Y / Z |
| `63`, `64`, `65` | Min, Max, Clamp |
| `66..=68` | Floor, Ceil, Round |
| `69`, `70`, `71` | Random (float / int), Lerp |

**Unhandled in compiled path**: `40..=45`, `59`.
