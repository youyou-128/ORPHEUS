# StateScript 已实现节点参考（Overwatch 1.74.0.0.104319）

> 目标构建：`1.74.0.0.104319`。  
> 整理来源：`rust/crates/statescript/src/script_init/`、`rust/crates/statescript/src/script_graph.rs`、`rust/crates/statescript/src/script_expr/`；节点编辑器部分参考 `D:\CODE\imgui_overlay\stu\`。  
> 性质：这是**源码静态参考**，用于查类名、字段、分派和大致行为；不是原客户端验收结论。某些节点是否真正启用还取决于 104319 的字段形状（shape guard）、运行环境/World 服务能力以及 VM 是否处于 strict 模式。

## 1. 先区分两种“解析”

| 层次 | 位置 | 做了什么 |
|---|---|---|
| **通用 STU Schema 解析** | 节点编辑器 `stu/def.cpp`、`stu/expr.cpp` | 读取 `types.txt` 的全部 STU 类/字段/继承；按 `$` 类名动态显示任意节点，按继承判断 `STUStatescriptInputPlug` / `STUStatescriptOutputPlug` 方向；对 ConfigVar/表达式字节码做自然语义格式化。**没有逐节点 allowlist**。 |
| **语义执行分派** | ORPHEUS `rust/crates/statescript/src/script_init/` | 只对“显式分派类 + 形状匹配类 + retail catalog 类 + 声明式行为”执行具体逻辑；其余类在 strict 模式下报 `UnsupportedState` / `UnsupportedAction`。 |

所以本文的“已实现节点清单”主要整理第二层（运行时实现/语义覆盖）；第一层编辑器解析能力见第 6 节。

---

## 2. 总览与数量

| 项目 | 数量 | 说明 |
|---|---:|---|
| `SPECIAL_STATES` | 61 | State 类的特殊行为表（`RetailStateBehavior`） |
| `FIELD_DRIVEN_STATES` | 235 | 走通用字段驱动状态的 State 类 |
| `SPECIAL_ACTIONS` | 11 | Action 类的特殊行为表（`RetailActionBehavior`） |
| `FIELD_DRIVEN_ACTIONS` | 199 | 走通用字段驱动动作的 Action 类 |
| Catalog 唯一类合计 | 506 | State 296 个 + Action 210 个，无重叠 |
| 非 catalog 显式引用类 | 328 | `begin_state.rs`/`mod.rs`/`actions.rs`/`shapes`/`effects` 等生产源码出现的类名（含 ConfigVar/plug/组件等辅助类） |

`SPECIAL_STATES` 按 `RetailStateBehavior` 分布：
`AiTactic`=24, `EffectState`=1, `HeroOverride`=1, `LogicalButton`=2, `ModifierLink`=7, `SpatialModeState`=5, `SubScript`=3, `SyncVars`=7, `UxPresenter`=11

`SPECIAL_ACTIONS` 按 `RetailActionBehavior` 分布：
`EffectTrigger`=1, `EntityCommand`=8, `RemoteSetVar`=1, `SendGameMessage`=1

关键源码位置：

- 状态分派：`script_init/vm/nodes/begin_state.rs`（`classify_state_kind`、stage A/B/C/D、`classify_generic_player_state`）、`script_init/vm/nodes/begin_activate.rs`
- 动作/入口分派：`script_init/vm/nodes/mod.rs`（`run_node` / `run_node_slow`）、`script_init/vm/nodes/actions.rs`、`script_init/vm/nodes/arrays_entities.rs`
- 零售类目录：`script_init/vm/retail_catalog.rs`
- 状态/动作声明与归一化：`script_graph.rs`（`StateBehavior`、`ActionBehavior`）
- 形状判定：`script_init/shapes/mod.rs`、`script_init/shapes/predicates.rs`
- 具体效果/状态池：`script_init/vm/effects/{kinematics_status,motion_waves,placement_cast,tracking_ai,weapons_stacks}.rs`、`script_init/vm/switches_lifecycle.rs`、`script_init/vm/transitions.rs` 等

---

## 3. 分派流程

### 3.1 State 节点分派顺序

`begin()` 调用 `classify_state_kind()`，顺序大致如下（先匹配者优先）：

1. `classify_state_stage_a()`：一批 104319 形状明确的基础/原生注册/ForCode 状态。
2. `encounter_base_state_shape(node)` → `StateKind::Plain`。
3. `classify_state_stage_b()`：战斗/受击过滤、AI 控制、生命池、开关、等待、脚本/放置/移动/物理爆炸等。
4. `node.is_ai_weapon_fire()`（`STU_D7F9E1C3`）→ `AiWeaponFire`。
5. 显式按钮状态：`STUStatescriptStateLogicalButton`、`STU_E4A30BCF`，或 `button_lock` 声明 → `ButtonBlock`。
6. `STUStatescriptStateStack` / `STU_A97E6999` / `stack_claim` 声明 → `Stack`。
7. `STUStatescriptStateAbility` → `Ability`；`STU_316CFEF2` / `movement_scale` → `MovementMod`。
8. `classify_state_stage_c()`：Anim/TrackTargets/ModifyHealth/TrackRay/消息/PhaseScript/Watch 等。
9. 声明式 `observe`、`track_entities`、`interval` 状态。
10. `classify_state_stage_d()`：SpawnSearch/RecentInput/LivingBodyArray/WeaponVolley/GenericTrackedTargets/GenericModifyHealth 等。
11. generic player 路径：`classify_generic_player_state()`（Pet、KinematicsControl、RayCast、EntityAttach、Retail catalog 等）。
12. `runtime_plain_state`；非 strict 模式下未知 State 容忍为 `Plain`，strict 模式报 `UnsupportedState`。

### 3.2 Action / Entry 节点分派顺序

`run_node()`：

1. `STUStatescriptEntry` / `STU_571CC72E`（`is_entry`）或声明 `forward` action → 直接走 `m_outPlug`。
2. `STUStatescriptActionSetVar` → `store()`（`m_value` → `m_out_Var`/`m_index`），再走 `m_outPlug`。
3. `STU_BB4AC733` → 直接走 `m_outPlug`。
4. 进入 `run_node_slow()`。

`run_node_slow()` 依次处理：

- 声明式 `branch` / `room_message` / `room_cue` / `radial_health` / `swept_displacement` / `relocation` / `health_change` 行为；
- `match node.class.as_str()` 的显式动作类；
- 未命中显式动作时进入 `execute_generic_or_unsupported_action()`：
  - generic-player 下 `STU_100EF8C2`、`STU_9F3FE778` 和一组直通动作；
  - `retail_catalog::classify_retail_action()`（SPECIAL_ACTIONS / FIELD_DRIVEN_ACTIONS）；
  - 非 strict 模式未知 Action：记录容忍未知并继续走 `m_outPlug`；strict 模式报 `UnsupportedAction`。

### 3.3 声明式行为（`script_graph.rs`）

预编译/准备阶段可在节点上使用 `state_behavior` / `action_behavior` 声明行为；加载时会把 `node.class` 归一化为运行时使用的规范类名，并校验必填字段/plug。零售 `game_graphs_174.json` 的节点通常没有这些声明字段，主要走显式分派与 retail catalog；这些声明更多用于 prepared bundle / 行为契约测试。

| 类型 | JSON 声明（snake_case） | 归一化类名 | 关键字段 / 输出 |
|---|---|---|---|
| State | `plain` | `STUStatescriptState` | 普通状态生命周期；`m_onBeginPlug` / `m_onEndPlug` / `m_onAbortPlug` / `m_onFinishedPlug` |
| State | `observe` | `StateObserve` | `value` 表达式、可写 `output`；触发 `on_change` / `on_sample` / `on_unavailable` |
| State | `interval` | `StateInterval` | `interval_frames`、`on_interval` |
| State | `button_lock` | `StateButtonLock` | `button`（1..=255）、可选 `duration_frames` |
| State | `held_input` | `STUStatescriptStateLogicalButton` | `button`、`allow_dead`、`m_priority` 等 |
| State | `movement_scale` | `StateMovementScale` | `factor`（0..=1）、可选 `duration_frames` |
| State | `stack_claim` | `StateStackClaim` | `variable`、`priority`、`value`、可选 `duration_frames`；使用 `m_topSubgraphPlug` / `m_underSubgraphPlug` |
| State | `facing_claim` | `StateFacingClaim` | `direction`、`priority`（level + above_equals） |
| State | `track_entities` | `StateTrackEntities` | `targets`、`child_graph`、`target_variable`，可选 `identity: "room_actor"` |
| Action | `forward` | `ActionForward` | 输出 `m_outPlug` |
| Action | `branch` | `ActionBranch` | `m_condition`；输出 `m_truePlug` / `m_falsePlug` |
| Action | `local_message` | `STUStatescriptActionSendGameMessage` | 非零消息、无外部 `m_target(s)`、参数槽唯一；`m_outPlug` |
| Action | `room_message` | `ActionRoomMessage` | 非零消息、显式 `m_target`、最多 `MAX_ROOM_MESSAGE_PARAMETERS` 个参数；`m_outPlug` |
| Action | `room_cue` | `ActionRoomCue` | `audience`；非零 stimulus/line GUID；可选 `speaker: actor 或 mode`；`m_outPlug` |
| Action | `health_change` | `ActionHealthChange` | `target`、`delta`；`m_outPlug` |
| Action | `radial_health` | `ActionRadialHealth` | `area.$ == "EntitiesInRadius"`、`delta`，可选 `edge_scale`；`m_outPlug` |
| Action | `swept_displacement` | `ActionSweptDisplacement` | `delta`（有限非零向量，≤32 世界单位）；`m_outPlug` |
| Action | `relocation` | `ActionRelocation` | `destination`（有限 float32 可表示向量）；`m_outPlug` |
| Entry | `room_message_entry` 标记 | `STUStatescriptEntryGameMessage` | 非零 `m_gameMessage`；输出 `m_outPlug` |
| Entry | `host_event_entry` | `EntryHostEvent` | `HostEventKind`（当前 `health_applied`）；参数绑定与 `m_outPlug` |

---

## 4. 入口与 Action 节点

> 约定：大多数 Action 在完成或转发后走 `m_outPlug`；入口/转发节点的语义尤其简单。下表列出主要显式类，完整类名见附录 A/B/C。

### 4.1 入口、流程与控制

| 类名 / 归一化类 | 行为 | 关键字段与输出 |
|---|---|---|
| `STUStatescriptEntry`、`STU_571CC72E` | 普通入口 | `is_entry`，直接 `follow(m_outPlug)` |
| `EntryHostEvent` | 宿主事件入口 | 由 `host_event_entry` 声明；服务端事件分发到入口 |
| `STUStatescriptEntryGameMessage` | 游戏消息入口 | 消息接收入口类；接收状态由 `STUStatescriptStateGameMessageEntry` 单独处理 |
| `ActionForward`、`STU_BB4AC733` | 转发 | 直接走 `m_outPlug` |
| `ActionBranch`（声明式） | 条件分支 | 计算 `m_condition` → `m_truePlug` / `m_falsePlug` |
| `STUStatescriptActionSetVar` | 变量赋值 | `m_out_Var` ← `m_value`；支持 `m_index`、嵌套左值路径、assignment group；随后 `m_outPlug` |
| `STU_12F5D52D` | 批量赋值 | 遍历 `m_143D4C5B` 中每条对象调用 `store()` |
| `STU_D137ECA0` | 条件赋值 | `m_D10618D1` 为假走 `m_08FBE734`；为真把 `m_value` 写入 `m_out_Var` 并走 `m_outPlug` |
| `STU_4E2BCAAB` | 经过时间分支 | 读 `m_AA6E611E`（秒），与 caller/状态的 `start_ms` 比较；走 `m_truePlug` / `m_falsePlug`（可挂起等待 Timer） |
| `STU_821116A6` | 容器包含判断 | 在 `m_814F8EC3` 中检查 `m_value`；走 `m_truePlug` / `m_falsePlug` |
| `STU_3387AB5D`、`STU_7DEB522D` | 逻辑按键分支 | 检查按钮状态；`STU_7DEB522D` 支持首次按下（`m_87F97379` 等）；走 `m_truePlug` / `m_falsePlug` |
| `STU_BC5E4622` | 循环索引 Action | `m_339A63DB` 目标变量、`m_D10618D1` 计数、`m_C78954CB` 反向、`m_condition` 过滤；写入索引并走 `m_outPlug`，失败可用 `m_A53FE9DA` |
| `STUStatescriptActionSwitch` | 多路开关 Action | 值 `m_262AE982`，cases `m_FDD34C25`，`m_F0F0720B == 1` 为 0-based 索引模式；命中 `m_FDD34C25[i]` 后继续 `m_outPlug` |
| `STUStatescriptActionPlayScript` | 播放/调用子脚本 | `play_script`；输出 `m_outPlug` |
| `STU_CAE23847` | 阻断 | 返回 `Ok(false)`，不继续输出 |
| `STU_22926252` | 退出实例 | `m_67B81D25` / `m_EB35D2F1` 为空时发 `Event::ExitInstance` 并走 `m_outPlug` |

### 4.2 实体、数组、位移、射线与统计

| 类名 | 行为 | 关键字段与输出 |
|---|---|---|
| `STUStatescriptActionCreateEntity`、`STU_B6E3C77D` | 创建实体 | hero `m_A1A715A6` 或 `m_entityDef`/位置/朝向等；输出变量 `m_E95B313B`；`create_entity()` |
| `STU_6E18DEA0` | gate 动画句柄动作 | `m_A9220BE5` 为空时只接受 `m_EDB2BD2A` 为 null/0，随后 `m_outPlug` |
| `STU_523EE38D` | 尸体回收请求 | `m_entity`；generic player 下可直通 |
| `STU_AFBB59E9` | 冲量 / 零伤害位移 | `m_C285CBB2` 接收者（空则 `m_0F99C09F`/self）、`m_direction` 向量；对自身用 velocity op，对其他实体走 `modify_health(0, Some(delta))` |
| `STU_A807207A` | Blink 位移 | `m_6A79BD98` 距离（有限、0 < d ≤ 32）；`queue_blink` |
| `STU_CFCE55DC` | 自传送 | `m_target` 为空或 self、`m_AF774F7D` 目的地；`ScriptedMotion::Teleport` |
| `STU_0F647E55` | 分配队伍 | `m_67465E75`（-1..=4）、`m_targets`；调用 `assign_team` |
| `STU_08D6BA6E`、`STUStatescriptStateRayCast` | 射线动作/状态 | `m_startPosWS`、`m_dirWS`、`m_castLength`、`m_castRadius`；输出 `m_out_HitSomething`、`m_out_HitPointWS`、`m_out_HitNormal`、`m_out_HitEntity` |
| `STU_4C3509FB`、`STU_CBE8BDAA` | 数组插入 | 输出 `m_26E3B366`、来源 `m_value`、`m_index`、`m_key`、`m_8AD67B20` unique；`insert_array()` |
| `STU_1C2CC6D5` | 清空数组 | 将 `m_26E3B366` 目标变量写为空数组 |
| `STU_DA54F8F7` | 移除数组元素 | 有 `m_value` 时按值删除，否则按 `m_index` 删除 |
| `STU_42578342` | 收集目标 | 按 participant filter / placement tag 收集，输出 `m_4AEEE6A1` |
| `STU_187D5125` | 停止 Ability 状态 | 停止当前实例所有 active `StateKind::Ability` |
| `STU_CEBDAF17` | 玩家统计 | `m_targets`、`m_amount`、`m_stat`、`m_stats`（GUID 类别 `0x0860`）；写 `record_player_stat` |

### 4.3 消息、语音、表现与速度

| 类名 | 行为 | 关键字段与输出 |
|---|---|---|
| `STUStatescriptActionSendGameMessage` | 发送消息 | `send_game_message()`；输出 `m_outPlug` |
| `STU_3A276B3A` | 条件发送消息 | 可选 `m_condition` 为真才发送；随后 `m_outPlug` |
| `STU_57692020` | 路由消息到世界/本地入口 | 从 `m_gameMessage.m_gameMessage` 取消息，`m_8B34E9C3` 必须为空，`game_message_parameters()` 绑定参数，`route_game_message` + `queue_entries_from` |
| `STU_100EF8C2` | 多形态游戏消息动作 | 104319 特定形状：mode action（06e0/06e1）、全体 HUD 公告（`m_targets` 为 `STU_A3DEF368`）、fixed-self 字面量消息等；其余形状落入 generic-player 动作兜底或被 strict 模式列为 UnsupportedAction |
| `STU_C43F9944` | 后处理消息/空条件透传 | `POST_MATCH_COMPLETE` 消息派发；或 `m_condition`/`m_params` 为空时直通 `m_outPlug` |
| `STUStatescriptActionEffect` | 表现效果 | 服务端不实际执行效果；按 104319 形状捕获 frame action 或直接 `m_outPlug` |
| `STU_7106C356` | Callout | `m_text` 为 `STU_E7579408` / `STU_919FD47C` / `STUConfigVarExpression` 时捕获 frame action |
| `STUStatescriptActionCriteria` | Actor criteria | `play_actor_criterion(id, node)`，随后 `m_outPlug` |
| `STU_FF3471E9` | 速度/冲量动作总入口 | 行数组 `m_BC5E91CF`；特殊 shape：水平速度 clamp、垂直冲量、单行 `STU_748FC65A`/`STU_95A10547` 直接编辑；否则进入 `apply_generic_velocity_ops()` |

`STU_FF3471E9` 的行对象（`m_BC5E91CF` 内 `$`）支持：

| 行类 | 操作 | 字段 |
|---|---|---|
| `STU_4635C5E2` | `AddVector` | `m_9B7A63EA`（Vec3） |
| `STU_95A10547` | `SetVector` | `m_9B7A63EA`（Vec3） |
| `STU_9AF0FA80` | `SetSpeed` | `m_9B7A63EA`、`m_A9561CA0` 轴选择 |
| `STU_748FC65A` | `CapSpeed` | `m_9B7A63EA`（≥0）、`m_A9561CA0` |
| `STU_1308AA6A`、`STU_EC4841E7` | `ScaleSpeed` | `m_9B7A63EA`（≥0）、`m_A9561CA0` |
| `STU_20E18047` | `ClampSpeed` | `m_8AD739CE` 下限、`m_8213EB22` 上限（≥下限）、`m_A9561CA0` |

轴选择 `m_A9561CA0`：`0=All`、`1=Horizontal`、`2=Vertical`、`3=VerticalUp`。

直通/无效果动作（generic-player 或形状匹配）：`STU_9F3FE778`、`STU_C43F9944`，以及 `STU_A90C5991 | STU_A1DF3B2D | STU_D6EB7F8D | STU_74B41EA0 | STU_3E5D9838 | STU_3218BAEB | STU_5EAA04BB | STU_DC33334B | STU_85438EDF | STU_9D4A25D1 | STU_7EBA8E5E | STU_6E18DEA0` 组；这些仅执行必要的 frame action 捕获并走 `m_outPlug`，不要把它们当作完整语义模拟。

---

## 5. State 节点

### 5.1 基础、流程、等待、开关

| 类名 | `StateKind` / 处理 | 关键字段与说明 |
|---|---|---|
| `STUStatescriptState`、`STU_0C3A5D53`、`STU_B1FA9C2A`、`STU_63D801B1`、`STU_49FE0019`、`STU_9D7BF987`、`STU_B4CD94F4`、`STU_90C3BCEA`、`STU_E13B30A8`、`STUStatescriptStateUXPresenter`、`STU_E9485CAF`、`STU_7B9E8909`、`STUStatescriptStateDataFlowMapping` | `Plain` | 基础状态生命周期；`STUStatescriptStateUXPresenter` 在 generic player 下也可走展示逻辑 |
| `STUStatescriptStateCreateEntity` | `Plain` + Echo Duplicate | 若 `m_AA26E7DD.$ == STU_0AC15F78` 且 `m_entity` 有效，复制目标实体 |
| `STU_58E77FC5` | `Plain`（动画模式） | 形状要求 remote -1、`m_4DA577AC` 是 `STUConfigVarInt` 且值 0..3 |
| `STU_ABEDF4B8` | `Plain`（资源请求） | `m_3DE788AE` 为空的可选 plug（`STU_774760EA`） |
| `STUStatescriptStateAnimatedCamera` | `Plain`（相机形状） | `m_678E6DC9`、`m_F8072B62` 非空；generic player 也可走 EntityStatus mode 0 |
| `STU_96333BBE`、`STU_E8D976BE`、`STU_06AB2ECE`、`STU_D040C3EF` | `Plain`（无空间绑定） | 要求 `spatial_binding_owner_available == Some(false)`；`STU_D040C3EF` 还要求 `m_4A5CA514` 为 self |
| `STU_9028E035`、`STU_43994F1B`、`STU_93B8758C`、`STU_A875CA49`、`STU_33A46033`、`STU_9935FBC8`、`STU_CD46AF93`、`STU_6A926B21`、`STU_F5A99B2A` | `Registered` / `ForCode` / `Plain` | 见 §5.4 原生注册与特殊状态 |
| `STUStatescriptStateBooleanSwitch` | `BooleanSwitch` | `m_condition`；进入 `m_onTruePlug`/`m_onFalsePlug`，以及 `m_trueSubgraphPlug`/`m_falseSubgraphPlug` |
| `STU_B591EBFE` | `DelayedSwitch` | `m_308B8A80`（undecided）、`m_BD83C8E6`（condition）、`m_418D9D9D`（初始值，空则用 `m_BD83C8E6`）、`m_E8FC060D`（false override）；分支见上 |
| `STU_DEBD057B` | `Switch` | `m_262AE982` 值、`m_05706D1C` cases、`m_F0F0720B == 1` 索引模式；走 `case_path` |
| `STU_9C9A422A` | `Defer` | 延迟/延后状态 |
| `STU_2F4E2E3F` | `Watch` | 监视 `m_B7A3CF78`；generic player 某些形状可走 `m_A70DB860` |
| `STUStatescriptStateWait` | `Wait` | 需满足 `is_elapsed_wait`：`m_timeout`（秒）、`m_BF1A93B0`（elapsed 模式）、`m_0DBAFD7F`（re-arm） |
| `STU_D74D4F47`、`STU_E3CEF6B9` | `WaitFrames` | `m_3016B9A1` 帧数；`STU_E3CEF6B9` 需满足 `is_literal_frame_wait` |
| `STU_2F07848F` | `CinematicTimeScale` | 形状要求 `m_E75DF5AC` scale、`m_17D12F6B`/`m_D8989B37`/`m_89C63AB3` 整数边界，以及 state/remote 对齐 |
| `STUStatescriptStateGameMessageEntry` | `MessageIdle` / `BossPauseReceiver` | 消息接收状态；BossPause 用特定 message id；激活时可走 `m_33DA5163` |
| `STU_38EE1100` | `SendMessage` / `PersistentSend` / `ProjectedSelfSend` | 按 `m_gameMessage`、`m_target`、`m_67FD6A60`、`m_targets` 形状决定 |
| `STU_37D754C8`、`STUStatescriptStateSubScript` | `SubScript` | 运行子脚本/子图；`subscript_graph_asset` 读取嵌套 graph 资源 |
| `STU_77E13026` | `PhaseScriptList` 或 `Plain` | 有 `m_0647CAD7` + `m_C41A9BE2` 为 PhaseScriptList；remote 变量形状为 Plain |
| `STU_CB4905E9` | `PhaseScript` 或 `TargetSubScript` | 非 generic 且 `m_69F4B52C` 非空为 PhaseScript；generic 为 TargetSubScript |
| `STU_4BD2E886` | `PhaseTransition` | `m_45216F79` 非空；按 `m_AD8C28BA`/`m_C69C2A73`/`m_D7ED647E` 时长推进 |
| `STU_BA4C2296` | `Plain` 或 generic EntityStatus | outline 上下文不可用时 Plain；generic 下可走 mode 0 |

### 5.2 堆栈、输入、能力与移动

> 注：其中 `WallClimb`、`Grapple`、`ConstantAccel`、`Recall*`、`BallRoll`、`HitTracker`、`Pet`、`DeflectProjectiles`、`ModifierControl`、`KinematicsControl`、`PlacementCast`、`TeleportEffect`、`ProximityTrigger`、`EntityStatus` 等主要在 generic-player 路径生效，详见 §5.5 与 `classify_generic_player_state`。

| 类名 | `StateKind` / 处理 | 关键字段与说明 |
|---|---|---|
| `STUStatescriptStateStack`、`STU_A97E6999`、声明 `stack_claim` | `Stack { top, under }` | 运行时读取 `m_out_Var`、`m_priority`、`m_value`、`m_topSubgraphPlug`、`m_underSubgraphPlug`；`insert_link` 按 priority 排序插入；`sync_stack` 在成为 top 时切换 top/under 子图；`m_value` 变化由 `update_stack` 更新；`stack_claim` 声明使用 `variable`/`priority`/`value`/`duration_frames` |
| `STUStatescriptStateLogicalButton`、声明 `held_input` | `LogicalButton` | 逻辑按键按住状态；`enter_button` 维护按下/释放与缓冲 |
| `STU_E4A30BCF`、声明 `button_lock` | `ButtonBlock` | 锁按钮；`button_lock` 用 `button`（1..=255）+ 可选 `duration_frames` |
| `STUStatescriptStateAbility` | `Ability` | 能力状态；参与能力栈（`ABILITY_PUSHED` / `ABILITY_RUNNING`）；可由 `STU_187D5125` 停止 |
| `STU_316CFEF2`、声明 `movement_scale` | `MovementMod` | 行数组 `m_BC5E91CF`；`refresh_movement_modifier` 计算速度/方向修改；行类：`STU_4CB0950F` Add、`STU_D8CC6B10` Multiply、`STU_56DEE1BB` Set、`STU_C61711C8` Minimum、`STU_F197CFBF` Maximum、`STU_09F9B1FE` 速度/通用操作、`STU_ED2B22BD` 整体 MoverSettings 替换 |
| `STUStatescriptStateMoveTo`、`STU_194D744E` | `MoveTo` | 移动目标状态；`STU_194D744E` 仅在 `m_89AABA94 == 0`、`m_293715CB` 为空且有 walk speed 时进入 |
| `STU_ECAEE401` | `Plain`（导航组） | `m_6F4283C8` 值为 3 且 5 个结果 plug 无链接时作为 plain 导航组 |
| `STU_798B41F4`、`STU_92ED01D0` | `WallClimb` | 爬墙状态；`STU_92ED01D0` 有额外方向分支 |
| `STU_8B4B379C` | `Grapple` | 钩索/抓钩状态 |
| `STU_A9C4FF83` | `ConstantAccel` | 持续加速度状态 |
| `STU_CF950CB5`、`STU_41B3FC2B` | `RecallHistory` / `RecallRewind` | 回溯历史 / 回溯重置状态 |
| `STU_C537444C` | `BallRoll` | 球形态滚动状态（`fireball` 状态位） |
| `STU_550D0C5C`、`STU_C18969E1` | `HitTracker` | 命中计数跟踪 |
| `STUStatescriptStateRayCast` | `RayCast` 或 `Plain` | generic 为 RayCast；特定形状在 Plain 中调用 `run_authored_raycast` |
| `STU_3716E1D4`、`STU_D1BF5FA6`、`STU_75DE77A6`、`STU_96DB5529`、`STU_51BBFB1B`、`STU_9163D489`、`STU_BEAB146F`、`STU_4D076571`、`STU_E3C424E1` | `ModifierControl` | 修改器/控制屏蔽状态（`begin_modifier_control`） |
| `STU_C1BA7545`、`STU_582E0D5F`、`STU_FBFF5DE7`、`STU_4773DA56`、`STU_C168636D`、`STU_54A1A6B6`、`STU_EF4C12FB`、`STU_6154B909`、`STU_1E356736` | `KinematicsControl { mode: 1..=8 }` | 按类分到 1..8 运动学控制模式 |
| `STU_43DB06B1`、`STU_41484EE1`、`STU_6C7C71D8`、`STU_C3CA88AA` | `PlacementCast` | 放置探测；`6C7C71D8` 墙侧翼跨度、`41484EE1` 垂直净空、其余点放置 |
| `STU_746F8777`、`STUStatescriptStateBlinkEffect` | `TeleportEffect` | 传送表现/效果状态 |
| `STU_FAC489FF`、`STU_57BDCAB6` | `ProximityTrigger` | 接近触发状态 |
| `STU_C5D842D8` | `EntityStatus { mode: 1 }` | 免控/防御状态（例如 Fortify 形状） |
| `STU_B63ECEB8` | `EntityStatus { mode: 2 }` | contact-set 实体链接状态 |
| `STU_75C1D62C` | `EntityStatus { mode: 3 }` | 动态值同步状态（`m_value`/`m_814F8EC3` → `m_D6968981`） |
| `STUStatescriptStatePet` | `Pet` | `m_entityDefinition`（0x0400 类 GUID）、`m_position`、`m_888BCD8B` 骨骼挂点、`m_E5312022`；输出 `m_B3019338` |
| `STUStatescriptStateCombatModFilter` | `OutgoingDamageFilter` / `CombatModFilter` | 特定滤器形状进入伤害过滤；generic player 可走战斗修改器 |
| `STUStatescriptStateDeflectProjectiles` | `DeflectProjectiles` | `reflect`、`half_angle_deg`（默认 90°） |
| `STU_0A6BE10E` | `LivingBodyArray` / `Plain` / `FilterArray` | living body 形状优先；generic player 为 FilterArray |
| `STU_96F1DBCF` | `MovementSample` | 形状要求 owner movement sampler；记录 flags/pose/sample frame |
| `STUStatescriptStateWeaponVolley` | `WeaponVolley` | 需要 `m_A17BE89B`、`m_A55BC904`、`m_5F40D9D3`、`m_numShotsPerSecond`；配 `m_subgraphPlug`、`m_transitionPlug`、frame action vars |
| `STU_D7F9E1C3` | `AiWeaponFire` | `is_ai_weapon_fire`；`m_234135C3` 为空 + server；字段 `m_14EDDDA7`、`m_20BCEE62`、`m_A60150E2` |

### 5.3 生命、战斗、碰撞、效果

| 类名 | `StateKind` / 处理 | 关键字段与说明 |
|---|---|---|
| `STUStatescriptStateModifyHealth` | `ModifyHealth` / `GenericModifyHealth` / `NamedShieldDecay` / `ShieldRecharge` / `Plain` | 根据 `m_modifyHealth`（`m_amount`、`m_93CDFD2F` damage 标志、`m_knockbackRings`）、`m_DD792FF0`、`m_7B2B3F5C`、`m_FA3ECC43`、`m_targets` 等形状分到接触伤害、护盾衰减/回充、一次性/连续修改、Summoner/WitchStaff 分支 |
| `STUStatescriptStateHealthPool` | `HealthCapacity` / `HealthPool` | `is_health_capacity_pool`；基础/临时护盾（`named_temporary_shield`）/波次（`is_wave_health_pool`，置 `wave_bonus`） |
| `STU_23A00A53` | `ExplosionContact` / `Plain` / `GenericContactSweep` | contact effect 资源形状（`m_contactSet` 等）进 ExplosionContact；generic player 支持 GenericContactSweep |
| `STU_431F3FCC` | `DeadeyeEffects` / `WitchStaffEffect` / `TargetAura` / `Plain` | `server_only` 时为 Plain；非 generic 下按 `m_3273B2AB`/`m_A76A8CF6`/`m_targets`/`m_params`、`m_subgraphPlug` 区分为 DeadeyeEffects/WitchStaffEffect；generic 下为 TargetAura |
| `STUStatescriptStateTrackTargets` | `ViewTargets` / `EmptyTargets` / `TrackedTargets` / `GenericTrackedTargets` | `view_track`、contact 配置、`m_targets` 形状；输出由 `publish_tracked_targets`/`publish_tracked_samples` 发布 |
| `STUStatescriptStateTrackRay` | `GroundRay` / `SummonerBeamRay` | `tracks_ground_contact()` 进入 GroundRay，否则 state 形状进入 SummonerBeamRay |
| `STU_4BBC5D09` | `StaticTrace` | 静态射线轨迹状态；字段/状态记录 origin、direction、speed、length、distance、category、anchor/raw_hit/face/promoted/standing |
| `STUStatescriptStateShockwave` | `Shockwave` | `begin_shockwave()`；由 motion waves 管理爆炸/冲击波 |
| `STUStatescriptStatePhysicsExplosion` | `PhysicsExplosion` / `Plain` | generic player 或静态地图爆炸形状；否则报 UnsupportedState |
| `STU_B5C87F3D` | `SpatialQuery` / `Plain` | generic player 或本地 combat context 不可用时的 Plain；否则不支持 |
| `STU_6CC90892` | `SameTeamContact` | `m_D7AC2990` 为 self 且 state；`set_same_team_contact_suppressed` |
| `STU_40E05F6B` | `BossIntroVoice` / `VictoryVoice` / `GateVoice` / `VoiceStimulus` | voice 资源/上下文决定具体语音状态 |
| `STU_441B50E4` | `Plain` | `is_self_stat_timer` + stats 服务状态 |
| `STU_DC80F7E6` | `Plain` | outline 上下文不可用时 |
| `STU_160F2578` | `Plain` / 静态目标 | 静态目标/participant filter/excluded tags 形状；激活时 `begin_static_target` |
| `STU_1F5ED928` | `Plain` | `timed_position_duration` 形状，`m_710CF237` 时长、`m_03AD31B9` 位置表达式 |
| `STU_54FEB21C` | `Plain` | parent-owned timed graph 形状；generic player 无 duration 时立刻 Finish |

### 5.4 AI、原生注册、表现、UI 与其他

| 类名 | `StateKind` / 处理 | 关键字段与说明 |
|---|---|---|
| `STU_97B1B3EC` | `AiControlSetting` | 仅 `node.is_state()`；更新 AI 控制设置 |
| `STU_473549CA`、`STU_CF8C7CC5` | `AiControlOverride` | AI 控制覆盖记录 |
| `STU_FC16FF45`、声明 `facing_claim` / `StateFacingClaim` | `AiFacing` | 朝向声明；`facing_claim` 用 `direction` + `priority` |
| `STU_B61E6681`、`STU_CFA338CB`、`STU_600E3C59` | `AiBehavior` | AI 行为选择；`update_ai_behavior` 按类读取字段，`STU_600E3C59` 额外读取 `m_DD792FF0` 模式 |
| `STU_066B4605` | `AiWeaponOverride` / `Plain` | 无 AI 目标时 Plain 并立即 Finish；否则覆盖 AI 武器 |
| `STU_E88BA88B` | `Plain`（条件形状） | `world.selects_ai_behavior(...) == Some(true)` 时走 Plain |
| `STU_91EF24A9` | `AiCandidate` | 候选分支；被选中时走 `m_6F92F4BD` |
| `STUStatescriptStateAnim` | `Anim` | `arm_animation()`；进入动画状态 |
| `STU_B9898052` | `ClientPulse` | `client_pulse` 计数/刷新；`m_B6A27F9A` 子图在 generic player 时执行 |
| `STUStatescriptStateCosmeticEntity`、`STU_9932D728` | `CosmeticEntity` | `m_1DEF59FA` 链接句柄；`begin_cosmetic()` |
| `STUStatescriptStateChaseVar` | `ChaseVar` | `m_out_Var` 链接；`begin_chase`/`tick_chase`/`finish_chase`，支持 `m_9FF96195` 重触发 |
| `STU_861D9015` | `SprayPlacement` | 喷漆放置状态；`place_spray()` |
| `STU_4C96470A` | `PlacementSelector` | 放置选择器；`begin_placement_selector()` |
| `STU_B7D2C9C0` | `DisplayName` | 显示名绑定状态；`begin_display_name()` |
| `STU_E56BA8D8` | `TargetTag` | 形状要求 networked + remote == -1；`begin_target_tag()` |
| `STU_01178155` | `ActiveQuery` | 活动查询状态；`eval_routing` 中有输入路由特殊逻辑 |
| `STUStatescriptStateGamePadVibration` | `GamePadVibration` | 激活后立即 `Finish`（由表现层处理） |
| `STU_D9843704` | `Plain`（零值） | `m_0B528B1E` 为 `STUConfigVarFloat` 且值为 0.0，remote -1 networked |
| `STU_BD02E168` | `Plain`（客户端子图控制器） | `is_client_subgraph_controller` 或 generic player |
| `STU_9028E035`、`STU_43994F1B`、`STU_93B8758C`、`STU_A875CA49`、`STU_33A46033`、`STU_9935FBC8` | `Registered` / `Plain` / `ForCode` | `registered_state()`：`9028E035` linked state、`43994F1B`/`93B8758C` resource-free linked、`33A46033` EntityControl/模型抑制、`9935FBC8` CinematicAim、`A875CA49` AnimationBlendTree；校验 remote/local state slot 与字段 |
| `STU_CD46AF93`、`STU_6A926B21` | `ForCode` | `is_networked_for_code_synced` 或 `for_code_transport == Some(false)`；`begin_for_code()`/发布 |
| `STU_F5A99B2A` | `Plain` | 只有 `m_tips` 为非空 `STUTip` 数组的 tips 注册形状 |
| `STU_CA861E44` | `Plain` + possess | generic player 下读取 `m_C98661CF` 并 `request_possess_entity` |

### 5.5 Generic-player 专用状态映射（`classify_generic_player_state`）

这些类在 `world.admits_generic_player_runtime(site)` 为真时才有该状态语义（否则可能落回显式形状或 UnsupportedState）：

| StateKind | 类名 |
|---|---|
| `Pet` | `STUStatescriptStatePet` |
| `CombatModFilter` | `STUStatescriptStateCombatModFilter` |
| `DeflectProjectiles` | `STUStatescriptStateDeflectProjectiles` |
| `GenericContactSweep` / `Plain` | `STU_23A00A53` |
| `TargetAura` | `STU_431F3FCC` |
| `TargetSubScript` | `STU_CB4905E9` |
| `ConstantAccel` | `STU_A9C4FF83` |
| `WallClimb` | `STU_798B41F4`、`STU_92ED01D0` |
| `Grapple` | `STU_8B4B379C` |
| `FilterArray` | `STU_0A6BE10E` |
| `RecallHistory` / `RecallRewind` | `STU_CF950CB5` / `STU_41B3FC2B` |
| `BallRoll` | `STU_C537444C` |
| `HitTracker` | `STU_550D0C5C`、`STU_C18969E1` |
| `RayCast` | `STUStatescriptStateRayCast` |
| `EntityAttach` | `STU_D07EBF01`、`STU_72DDE005`、`STU_85124386`、`STU_61FE0F01`、`STU_5AFB02C7`、`STU_45D3C742` |
| `ModifierControl` | `STU_3716E1D4`、`STU_D1BF5FA6`、`STU_75DE77A6`、`STU_96DB5529`、`STU_51BBFB1B`、`STU_9163D489`、`STU_BEAB146F`、`STU_4D076571`、`STU_E3C424E1` |
| `KinematicsControl` | `STU_C1BA7545`(1)、`STU_582E0D5F`(2)、`STU_FBFF5DE7`(3)、`STU_4773DA56`(4)、`STU_C168636D`(5)、`STU_54A1A6B6`(6)、`STU_EF4C12FB`(7)、`STU_6154B909`/`STU_1E356736`(8) |
| `Plain` | `STU_D09BD154` |
| `PlacementCast` | `STU_43DB06B1`、`STU_41484EE1`、`STU_6C7C71D8`、`STU_C3CA88AA` |
| `TeleportEffect` | `STU_746F8777`、`STUStatescriptStateBlinkEffect` |
| `ProximityTrigger` | `STU_FAC489FF`、`STU_57BDCAB6` |
| `EntityStatus` | `STU_C5D842D8`(mode 1)、`STU_B63ECEB8`(mode 2)、`STU_75C1D62C`(mode 3) |
| `UxPresenter` | `STU_1E0773EB`、`STU_CB6C0ED7`、`STU_9700865B` |
| `EntityStatus { mode: 0 }` | `STU_7D71FDF3`、`STU_757BBC46`、`STU_1F5ED928`、`STU_94DAAA8C`、`STU_FA98335E`、`STU_D75CDECC`、`STU_64CFBC4E`、`STU_4DCDA966`、`STU_875C9635`、`STU_A103C85E`、`STU_A6F5A33A`、`STU_15F1260F`、`STU_2D5C4AF5`、`STU_D1D0DED6`、`STUStatescriptStateAnimatedCamera`、`STU_BA4C2296`、`STU_CA861E44`、`STU_0DB9E66B`、`STU_353AF1A9`、`STU_54FEB21C` |
| Retail catalog 映射 | `SubScript`→TargetSubScript；`LogicalButton`→LogicalButton；`ModifierLink`→ModifierControl；`SyncVars`→SyncVars；`HeroOverride`→HeroOverride；`AiTactic`→AiTactic；`UxPresenter`→UxPresenter；`EffectState`→EntityStatus(0)；`SpatialModeState`→SpatialQuery；`FieldDrivenState`→FieldDrivenState |

### 5.6 零售目录（`retail_catalog.rs`）行为摘要

| 行为 | 对应状态/处理 | 运行时实际读写 |
|---|---|---|
| `SubScript` | `StateKind::TargetSubScript` / `begin_target_subscript` | 目标子脚本跟踪 |
| `LogicalButton` | `LogicalButton` | 逻辑按键状态 |
| `ModifierLink` | `ModifierControl` | 修改器链接/控制屏蔽 |
| `SyncVars` | `SyncVars` | 遍历 `m_values`/`m_vars`/`m_entries` 的 `m_value`/`m_source` → `m_out_Var`/`m_26E3B366`/`m_target`；另处理 `m_value` → `m_26E3B366`/`m_out_Var`/`m_A07336C2` |
| `HeroOverride` | `HeroOverride` | 求值 `m_entity`、`m_hero`、`m_C16F72F6` |
| `AiTactic` | `AiTactic` | 求值 `m_89AABA94`、`m_radius`、`m_height`、`m_AE1D56F0`、`m_BE0AB214`、`m_F4B6197E`、`m_CA523921` |
| `UxPresenter` | `UxPresenter` | 求值 `m_entityID`、`m_58492C31`、`m_F56F4985`、`m_4777D5EE`、`m_83DD0ED5`、`m_45017CEA` |
| `EffectState` | `EntityStatus { mode: 0 }` | 通用评估 target/scalar/dynamic 字段 |
| `SpatialModeState` | `SpatialQuery` | `begin_spatial_query` |
| `FieldDrivenState` | `FieldDrivenState` | `begin_field_driven_state`：可按 `game_message_id` 路由；有 `m_entity`/`m_target` 时可写外部实体变量；求值 `m_targets`、`m_AC2333F7`、`m_effect`、`m_amount`、`m_index`、`m_priority`；generic player 下按 `m_condition` 分支；按 `m_timeout`/`m_duration`/`m_length`/`m_time`/`m_playOverDuration` 为 `m_onFinishedPlug` 计时 |

**Retail Action 行为**（`run_retail_action`）：

| 行为 | 关键逻辑 |
|---|---|
| `RemoteSetVar` | `STU_0BDBC7B2`：把 `m_value` 写入 `m_entity`（或 self）的 `m_out_Var`；跨实体仅支持 entity scope 变量 |
| `SendGameMessage` | 取 `game_message_id()` + 参数 → `route_game_message` + `queue_entries_from` |
| `EffectTrigger` | 取 `m_AC2333F7`（fallback `m_effect`）资源 GUID，求值 `m_targets`，调用 `emit_contact_effect` |
| `EntityCommand` | 对 `m_targets`/`m_entityID`/`m_entity`/`m_target`/`m_67465E75`/`m_slot`/`m_value` 求值，通用命令转发 |
| `FieldDrivenAction` | 写 `m_value` → `m_out_Var`/`m_26E3B366`；有 `m_condition` 时走 `m_truePlug`/`m_falsePlug`；最后走 `m_outPlug` |

---

## 6. ConfigVar / 表达式与节点编辑器（`imgui_overlay/stu`）

### 6.1 节点编辑器的通用解析

- `stu/def.cpp`：从 `types.txt` 解析类继承、字段、枚举；`Schema::IsInputPlug/IsOutputPlug` 用继承判断 socket 方向（不按节点类硬编码）。
- `stu/expr.cpp`：`FormatValue()` / `TryDecompileExpression()`；对 `$` 类为表达式/ConfigVar 的对象做格式化，对 JSON 的 `links` 做 socket 显示。
- 节点图懒加载：`UI/statescript_graph.cpp` 先扫描 `game_graphs_174.json` 顶层索引/span，再按需解析某个 `graphs[i]`。
- 高亮/定位：`UI/node_viewer.cpp` 支持 Item/UID/RID 定位，高亮框按 zoom 反向缩放修正。

### 6.2 已支持的表达式/ConfigVar 形态

- 字节码表达式：`STU_919FD47C`、`STUConfigVarExpression`、`STUConfigVarExpressionData`（若对象含 `m_expression`/`m_opcodes` 也尝试反编译）。
- 字面量/变量：`STUConfigVarBool`、`STUConfigVarInt`、`STUConfigVarFloat`、`STUConfigVarDynamic`。
- 向量对象：`teVec2`、`teVec3`、`teVec3A`、`teVec4`、`teQuat`、`teColorRGB`、`teColorRGBA`。
- 特殊包装：
  - `STU_B5A0CAF0` → `owner()`
  - `STU_3832D36C` → `ruleset(m_value)`
  - `STU_3ACE35FB` → `stackAllows(m_E50CF556)`
  - `STU_58AA0A3B` → `(m_value != null)`
  - `STU_06610EBC` → 展开 `m_configVars` 列表
- 资源字段包装（C++ `ResourceField`）：

| 类名 | 字段 | 显示标签 |
|---|---|---|
| `STUConfigVarIdentifier` | `m_identifier` | `identifier` |
| `STUConfigVarGameMessage` | `m_gameMessage` | `message` |
| `STUConfigVarAnimAlias` | `m_animAlias` | `anim` |
| `STUConfigVarDataFlow` | `m_5A6D4FBD` | `dataFlow` |
| `STUConfigVarUXDisplayText` | `m_displayText` | `text` |
| `STUConfigVarVoiceStimulus` | `m_voiceStimulus` | `voice` |
| `STUConfigVarContactSet` | `m_contactSet` | `contactSet` |
| `STUConfigVarEffect` | `m_effect` | `effect` |
| `STUConfigVarLoadout` | `m_loadout` | `loadout` |
| `STUConfigVarHardPoint` | `m_hardPoint` | `hardPoint` |
| `STUConfigVarGameMode` | `m_gamemode` | `gameMode` |
| `STU_BCD1C634` | `m_id` | `id` |
| `STU_8A491388` | `m_priority` | `priority` |
| `STU_357DABBB` | `m_7D7C86A1` | `targetTag` |
| `STU_20DB8AB5` | `m_C1903771` | `collisionProfile` |

- 通用回退：其余 `STUConfigVar*` 若含单个 `m_value` 则格式化其值；未知对象输出 `ClassName(field=value, ...)`，表达式失败输出 `expr(...)` / `expr[...]`。

表达式 opcode 支持（Rust `CompiledExpr` 与 C++ 反编译器一致）：

- 已处理：`0–39`、`46–58`、`60–71`。
- 未处理（`0..=71` 中缺失）：`40`, `41`, `42`, `43`, `44`, `45`, `59`；遇到时 C++ 反编译回退 `expr[...]`（Rust 编译失败时回退逐字节解释器并报 `UnsupportedOpcode`）。
- 常见语义分组：`0=Halt`、`1=Jump`、`2/3=Short-circuit &&/||`、`4/5=BranchPopIfFalsy/Truthy`、`6=PushFloat`、`7=PushId`、`8/9=LoadVar`、`10=LoadParentVar`、`11/12=LoadDynamicParentVar`、`13=LoadParam`、`14=EvalConfig`、`15/16=EntityMember`、`17=Index`、`18=Length`、`19=MakeMap`、`20=MakeArray`、`21=ParentEntity`、`22=ConcatArray`、`23..28=Arithmetic`、`29=Negate`、`30=Not`、`31/32=LoadDynamicVar`、`33..36=Compare`、`37/38=Equality`、`39=Sqrt`、`46..48=TrigDeg`、`49=Atan2Deg`、`50/51=MagnitudeOrAbs`、`52=HorizontalMagnitude`、`53/54=Distance`、`55=Dot`、`56=Cross`、`57=Normalize`、`58=MakeVector`、`60..62=VectorComponent`、`63/64=MinMax`、`65=Clamp`、`66..68=Floor/Ceil/Round`、`69/70=Random`、`71=Lerp`。

### 6.3 ConfigVar 类名清单（script_expr + 编辑器静态提取）

以下为源码字符串中出现的 `STUConfigVar*` 类名（不保证每个都属于 StateScript 节点字段，但都是当前解析/求值代码触达的类名）：

`STUConfigVarAnimAlias`, `STUConfigVarAnimCategory`, `STUConfigVarAnimation`, `STUConfigVarBone`
`STUConfigVarBool`, `STUConfigVarCelebration`, `STUConfigVarColor`, `STUConfigVarContactSet`
`STUConfigVarDataFlow`, `STUConfigVarDynamic`, `STUConfigVarEffect`, `STUConfigVarEntityReference`
`STUConfigVarExpression`, `STUConfigVarExpressionData`, `STUConfigVarFilter`, `STUConfigVarFloat`
`STUConfigVarGameMessage`, `STUConfigVarGameMode`, `STUConfigVarGamePadVibration`, `STUConfigVarGameRuleset`
`STUConfigVarGetGameModeName`, `STUConfigVarGetLootBoxAsset`, `STUConfigVarHardPoint`, `STUConfigVarHero`
`STUConfigVarIdentifier`, `STUConfigVarInt`, `STUConfigVarLoadout`, `STUConfigVarLogicalButton`
`STUConfigVarMap`, `STUConfigVarModelLook`, `STUConfigVarResourceKey`, `STUConfigVarSkinTheme`
`STUConfigVarStat`, `STUConfigVarTexture`, `STUConfigVarUInt`, `STUConfigVarUXDisplayText`
`STUConfigVarVec3`, `STUConfigVarVoiceStimulus`

---

## 7. 覆盖边界与注意事项

1. **strict 与非 strict**：
   - strict：未识别的 State 报 `UnsupportedState`，未识别的 Action 报 `UnsupportedAction`，Action 不会继续。
   - 非 strict：未知 State 容忍为 `Plain`；未知 Action 记录 tolerated unknown 并继续 `m_outPlug`。因此非 strict 下“能走通图”不等于“语义已实现”。
2. **形状约束很常见**：许多类只有在 104319 字段/plug/GUID 形状满足时才走对应的显式 handler（例如 `STUStatescriptStateWait` 的 `is_elapsed_wait`、`STU_1F5ED928` 的 `timed_position_duration`、`STU_58E77FC5` 的 `STUConfigVarInt` 范围、`STU_ABEDF4B8` 的可选 plug 形状、各 `STUConfigVarInt`/`STUConfigVarFloat` 常量形状）；不满足时可能回落、报 `UnsupportedField` 或 `UnsupportedState`。
3. **字段驱动不是完整模拟**：`FIELD_DRIVEN_STATES/ACTIONS` 和 `RetailActionBehavior::EntityCommand`、`FieldDrivenState/FieldDrivenAction` 是按字段通用求值/分支/写变量的兜底，不代表已还原该零售类的所有原客户端逻辑。
4. **表达式 opcode 40–45、59**：Rust 快速编译路径与 C++ 反编译器都未处理；若数据包含这些 opcode，编辑器会显示原始字节码回退 `expr[...]`，Rust 求值会走逐字节解释器并报 `UnsupportedOpcode`。
5. **`STUStatescriptStateStack` 提示**：常见字段是 `m_out_Var`、`m_priority`、`m_value`、`m_topSubgraphPlug`、`m_underSubgraphPlug`；运行时按 priority 维护同一变量的栈链接，top 切换会退出旧子图并进入新子图。schema 中当前 VM 源码未引用的字段（如 `m_91FED9B3`）不要仅凭名字推断语义。
6. 本文不替代 [STATE.md](STATE.md)、[ROADMAP.md](ROADMAP.md) 或 [STATESCRIPT_DEVELOPMENT.md](STATESCRIPT_DEVELOPMENT.md) 中的验收/实现状态记录。

---

## 附录 A：`retail_catalog.rs` 特殊类表

### A.1 `SPECIAL_STATES`（61）

| 类名 | `RetailStateBehavior` |
|---|---|
| `STU_026ED8D3` | `HeroOverride` |
| `STU_0A7690BB` | `UxPresenter` |
| `STU_0C4D460C` | `AiTactic` |
| `STU_0E872701` | `AiTactic` |
| `STU_0EFA924A` | `AiTactic` |
| `STU_12F037C4` | `SyncVars` |
| `STU_1B2CD7F2` | `SyncVars` |
| `STU_1B93D61B` | `ModifierLink` |
| `STU_1CBE1CD3` | `AiTactic` |
| `STU_250A27EF` | `SubScript` |
| `STU_25CBEFB0` | `ModifierLink` |
| `STU_274FF373` | `ModifierLink` |
| `STU_2AD65947` | `UxPresenter` |
| `STU_2C18F116` | `AiTactic` |
| `STU_31582392` | `AiTactic` |
| `STU_33E40281` | `AiTactic` |
| `STU_356628FC` | `AiTactic` |
| `STU_35E573E5` | `ModifierLink` |
| `STU_37072672` | `SyncVars` |
| `STU_4988FCB3` | `UxPresenter` |
| `STU_51100004` | `AiTactic` |
| `STU_531AE5E5` | `SubScript` |
| `STU_54274640` | `AiTactic` |
| `STU_5FD84627` | `UxPresenter` |
| `STU_62755D14` | `UxPresenter` |
| `STU_63B7ADFD` | `SyncVars` |
| `STU_6EE84378` | `UxPresenter` |
| `STU_760F68AF` | `AiTactic` |
| `STU_7CB2AE01` | `SpatialModeState` |
| `STU_7E39EDFE` | `LogicalButton` |
| `STU_818FAE46` | `SubScript` |
| `STU_8785E895` | `AiTactic` |
| `STU_880F03B4` | `EffectState` |
| `STU_913C09E4` | `SpatialModeState` |
| `STU_988AAC99` | `AiTactic` |
| `STU_9AE19A4B` | `UxPresenter` |
| `STU_9D8CEE83` | `AiTactic` |
| `STU_A26E172F` | `AiTactic` |
| `STU_A66E6E4B` | `LogicalButton` |
| `STU_AA6ADB38` | `ModifierLink` |
| `STU_AB09B113` | `SyncVars` |
| `STU_AB9B30EF` | `AiTactic` |
| `STU_ABA73F86` | `AiTactic` |
| `STU_ADE0C4CA` | `ModifierLink` |
| `STU_AEBCA9BA` | `SpatialModeState` |
| `STU_B3D53E80` | `UxPresenter` |
| `STU_BF916E6E` | `SyncVars` |
| `STU_C4C4708C` | `UxPresenter` |
| `STU_C4FD6C9D` | `AiTactic` |
| `STU_C72FF969` | `SyncVars` |
| `STU_C806144D` | `UxPresenter` |
| `STU_D70C08E1` | `AiTactic` |
| `STU_D74BF5C8` | `SpatialModeState` |
| `STU_D98C2699` | `AiTactic` |
| `STU_DA41541E` | `AiTactic` |
| `STU_E526E527` | `UxPresenter` |
| `STU_EDA8D10B` | `SpatialModeState` |
| `STU_F1635DF7` | `AiTactic` |
| `STU_F43F04CA` | `ModifierLink` |
| `STU_F60310C1` | `AiTactic` |
| `STU_FFBD7225` | `AiTactic` |

### A.2 `SPECIAL_ACTIONS`（11）

| 类名 | `RetailActionBehavior` | 说明 |
|---|---|---|
| `STU_0B9B1BEA` | `EntityCommand` | 评估目标/队伍/槽位/值等字段，通用命令转发 |
| `STU_0BDBC7B2` | `RemoteSetVar` | 写 `m_value` 到 `m_entity`（或 self）的 `m_out_Var`，见 `run_retail_action` |
| `STU_1470EF32` | `SendGameMessage` | 按 `m_gameMessage` 路由并排队入口消息 |
| `STU_4A4BEDAA` | `EntityCommand` | 评估目标/队伍/槽位/值等字段，通用命令转发 |
| `STU_680F6816` | `EntityCommand` | 评估目标/队伍/槽位/值等字段，通用命令转发 |
| `STU_8F9DAB7E` | `EntityCommand` | 评估目标/队伍/槽位/值等字段，通用命令转发 |
| `STU_BE90513A` | `EntityCommand` | 评估目标/队伍/槽位/值等字段，通用命令转发 |
| `STU_C1561031` | `EntityCommand` | 评估目标/队伍/槽位/值等字段，通用命令转发 |
| `STU_E0687628` | `EffectTrigger` | 按 `m_AC2333F7` / `m_effect` + `m_targets` 发出 contact effect |
| `STU_E4ACD88D` | `EntityCommand` | 评估目标/队伍/槽位/值等字段，通用命令转发 |
| `STU_FC3921B1` | `EntityCommand` | 评估目标/队伍/槽位/值等字段，通用命令转发 |

---

## 附录 B：字段驱动 retail 类（完整列表）

### B.1 `FIELD_DRIVEN_STATES`（235，全部 → `FieldDrivenState`）

| 类名 | 类名 | 类名 | 类名 |
|---|---|---|---|
| `STU_02C1DDC9` | `STU_03426D92` | `STU_064D4DE7` | `STU_06AB2ECE` |
| `STU_083A7613` | `STU_09A38079` | `STU_0B22A48A` | `STU_0D146B78` |
| `STU_0E4B9278` | `STU_0E82BA31` | `STU_0E913A0B` | `STU_0FAD550D` |
| `STU_109D2FB6` | `STU_109F9DE0` | `STU_15497AFF` | `STU_160F2578` |
| `STU_1623C620` | `STU_17CDBE5B` | `STU_194D744E` | `STU_1973FD2E` |
| `STU_1A74D480` | `STU_1CDC2903` | `STU_1E04B9D0` | `STU_20F2BE41` |
| `STU_2107AF60` | `STU_22A41FC8` | `STU_233CCBB6` | `STU_236136A0` |
| `STU_237C535A` | `STU_239B1E64` | `STU_23EE021C` | `STU_2685961F` |
| `STU_26AFE55F` | `STU_26B87F59` | `STU_2822F33B` | `STU_28CE1C0C` |
| `STU_29971B9F` | `STU_2AA4FC1E` | `STU_2D3E64AB` | `STU_2E36F25D` |
| `STU_2F07848F` | `STU_2F0CC570` | `STU_30004D04` | `STU_30667BB6` |
| `STU_31B86E62` | `STU_3201EC4B` | `STU_338EF609` | `STU_346ABAC0` |
| `STU_3587F62D` | `STU_369E8692` | `STU_3BA03E3C` | `STU_3C4ABA2A` |
| `STU_3DC4B3B5` | `STU_3F2E4019` | `STU_3F8F8A30` | `STU_40447ADD` |
| `STU_4219B8FA` | `STU_42623635` | `STU_42C30E4F` | `STU_42C34CF9` |
| `STU_4326B1D9` | `STU_434D6E7F` | `STU_441B50E4` | `STU_44C8FAB7` |
| `STU_44EA779A` | `STU_459580F2` | `STU_474242FA` | `STU_49D35243` |
| `STU_4A664DF7` | `STU_4A67370F` | `STU_4B543F0E` | `STU_4CCB0863` |
| `STU_4EC1CBD9` | `STU_4F33D422` | `STU_501733D7` | `STU_50A4471B` |
| `STU_535F09AC` | `STU_54BBC96C` | `STU_54DEC953` | `STU_55EC7C24` |
| `STU_5671E063` | `STU_5A6F0082` | `STU_5B83CF25` | `STU_5C414402` |
| `STU_5D3D3F51` | `STU_61159CDF` | `STU_62120293` | `STU_6294EAF5` |
| `STU_62E5EE1B` | `STU_63B5FF0B` | `STU_6539A10F` | `STU_67A51ED0` |
| `STU_68788689` | `STU_6A13CBBC` | `STU_6A926B21` | `STU_6ABFF948` |
| `STU_6B68FD65` | `STU_6C945453` | `STU_6CF7D433` | `STU_6D01C0D3` |
| `STU_72035D44` | `STU_72B012B8` | `STU_739A3C1E` | `STU_744BC2A9` |
| `STU_7450D13D` | `STU_75BCC7F3` | `STU_78CD68B3` | `STU_78F71BED` |
| `STU_7A1151E6` | `STU_7B635534` | `STU_7C2E978A` | `STU_7D128945` |
| `STU_7E2CED1D` | `STU_7E9A32C0` | `STU_7EE0D167` | `STU_7EE54AAF` |
| `STU_7F06FF16` | `STU_7F488C3E` | `STU_7F5C3F95` | `STU_7F92205C` |
| `STU_7FAA7B74` | `STU_8205F445` | `STU_82811BF6` | `STU_836806C8` |
| `STU_83AABF12` | `STU_83E28044` | `STU_8476404B` | `STU_84B48F1A` |
| `STU_8665DCB5` | `STU_867D9CB1` | `STU_8839933A` | `STU_8AE03503` |
| `STU_8AEB560C` | `STU_8C4ECC54` | `STU_8CF69C20` | `STU_8E18E35D` |
| `STU_8FD62912` | `STU_911594B2` | `STU_96333BBE` | `STU_967857A2` |
| `STU_96B5129D` | `STU_96F1DBCF` | `STU_96F571ED` | `STU_98C7D67E` |
| `STU_9D36688A` | `STU_9DABFA04` | `STU_9EED9FD8` | `STU_9FC136D7` |
| `STU_A0CB9E6E` | `STU_A1830C5A` | `STU_A2FED3C1` | `STU_A3DC6A25` |
| `STU_A4368A1E` | `STU_A44F340F` | `STU_A486D403` | `STU_A5A26BA2` |
| `STU_A8E9D4FC` | `STU_A980BFA0` | `STU_ABC7061E` | `STU_AC29FFB9` |
| `STU_ACCDE2DA` | `STU_AD4F324E` | `STU_AF6080EA` | `STU_B075CE83` |
| `STU_B0B07014` | `STU_B1E625C8` | `STU_B2B24227` | `STU_B43F4F6C` |
| `STU_B443D58B` | `STU_B6CA503C` | `STU_B8BE7F37` | `STU_BB4E4EC1` |
| `STU_BBC763F9` | `STU_BD55DBE1` | `STU_BD7E14CE` | `STU_BE519AD9` |
| `STU_C3704D59` | `STU_C5AE3090` | `STU_C7CA6ECD` | `STU_CA6C9BEB` |
| `STU_CAA96334` | `STU_CAD56283` | `STU_CB8D36F7` | `STU_CC5AF32A` |
| `STU_CD46AF93` | `STU_CD9F4EA5` | `STU_CE7CF545` | `STU_CF9B25C2` |
| `STU_D040C3EF` | `STU_D06FC89B` | `STU_D0806FE4` | `STU_D1F74E0E` |
| `STU_D2E53215` | `STU_D30D15AC` | `STU_D3DD98CA` | `STU_D3F71FCF` |
| `STU_D40B4D13` | `STU_D4282F72` | `STU_D64C5581` | `STU_D65A9824` |
| `STU_D6A91ABA` | `STU_D9498E7C` | `STU_D9843704` | `STU_DB7F4E37` |
| `STU_DC80F7E6` | `STU_E0079489` | `STU_E14079AA` | `STU_E178B0DC` |
| `STU_E1EB5746` | `STU_E20E50B3` | `STU_E3CEF6B9` | `STU_E5ACB014` |
| `STU_E5DD45F9` | `STU_E71BCE43` | `STU_E88BA88B` | `STU_E8D976BE` |
| `STU_E9B7223A` | `STU_EAA31A76` | `STU_ECAEE401` | `STU_ED09C88C` |
| `STU_ED306913` | `STU_ED66C5C8` | `STU_EE4839A5` | `STU_EF47A28F` |
| `STU_F2C55363` | `STU_F3104738` | `STU_F5917199` | `STU_F5C4CFAA` |
| `STU_F66CEBE4` | `STU_F71A43A7` | `STU_F7216D4F` | `STU_F867AC71` |
| `STU_F89A564A` | `STU_FC802009` | `STU_FE50BBFC` |  |

### B.2 `FIELD_DRIVEN_ACTIONS`（199，全部 → `FieldDrivenAction`）

| 类名 | 类名 | 类名 | 类名 |
|---|---|---|---|
| `STU_00026C38` | `STU_00CAFBCC` | `STU_02AB7D86` | `STU_02FF18E6` |
| `STU_03A312E2` | `STU_04772F44` | `STU_05712979` | `STU_0579AAFB` |
| `STU_07B98AB7` | `STU_091261D3` | `STU_0AC0ED7B` | `STU_0C5DD387` |
| `STU_1105F5F9` | `STU_122B2D47` | `STU_127FEA9B` | `STU_12C1A6E1` |
| `STU_13CC08C9` | `STU_14058E55` | `STU_14081EC4` | `STU_153BE5A3` |
| `STU_1618AB03` | `STU_19A7C487` | `STU_1D177866` | `STU_1E93FE1F` |
| `STU_2312C5C5` | `STU_23321C1D` | `STU_23519EF1` | `STU_2359241E` |
| `STU_26A8F1EE` | `STU_26C14BDD` | `STU_289A0A37` | `STU_29DED34F` |
| `STU_29E64289` | `STU_2ABFDDD4` | `STU_2AC9CCF3` | `STU_2C238626` |
| `STU_2D2F86E2` | `STU_317ECFC6` | `STU_329A38B2` | `STU_34B3026E` |
| `STU_34F21758` | `STU_3618B2A9` | `STU_370ED03B` | `STU_39C45A97` |
| `STU_3BCD4C40` | `STU_3BD1EC99` | `STU_3C1C95C7` | `STU_3CEFDC40` |
| `STU_3D419B63` | `STU_41A88B94` | `STU_42160CA6` | `STU_42578342` |
| `STU_42F803C7` | `STU_47454DD1` | `STU_4823DCB6` | `STU_4844E253` |
| `STU_4A6BECA6` | `STU_4A6C4905` | `STU_4C472894` | `STU_4D89A1EE` |
| `STU_4E7CC1DD` | `STU_4FA10A18` | `STU_517DAF9C` | `STU_528BD450` |
| `STU_5644500F` | `STU_58702BFD` | `STU_589793D5` | `STU_59364DB1` |
| `STU_5A959709` | `STU_5B025A5D` | `STU_5BAB8FC4` | `STU_5BAD5FAD` |
| `STU_5BD33B3B` | `STU_5E019216` | `STU_5F887DF9` | `STU_60672F25` |
| `STU_61975068` | `STU_62F892D4` | `STU_646A8F98` | `STU_6B27224F` |
| `STU_6DC86C75` | `STU_6ED4837F` | `STU_6F58B02E` | `STU_6FCB5BE9` |
| `STU_6FEE499E` | `STU_769EDF95` | `STU_78DD6BC6` | `STU_78FBD28B` |
| `STU_7947FBE4` | `STU_798ACE34` | `STU_7A6D9CA2` | `STU_7C9E828C` |
| `STU_7DA32DA9` | `STU_7EDCBB2C` | `STU_813F1719` | `STU_8176C132` |
| `STU_818C6D11` | `STU_828C2BC4` | `STU_84483288` | `STU_8502CA73` |
| `STU_8512516F` | `STU_85CB0144` | `STU_860D0FD8` | `STU_86A2C83C` |
| `STU_86C4D8A9` | `STU_87A4D26D` | `STU_8917BE8A` | `STU_8A8255AF` |
| `STU_8B1228DD` | `STU_8B2CE6D0` | `STU_8C0297CC` | `STU_8CDECEF3` |
| `STU_8EAF7802` | `STU_8F8A3275` | `STU_90D37478` | `STU_911B8FCF` |
| `STU_91DF8DE4` | `STU_95A0E550` | `STU_99D297FE` | `STU_99ED4486` |
| `STU_9A55225C` | `STU_9B4C6EBC` | `STU_9B6111CE` | `STU_9B8CB349` |
| `STU_9BF16236` | `STU_9CE0DE6A` | `STU_9E3CC091` | `STU_A19D4935` |
| `STU_A26D21AF` | `STU_A2D6C772` | `STU_A2F8FA1F` | `STU_A3EE7E1C` |
| `STU_A5C37F47` | `STU_A7809AAB` | `STU_A789CBC1` | `STU_A7EC5D72` |
| `STU_AD8319A2` | `STU_ADAFD7FF` | `STU_AF5856BE` | `STU_AFC02AA8` |
| `STU_AFF661B4` | `STU_B11945A2` | `STU_B49F8723` | `STU_B7C79A10` |
| `STU_B80EB51C` | `STU_B9ED5196` | `STU_BB4010AD` | `STU_BB44B56E` |
| `STU_BC84D288` | `STU_C0814A64` | `STU_C08D33CE` | `STU_C0CE0087` |
| `STU_C35B2B28` | `STU_C3BF50A1` | `STU_C3E6F225` | `STU_C43F9944` |
| `STU_C521DC6E` | `STU_C5DD163C` | `STU_C69F7E38` | `STU_CA094B19` |
| `STU_CA407C82` | `STU_CF5571C1` | `STU_CFABF346` | `STU_D16A7F27` |
| `STU_D1F94CCE` | `STU_D20703FE` | `STU_D333EE94` | `STU_D3BF7C39` |
| `STU_D49BBD03` | `STU_D584FE3E` | `STU_D6EE5240` | `STU_DA0A88F9` |
| `STU_DC325C52` | `STU_DCD208DD` | `STU_DD194C91` | `STU_DDADAD14` |
| `STU_DE66D3F5` | `STU_E160831C` | `STU_E1789227` | `STU_E2325FEE` |
| `STU_E37955DB` | `STU_E6CA6312` | `STU_E9626A85` | `STU_E9D3031B` |
| `STU_ECE8876F` | `STU_ED3FC4E4` | `STU_EE6508A3` | `STU_EEA6FD79` |
| `STU_F06E752D` | `STU_F1DFD16F` | `STU_F2A52D8C` | `STU_F34FD3D6` |
| `STU_F5EA75DB` | `STU_F9F42280` | `STU_FB3AF2AD` | `STU_FC044112` |
| `STU_FD34921C` | `STU_FD41CB3C` | `STU_FFF26F80` |  |

---

## 附录 C：非 catalog 的显式 STU 类引用索引（328）

> 由生产源码（排除 `tests`/`[cfg(test)]`/`retail_catalog.rs`）静态提取；包含节点类、ConfigVar/plug/字段包装类、组件类等。`文件:行号` 为首次出现位置；完整语义以对应源码为准。

| 类名 | 源码位置（最多列 3 处） |
|---|---|
| `STUCharacterMoverComponent` | `script_init/vm/effects/motion_waves.rs:136` |
| `STUConfigVarBool` | `script_init/shapes/mod.rs:113`, `script_init/shapes/predicates.rs:308`, `script_init/vm/nodes/arrays_entities.rs:96` …(+1) |
| `STUConfigVarContactSet` | `script_graph.rs:206` |
| `STUConfigVarDynamic` | `script_init/shapes/mod.rs:428`, `script_init/shapes/predicates.rs:244` |
| `STUConfigVarExpression` | `script_graph.rs:142`, `script_init/shapes/mod.rs:432`, `script_init/vm/effects/motion_waves.rs:883` …(+1) |
| `STUConfigVarFilter` | `script_graph.rs:241`, `script_init/shapes/mod.rs:63`, `script_init/shapes/predicates.rs:86` |
| `STUConfigVarFloat` | `script_init/shapes/mod.rs:424`, `script_init/shapes/predicates.rs:632`, `script_init/vm/nodes/arrays_entities.rs:98` …(+2) |
| `STUConfigVarGameMessage` | `script_graph.rs:473` |
| `STUConfigVarInt` | `script_init/shapes/mod.rs:233`, `script_init/shapes/predicates.rs:446`, `script_init/vm/nodes/arrays_entities.rs:97` …(+2) |
| `STUConfigVarLogicalButton` | `script_graph.rs:1277`, `script_init/vm/nodes/arrays_entities.rs:99` |
| `STUStatescriptActionCreateEntity` | `script_init/vm/nodes/mod.rs:264` |
| `STUStatescriptActionCriteria` | `script_init/vm/nodes/mod.rs:1075` |
| `STUStatescriptActionEffect` | `script_init/vm/nodes/mod.rs:587` |
| `STUStatescriptActionPlayScript` | `script_init/vm/nodes/mod.rs:485` |
| `STUStatescriptActionSendGameMessage` | `script_graph.rs:1064`, `script_init/component_ops.rs:761`, `script_init/vm/nodes/mod.rs:692` |
| `STUStatescriptActionSetVar` | `script_init/shapes/mod.rs:42`, `script_init/vm/nodes/mod.rs:80` |
| `STUStatescriptActionSwitch` | `script_init/vm/nodes/mod.rs:1323` |
| `STUStatescriptEntry` | `script_init/shapes/mod.rs:102` |
| `STUStatescriptEntryGameMessage` | `script_graph.rs:484` |
| `STUStatescriptForCodeValue` | `script_init/shapes/predicates.rs:297` |
| `STUStatescriptInputPlug` | `script_init/shapes/mod.rs:320`, `script_init/shapes/predicates.rs:144`, `script_init/vm/nodes/mod.rs:826` |
| `STUStatescriptModifyHealth` | `script_init/shapes/mod.rs:281` |
| `STUStatescriptModifyHealthKnockbackRing` | `script_init/knockback.rs:49` |
| `STUStatescriptModifyHealthTag` | `script_init/shapes/mod.rs:380` |
| `STUStatescriptOutputPlug` | `script_init/shapes/mod.rs:324`, `script_init/shapes/predicates.rs:98`, `script_init/vm/nodes/mod.rs:827` …(+1) |
| `STUStatescriptRemoteSyncVar` | `script_graph.rs:179`, `script_init/shapes/mod.rs:723` |
| `STUStatescriptSchema` | `script_init/vm/messaging.rs:412`, `script_init/vm.rs:211` |
| `STUStatescriptState` | `script_graph.rs:915`, `script_init/vm/nodes/begin_state.rs:240` |
| `STUStatescriptStateAbility` | `script_init/vm/eval_routing.rs:428`, `script_init/vm/nodes/begin_state.rs:166`, `script_init/vm.rs:393` |
| `STUStatescriptStateAnim` | `script_init/vm/nodes/begin_state.rs:647` |
| `STUStatescriptStateAnimatedCamera` | `script_init/vm/nodes/begin_state.rs:276` |
| `STUStatescriptStateBlinkEffect` | `script_init/vm/nodes/begin_state.rs:935` |
| `STUStatescriptStateBooleanSwitch` | `script_init/vm/nodes/begin_state.rs:502` |
| `STUStatescriptStateChaseVar` | `script_init/vm/nodes/begin_state.rs:807` |
| `STUStatescriptStateCombatModFilter` | `script_init/vm/nodes/begin_state.rs:425` |
| `STUStatescriptStateCosmeticEntity` | `script_init/vm/nodes/begin_state.rs:806` |
| `STUStatescriptStateCreateEntity` | `script_init/vm/nodes/begin_state.rs:224` |
| `STUStatescriptStateDataFlowMapping` | `script_init/vm/effects/weapons_stacks.rs:611`, `script_init/vm/nodes/begin_state.rs:248` |
| `STUStatescriptStateDeflectProjectiles` | `script_init/vm/nodes/begin_state.rs:893` |
| `STUStatescriptStateGameMessageEntry` | `script_init/vm/nodes/begin_state.rs:511` |
| `STUStatescriptStateGamePadVibration` | `script_init/vm/nodes/begin_state.rs:509` |
| `STUStatescriptStateHealthPool` | `script_init/vm/nodes/begin_state.rs:472` |
| `STUStatescriptStateLogicalButton` | `script_graph.rs:955`, `script_init/vm/nodes/begin_state.rs:146`, `script_init/vm.rs:398` |
| `STUStatescriptStateModifyHealth` | `script_init/vm/contact_combat.rs:24`, `script_init/vm/nodes/begin_activate.rs:180`, `script_init/vm/nodes/begin_state.rs:691` |
| `STUStatescriptStateMoveTo` | `script_init/vm/nodes/begin_state.rs:539` |
| `STUStatescriptStatePet` | `script_init/vm/nodes/begin_state.rs:891` |
| `STUStatescriptStatePhysicsExplosion` | `script_init/vm/nodes/begin_state.rs:574` |
| `STUStatescriptStateRayCast` | `script_init/vm/nodes/begin_activate.rs:206`, `script_init/vm/nodes/begin_state.rs:914` |
| `STUStatescriptStateShockwave` | `script_init/vm/nodes/begin_state.rs:520` |
| `STUStatescriptStateStack` | `script_init/vm/effects/weapons_stacks.rs:611`, `script_init/vm/nodes/begin_state.rs:157` |
| `STUStatescriptStateSubScript` | `script_init/vm/nodes/begin_state.rs:510` |
| `STUStatescriptStateTrackRay` | `script_graph.rs:237`, `script_init/vm/nodes/begin_state.rs:754` |
| `STUStatescriptStateTrackTargets` | `script_graph.rs:535`, `script_init/vm/nodes/begin_state.rs:655` |
| `STUStatescriptStateUXPresenter` | `script_init/vm/nodes/begin_state.rs:250` |
| `STUStatescriptStateWait` | `script_init/vm/nodes/begin_state.rs:517` |
| `STUStatescriptStateWeaponVolley` | `script_init/vm/nodes/begin_state.rs:848` |
| `STUTip` | `script_init/vm/nodes/begin_state.rs:386` |
| `STU_008D30B1` | `script_init/vm/nodes/mod.rs:671` |
| `STU_01178155` | `script_init/vm/eval_routing.rs:397`, `script_init/vm/nodes/begin_state.rs:508` |
| `STU_064A9E0D` | `script_init/vm/nodes/mod.rs:311` |
| `STU_06610EBC` | `script_init/shapes/predicates.rs:443`, `script_init/vm/effects/mod.rs:137`, `script_init/vm/nodes/arrays_entities.rs:62` |
| `STU_066B4605` | `script_init/vm/nodes/begin_activate.rs:176`, `script_init/vm/nodes/begin_state.rs:470` |
| `STU_08D6BA6E` | `script_init/vm/nodes/mod.rs:435` |
| `STU_09F9B1FE` | `script_init/vm/effects/motion_waves.rs:38`, `script_init/vm/nodes/begin_activate.rs:386` |
| `STU_0A6BE10E` | `script_init/vm/nodes/begin_state.rs:846` |
| `STU_0AC15F78` | `script_init/vm/nodes/begin_state.rs:227` |
| `STU_0B0BABC6` | `script_init/vm/nodes/mod.rs:427` |
| `STU_0C3A5D53` | `script_init/vm/nodes/begin_state.rs:241` |
| `STU_0DB9E66B` | `script_init/shapes/predicates.rs:216`, `script_init/vm/nodes/begin_state.rs:958` |
| `STU_0F647E55` | `script_init/vm/nodes/mod.rs:452` |
| `STU_0FC6DAEA` | `script_init/vm/nodes/mod.rs:806` |
| `STU_100EF8C2` | `script_init/vm/nodes/actions.rs:112`, `script_init/vm/nodes/mod.rs:749` |
| `STU_105E1BCC` | `script_init/vm/messaging.rs:140` |
| `STU_1113EBD5` | `script_init/vm/eval_routing.rs:446` |
| `STU_12F5D52D` | `script_init/vm/nodes/mod.rs:1157` |
| `STU_1308AA6A` | `script_init/vm/nodes/actions.rs:59` |
| `STU_14611C1B` | `script_init/shapes/predicates.rs:230` |
| `STU_147B34C6` | `script_init/vm/nodes/mod.rs:443` |
| `STU_15F1260F` | `script_init/vm/nodes/begin_state.rs:952` |
| `STU_187D5125` | `script_init/vm/nodes/mod.rs:610` |
| `STU_1C2CC6D5` | `script_init/vm/nodes/mod.rs:486` |
| `STU_1CCEA5F7` | `script_init/shapes/mod.rs:321` |
| `STU_1D719351` | `script_init/shapes/predicates.rs:54`, `script_init/vm/nodes/begin_activate.rs:462` |
| `STU_1E0773EB` | `script_init/vm/nodes/begin_state.rs:940` |
| `STU_1E356736` | `script_init/vm/nodes/begin_state.rs:930` |
| `STU_1F2DB0E9` | `script_init/vm/nodes/mod.rs:671` |
| `STU_1F5ED928` | `script_init/shapes/mod.rs:747`, `script_init/vm/nodes/begin_state.rs:501` |
| `STU_1FF67CA6` | `script_init/voice.rs:384` |
| `STU_200B27C5` | `script_init/shapes/predicates.rs:217` |
| `STU_20DB8AB5` | `script_graph.rs:547` |
| `STU_20E18047` | `script_init/shapes/predicates.rs:153`, `script_init/vm/nodes/actions.rs:68` |
| `STU_21A13145` | `script_graph.rs:541` |
| `STU_2200A66D` | `script_init/shapes/mod.rs:795` |
| `STU_22926252` | `script_init/vm/nodes/mod.rs:1131` |
| `STU_239B571E` | `script_init/vm/effects/weapons_stacks.rs:367` |
| `STU_23A00A53` | `script_graph.rs:202`, `script_init/vm/nodes/begin_state.rs:682` |
| `STU_295D117D` | `script_init/voice.rs:391` |
| `STU_2977339D` | `script_init/shapes/mod.rs:44` |
| `STU_297E1A30` | `script_init/vm/nodes/arrays_entities.rs:101` |
| `STU_29C4C486` | `script_init/vm/transitions.rs:935` |
| `STU_2D5C4AF5` | `script_init/vm/nodes/begin_state.rs:953` |
| `STU_2F4E2E3F` | `script_init/vm/nodes/begin_activate.rs:484`, `script_init/vm/nodes/begin_state.rs:831` |
| `STU_309B0570` | `script_init/shapes/mod.rs:795` |
| `STU_310D6529` | `script_init/voice.rs:385` |
| `STU_316CFEF2` | `script_init/vm/nodes/begin_state.rs:167` |
| `STU_3218BAEB` | `script_init/vm/nodes/actions.rs:122` |
| `STU_3387AB5D` | `script_init/shapes/mod.rs:30`, `script_init/vm/nodes/mod.rs:1186` |
| `STU_33A46033` | `script_init/shapes/mod.rs:135`, `script_init/vm/nodes/begin_state.rs:314` |
| `STU_353AF1A9` | `script_init/vm/nodes/begin_state.rs:959` |
| `STU_3716E1D4` | `script_init/vm/nodes/begin_state.rs:917` |
| `STU_37D754C8` | `script_init/vm/nodes/begin_state.rs:510`, `script_init/vm/transitions.rs:934` |
| `STU_37F20D24` | `script_init/voice.rs:386` |
| `STU_38EE1100` | `script_init/vm/nodes/begin_state.rs:771` |
| `STU_3A276B3A` | `script_init/vm/nodes/mod.rs:628` |
| `STU_3BC72DE1` | `script_init/vm/nodes/begin_state.rs:628` |
| `STU_3E5D9838` | `script_init/vm/nodes/actions.rs:122` |
| `STU_404DE6D3` | `script_graph.rs:246` |
| `STU_40E05F6B` | `script_init/vm/nodes/begin_state.rs:433` |
| `STU_41484EE1` | `script_init/vm/effects/placement_cast.rs:88`, `script_init/vm/nodes/begin_state.rs:932` |
| `STU_41B3FC2B` | `script_init/vm/nodes/begin_state.rs:911` |
| `STU_431F3FCC` | `script_init/vm/nodes/begin_state.rs:736` |
| `STU_43994F1B` | `script_init/shapes/mod.rs:157`, `script_init/vm/nodes/begin_state.rs:309` |
| `STU_43B63AD0` | `script_init/vm/nodes/mod.rs:905` |
| `STU_43DB06B1` | `script_init/vm/nodes/begin_state.rs:932` |
| `STU_4531992F` | `script_init/shapes/predicates.rs:228` |
| `STU_45D3C742` | `script_init/vm/nodes/begin_state.rs:916` |
| `STU_4635C5E2` | `script_init/shapes/predicates.rs:178`, `script_init/vm/nodes/actions.rs:23` |
| `STU_473549CA` | `script_init/vm/effects/tracking_ai.rs:441`, `script_init/vm/nodes/begin_state.rs:461` |
| `STU_4773DA56` | `script_init/vm/nodes/begin_state.rs:926` |
| `STU_49FE0019` | `script_init/vm/nodes/begin_state.rs:244` |
| `STU_4A101787` | `script_init/voice.rs:387` |
| `STU_4BBC5D09` | `script_init/vm/nodes/begin_state.rs:526` |
| `STU_4BD2E886` | `script_init/vm/nodes/begin_state.rs:828` |
| `STU_4BD39CFD` | `script_init/shapes/predicates.rs:436` |
| `STU_4C3509FB` | `script_init/vm/nodes/mod.rs:484` |
| `STU_4C96470A` | `script_init/vm/nodes/begin_state.rs:522` |
| `STU_4CB0950F` | `script_init/vm/effects/motion_waves.rs:33` |
| `STU_4D076571` | `script_init/vm/nodes/begin_state.rs:918` |
| `STU_4DCDA966` | `script_init/vm/nodes/begin_state.rs:948` |
| `STU_4E2BCAAB` | `script_init/vm/nodes/mod.rs:1284` |
| `STU_51BBFB1B` | `script_init/vm/nodes/begin_state.rs:917` |
| `STU_523EE38D` | `script_init/vm/nodes/mod.rs:278` |
| `STU_531AA630` | `script_init/shapes/predicates.rs:233` |
| `STU_545AB3B8` | `script_init/vm/nodes/mod.rs:1117` |
| `STU_54A1A6B6` | `script_init/vm/nodes/begin_state.rs:928` |
| `STU_54FEB21C` | `script_init/shapes/predicates.rs:628`, `script_init/vm/nodes/begin_activate.rs:529`, `script_init/vm/nodes/begin_state.rs:566` |
| `STU_550D0C5C` | `script_init/vm/nodes/begin_state.rs:913` |
| `STU_55F72184` | `script_init/shapes/predicates.rs:219` |
| `STU_56DEE1BB` | `script_init/vm/effects/motion_waves.rs:35` |
| `STU_571CC72E` | `script_init/shapes/mod.rs:102` |
| `STU_57692020` | `script_init/vm/nodes/mod.rs:699` |
| `STU_57BDCAB6` | `script_init/vm/nodes/begin_state.rs:936` |
| `STU_582E0D5F` | `script_init/vm/nodes/begin_state.rs:924` |
| `STU_58E77FC5` | `script_init/vm/nodes/begin_state.rs:254` |
| `STU_5AFB02C7` | `script_init/vm/nodes/begin_state.rs:915` |
| `STU_5E805B5A` | `script_init/vm/eval_routing.rs:422`, `script_init/vm/nodes/begin_state.rs:845` |
| `STU_5EAA04BB` | `script_init/vm/nodes/actions.rs:122` |
| `STU_600E3C59` | `script_init/vm/effects/mod.rs:222`, `script_init/vm/nodes/begin_state.rs:464` |
| `STU_6154B909` | `script_init/vm/effects/kinematics_status.rs:587`, `script_init/vm/nodes/begin_state.rs:930` |
| `STU_61FE0F01` | `script_init/vm/nodes/begin_state.rs:915` |
| `STU_621AF478` | `script_init/vm/nodes/mod.rs:671` |
| `STU_631D36C3` | `script_init/vm/nodes/mod.rs:1109` |
| `STU_632B74B9` | `script_init/shapes/predicates.rs:221` |
| `STU_6364CD4F` | `script_init/vm/transitions.rs:948` |
| `STU_63D801B1` | `script_init/vm/nodes/begin_state.rs:243` |
| `STU_64CFBC4E` | `script_init/vm/nodes/begin_state.rs:947` |
| `STU_691BFA55` | `script_init/vm/nodes/begin_state.rs:681` |
| `STU_6A6BBB8D` | `script_init/shapes/predicates.rs:231` |
| `STU_6C7C71D8` | `script_init/vm/effects/placement_cast.rs:44`, `script_init/vm/nodes/begin_state.rs:932` |
| `STU_6CC90892` | `script_init/vm/nodes/begin_state.rs:422` |
| `STU_6E18DEA0` | `script_init/vm/nodes/actions.rs:123`, `script_init/vm/nodes/mod.rs:265` |
| `STU_6E5C5F66` | `script_init/vm/nodes/mod.rs:1105` |
| `STU_7106C356` | `script_init/vm/nodes/mod.rs:1080` |
| `STU_71A87E92` | `script_init/shapes/mod.rs:780` |
| `STU_71FE9852` | `script_init/vm/nodes/mod.rs:1109` |
| `STU_724DFBC6` | `script_init/shapes/predicates.rs:224` |
| `STU_72DDE005` | `script_init/vm/nodes/begin_state.rs:915` |
| `STU_746F8777` | `script_init/vm/effects/kinematics_status.rs:905`, `script_init/vm/nodes/begin_state.rs:935` |
| `STU_748FC65A` | `script_init/vm/nodes/actions.rs:50`, `script_init/vm/nodes/mod.rs:988` |
| `STU_74B41EA0` | `script_init/vm/nodes/actions.rs:121` |
| `STU_757BBC46` | `script_init/vm/nodes/begin_state.rs:942` |
| `STU_75C1D62C` | `script_init/vm/nodes/begin_state.rs:939` |
| `STU_75D1C308` | `script_init/vm/nodes/begin_state.rs:617` |
| `STU_75DE77A6` | `script_init/vm/nodes/begin_state.rs:917` |
| `STU_76F3EAEF` | `script_init/shapes/predicates.rs:234` |
| `STU_774760EA` | `script_init/vm/nodes/begin_state.rs:269` |
| `STU_77990ED7` | `script_init/vm/messaging.rs:412`, `script_init/vm.rs:211` |
| `STU_77E13026` | `script_init/vm/nodes/begin_state.rs:808` |
| `STU_798B41F4` | `script_init/vm/nodes/begin_state.rs:907` |
| `STU_7B9E8909` | `script_init/vm/eval_routing.rs:410`, `script_init/vm/nodes/begin_state.rs:392` |
| `STU_7BE6D76D` | `script_init/shapes/mod.rs:248` |
| `STU_7CA2FBAF` | `script_init/vm/nodes/begin_state.rs:681` |
| `STU_7D71FDF3` | `script_init/vm/nodes/begin_state.rs:941` |
| `STU_7DEB522D` | `script_init/vm/nodes/mod.rs:1186`, `script_init/vm.rs:431` |
| `STU_7EBA8E5E` | `script_init/vm/nodes/actions.rs:123` |
| `STU_7F6B4BDE` | `script_init/shapes/mod.rs:31` |
| `STU_821116A6` | `script_init/vm/nodes/mod.rs:1169` |
| `STU_85124386` | `script_init/vm/effects/kinematics_status.rs:395`, `script_init/vm/nodes/begin_state.rs:915` |
| `STU_85438EDF` | `script_init/vm/nodes/actions.rs:123` |
| `STU_861D9015` | `script_init/vm/nodes/begin_state.rs:521` |
| `STU_875C9635` | `script_init/vm/nodes/begin_state.rs:949` |
| `STU_87621906` | `script_init/shapes/predicates.rs:215` |
| `STU_88DE7AD3` | `script_init/vm/nodes/mod.rs:447` |
| `STU_8A491388` | `script_init/vm/effects/mod.rs:180` |
| `STU_8A7E9DA8` | `script_init/vm/messaging.rs:697` |
| `STU_8B4B379C` | `script_init/vm/nodes/begin_state.rs:908` |
| `STU_8CBDD81C` | `script_graph.rs:239` |
| `STU_9028E035` | `script_init/shapes/mod.rs:106`, `script_init/vm/nodes/begin_state.rs:309` |
| `STU_904BFCEC` | `script_init/shapes/mod.rs:327`, `script_init/shapes/predicates.rs:258` |
| `STU_90C3BCEA` | `script_init/vm/nodes/begin_state.rs:247` |
| `STU_9163D489` | `script_init/vm/nodes/begin_state.rs:918` |
| `STU_918B3FA9` | `script_init/shapes/predicates.rs:232` |
| `STU_919FD47C` | `script_graph.rs:142`, `script_init/shapes/mod.rs:432`, `script_init/vm/nodes/mod.rs:1083` |
| `STU_91EF24A9` | `script_init/vm/nodes/begin_state.rs:601` |
| `STU_92ED01D0` | `script_init/vm/effects/motion_waves.rs:1147`, `script_init/vm/nodes/begin_state.rs:907` |
| `STU_93088159` | `script_init/shapes/predicates.rs:225` |
| `STU_93B8758C` | `script_init/shapes/mod.rs:157`, `script_init/vm/nodes/begin_state.rs:309` |
| `STU_93DCDDFD` | `script_init/shapes/mod.rs:52` |
| `STU_94771561` | `script_init/vm/nodes/mod.rs:1109` |
| `STU_94DAAA8C` | `script_init/vm/nodes/begin_state.rs:944` |
| `STU_95A10547` | `script_init/vm/nodes/actions.rs:32`, `script_init/vm/nodes/mod.rs:988` |
| `STU_96DB5529` | `script_init/vm/nodes/begin_state.rs:917` |
| `STU_9700865B` | `script_init/vm/nodes/begin_state.rs:940` |
| `STU_97B1B3EC` | `script_init/vm/nodes/begin_state.rs:460` |
| `STU_9932D728` | `script_init/vm/effects/kinematics_status.rs:364`, `script_init/vm/nodes/begin_state.rs:806` |
| `STU_9935FBC8` | `script_init/shapes/mod.rs:140`, `script_init/vm/nodes/begin_state.rs:335`, `script_init/vm/switches_lifecycle.rs:388` …(+1) |
| `STU_9AF0FA80` | `script_init/shapes/predicates.rs:177`, `script_init/vm/nodes/actions.rs:41` |
| `STU_9B213168` | `script_init/shapes/predicates.rs:4` |
| `STU_9C9A422A` | `script_init/vm/nodes/begin_state.rs:616` |
| `STU_9D4A25D1` | `script_init/vm/nodes/actions.rs:123` |
| `STU_9D7BF987` | `script_init/vm/nodes/begin_state.rs:245` |
| `STU_9DB46B98` | `script_init/vm/messaging.rs:111` |
| `STU_9E9028E6` | `script_graph.rs:238` |
| `STU_9F3FE778` | `script_init/vm/nodes/actions.rs:117`, `script_init/vm/nodes/mod.rs:815` |
| `STU_A103C85E` | `script_init/vm/nodes/begin_state.rs:950` |
| `STU_A1DF3B2D` | `script_init/vm/nodes/actions.rs:121` |
| `STU_A3DEF368` | `script_init/shapes/predicates.rs:43`, `script_init/vm/nodes/mod.rs:774`, `script_init/voice.rs:389` |
| `STU_A6F5A33A` | `script_init/vm/nodes/begin_state.rs:951` |
| `STU_A77AC2AC` | `script_init/voice.rs:388` |
| `STU_A807207A` | `script_init/vm/nodes/mod.rs:370` |
| `STU_A875CA49` | `script_init/shapes/mod.rs:156`, `script_init/vm/nodes/begin_state.rs:309`, `script_init/vm/transitions.rs:583` |
| `STU_A90C5991` | `script_init/vm/nodes/actions.rs:121` |
| `STU_A97E6999` | `script_init/vm/nodes/begin_state.rs:157` |
| `STU_A9C4FF83` | `script_init/vm/nodes/begin_state.rs:906` |
| `STU_ABEDF4B8` | `script_init/vm/nodes/begin_state.rs:266` |
| `STU_AF1A4047` | `script_init/shapes/predicates.rs:218` |
| `STU_AFBB59E9` | `script_init/vm/nodes/mod.rs:319` |
| `STU_B17E88C9` | `script_init/shapes/predicates.rs:227` |
| `STU_B1FA9C2A` | `script_init/vm/nodes/begin_state.rs:242` |
| `STU_B40ACFBA` | `script_init/vm/effects/tracking_ai.rs:398` |
| `STU_B4CD94F4` | `script_init/vm/nodes/begin_state.rs:246` |
| `STU_B591EBFE` | `script_init/vm/nodes/begin_state.rs:503` |
| `STU_B5A0CAF0` | `script_graph.rs:205`, `script_init/shapes/mod.rs:32`, `script_init/shapes/predicates.rs:24` …(+4) |
| `STU_B5C87F3D` | `script_init/vm/effects/kinematics_status.rs:159`, `script_init/vm/nodes/begin_state.rs:411` |
| `STU_B61E6681` | `script_init/vm/effects/mod.rs:213`, `script_init/vm/nodes/begin_state.rs:464` |
| `STU_B63ECEB8` | `script_init/vm/nodes/begin_state.rs:938` |
| `STU_B6E3C77D` | `script_init/vm/nodes/mod.rs:418` |
| `STU_B7D2C9C0` | `script_init/vm/nodes/begin_state.rs:488` |
| `STU_B9898052` | `script_init/vm/nodes/begin_state.rs:648` |
| `STU_BA2FCDEB` | `script_init/vm/nodes/begin_state.rs:844` |
| `STU_BA4C2296` | `script_init/vm/nodes/begin_state.rs:763` |
| `STU_BB4AC733` | `script_init/vm/messaging.rs:470`, `script_init/vm/nodes/mod.rs:87` |
| `STU_BC5E4622` | `script_init/vm/nodes/mod.rs:571` |
| `STU_BD02E168` | `script_init/vm/nodes/begin_state.rs:357` |
| `STU_BD6CC023` | `script_init/vm/nodes/arrays_entities.rs:100` |
| `STU_BEAB146F` | `script_init/vm/nodes/begin_state.rs:918` |
| `STU_C168636D` | `script_init/vm/nodes/begin_state.rs:927` |
| `STU_C18969E1` | `script_init/vm/nodes/begin_state.rs:913` |
| `STU_C1BA7545` | `script_init/vm/nodes/begin_state.rs:923` |
| `STU_C3CA88AA` | `script_init/vm/nodes/begin_state.rs:932` |
| `STU_C537444C` | `script_init/vm/nodes/begin_state.rs:912` |
| `STU_C5D842D8` | `script_init/vm/nodes/begin_state.rs:937` |
| `STU_C61711C8` | `script_init/vm/effects/motion_waves.rs:36` |
| `STU_CA861E44` | `script_init/vm/nodes/begin_activate.rs:534`, `script_init/vm/nodes/begin_state.rs:957` |
| `STU_CAE23847` | `script_init/vm/nodes/mod.rs:627` |
| `STU_CB4905E9` | `script_init/vm/nodes/begin_state.rs:825` |
| `STU_CB6C0ED7` | `script_init/vm/nodes/begin_state.rs:940` |
| `STU_CBE8BDAA` | `script_init/vm/nodes/arrays_entities.rs:201`, `script_init/vm/nodes/mod.rs:484` |
| `STU_CC53F52B` | `script_init/shapes/mod.rs:247` |
| `STU_CEBDAF17` | `script_init/vm/nodes/mod.rs:840` |
| `STU_CF8C7CC5` | `script_init/vm/nodes/begin_state.rs:461` |
| `STU_CF950CB5` | `script_init/vm/nodes/begin_state.rs:910` |
| `STU_CFA338CB` | `script_init/vm/effects/mod.rs:214`, `script_init/vm/nodes/begin_state.rs:464` |
| `STU_CFCE55DC` | `script_init/vm/nodes/mod.rs:388` |
| `STU_D07EBF01` | `script_init/vm/nodes/begin_state.rs:915` |
| `STU_D087B558` | `script_init/vm/nodes/mod.rs:1043` |
| `STU_D09BD154` | `script_init/vm/nodes/begin_state.rs:931` |
| `STU_D137ECA0` | `script_init/vm/nodes/mod.rs:644` |
| `STU_D1BF5FA6` | `script_init/vm/nodes/begin_state.rs:917` |
| `STU_D1D0DED6` | `script_init/vm/nodes/begin_state.rs:954` |
| `STU_D3685C04` | `script_init/voice.rs:695` |
| `STU_D38D0035` | `script_init/vm/nodes/mod.rs:1105` |
| `STU_D3CDCF04` | `script_init/shapes/predicates.rs:222` |
| `STU_D3EB8D87` | `script_init/voice.rs:392` |
| `STU_D52B9026` | `script_init/shapes/predicates.rs:223` |
| `STU_D6EB7F8D` | `script_init/vm/nodes/actions.rs:121` |
| `STU_D74D4F47` | `script_init/vm/nodes/begin_state.rs:591` |
| `STU_D75CDECC` | `script_init/vm/nodes/begin_state.rs:946` |
| `STU_D7F9E1C3` | `script_graph.rs:258` |
| `STU_D8CC6B10` | `script_init/vm/effects/motion_waves.rs:34` |
| `STU_DA54F8F7` | `script_init/vm/nodes/mod.rs:510` |
| `STU_DA98CA6D` | `script_init/shapes/mod.rs:322` |
| `STU_DB742151` | `script_init/vm/effects/tracking_ai.rs:635`, `script_init/voice.rs:390` |
| `STU_DC33334B` | `script_init/vm/nodes/actions.rs:122` |
| `STU_DEBD057B` | `script_init/vm/nodes/begin_state.rs:507` |
| `STU_E0D2F3AA` | `script_init/shapes/predicates.rs:226` |
| `STU_E13B30A8` | `script_init/vm/nodes/begin_state.rs:249` |
| `STU_E3C424E1` | `script_init/vm/effects/kinematics_status.rs:446`, `script_init/vm/nodes/begin_state.rs:918` |
| `STU_E4A30BCF` | `script_init/vm/nodes/begin_state.rs:149` |
| `STU_E56BA8D8` | `script_init/vm/nodes/begin_state.rs:489` |
| `STU_E5D454BA` | `script_init/vm/effects/mod.rs:614` |
| `STU_E7579408` | `script_init/vm/nodes/mod.rs:1083` |
| `STU_E834E718` | `script_init/shapes/predicates.rs:220` |
| `STU_E9485CAF` | `script_init/vm/nodes/begin_state.rs:253` |
| `STU_E9694EFD` | `script_init/vm/nodes/mod.rs:1127` |
| `STU_EC4841E7` | `script_init/vm/nodes/actions.rs:59` |
| `STU_ED2B22BD` | `script_init/vm/effects/motion_waves.rs:130` |
| `STU_EF4C12FB` | `script_init/vm/nodes/begin_state.rs:929` |
| `STU_F197CFBF` | `script_init/vm/effects/motion_waves.rs:37` |
| `STU_F4BBA185` | `script_init/shapes/predicates.rs:229` |
| `STU_F5A99B2A` | `script_init/vm/nodes/begin_state.rs:377` |
| `STU_F7262B36` | `script_init/shapes/mod.rs:39` |
| `STU_FA98335E` | `script_init/vm/nodes/begin_state.rs:945` |
| `STU_FAC489FF` | `script_init/vm/nodes/begin_state.rs:936` |
| `STU_FBFF5DE7` | `script_init/vm/nodes/begin_state.rs:925` |
| `STU_FC16FF45` | `script_init/vm/nodes/begin_state.rs:463` |
| `STU_FEDD683C` | `script_init/shapes/predicates.rs:328` |
| `STU_FF3471E9` | `script_init/vm/nodes/mod.rs:917` |
