# 分诊标签

技能用五个标准角色描述分诊状态；本表把角色映射到本仓库 GitHub 上实际存在的标签（五个标签都已建好，字符串与角色名相同）。

| 技能中的角色 | 本仓库标签 | 含义 |
| --- | --- | --- |
| `needs-triage` | `needs-triage` | 待分诊，维护者还没评估 |
| `needs-info` | `needs-info` | 缺信息，等报告者补充 → 看板「待确认」 |
| `ready-for-agent` | `ready-for-agent` | 已说清楚，可交给 agent 做 |
| `ready-for-human` | `ready-for-human` | 等用户处理 → 看板「待确认」 |
| `wontfix` | `wontfix` | 不做 |

技能提到某个角色（如 "apply the AFK-ready triage label"）时，用右列字符串。仓库另有 `needs-device-test`（合并前需用户真机验证）、`on-hold`（暂停）等本地标签，分诊时沿用，不另造同义标签。
