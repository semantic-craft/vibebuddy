# Sonori Phone API v1（文档契约，供 mock）

2026-10-14；依据 [phone.md](phone.md)。本里程碑只定义契约，不实现监听器、不开放端口、不注册或发送实际 APNs。手机只读额度与事情进度；唯一可写资源是本机手机的推送关注设置与配对注册，不能审批、运行任务或追加指令。

## 连接、配对与撤销

- 数据 API 仅在用户启用后的局域网 `https://host:port` 上提供。无自建云端、中转、账号或分析服务，不支持公网暴露／端口映射。所有 v1 API 均返回 `Cache-Control: no-store`，UTF-8 JSON；时间为 RFC 3339 UTC。
- 扫码 URL：`sonori://pair?host=&port=&code=&fp=`。各值 URL 编码；host 仅局域网主机名或 IP、禁止路径/用户信息/片段，port 为 1–65535。`fp` 是 Mac 当前 TLS 证书 DER 的 SHA-256（64 位小写十六进制）。禁止 HTTP 降级、跨主机重定向、忽略 TLS 错误。首次连接先比较二维码指纹再发送配对码；以后固定该指纹，变更必须在 Mac 明示后重新扫码。
- Mac 用户主动打开配对页生成 256 位随机一次性码，120 秒有效、最多 5 次失败尝试即作废；新码取代旧码。二维码是本地可见凭证，不写日志、剪贴板或分析。每 IP 每分钟最多 5 次配对，超限 429。
- `POST /v1/pair` 是唯一不带 Bearer 的接口。手机提交 `code`、`deviceName`、`apnsToken`（尚无通知权限可为 null）和 `apnsEnvironment`。Mac 原子消费一次性码，为每台设备签发独立的 256 位随机长期 token，返回 201；并发兑换只有一个成功。网络丢失后禁止重放已消费码，需重新扫码。
- 长期 token 无自动过期，手机保存在本机 Keychain（ThisDeviceOnly），Mac 只保存带服务端密钥的 token 摘要、设备 ID 和撤销状态；请求使用 `Authorization: Bearer <token>`。不把 token 放 URL。Mac「已配对设备」逐设备撤销立即生效；撤销后 401 TOKEN_REVOKED，手机停止轮询并提示重新配对。更换设备或 token 泄露走撤销+重新配对。APNs token 更新通过 Mac 的该设备条目生成绑定此 deviceId 的新一次性码；兑换时原子替换 APNs 注册和长期 token、撤销旧 token。普通新设备配对不能按 deviceName 猜测合并。没有增加手机业务操作端点。
- APNs 是 **Apple 推送服务**，需要 Mac 与 Apple 服务联网、手机已注册且有通知权限；不是离线 LAN 推送。这里“无云端”是无自建中转。Mac 使用用户自己的 APNs key，私钥永不下发手机。手机离开局域网仍可能收到 Apple 通知，但不能据此声称能读取 Mac 的最新数据。Time Sensitive 能否显示受 iOS 权限和系统设置控制，产品不能绕过。

## 端点

| 请求 | 成功响应 | 语义 |
|---|---|---|
| POST /v1/pair | 201 PairResponse | 上述一次性配对；PairRequest |
| GET /v1/quota | 200 Quota[] | 按 provider + account 唯一，未读到的余额/重置时间为 null，不当成 0 |
| GET /v1/goals?since= | 200 GoalPage | 首次不传 since；后续传上次 nextSince 不透明游标。单页最多 200，hasMore 时立即用 nextSince 继续；无重复遗漏的服务端快照边界 |
| GET /v1/goals/{id} | 200 GoalDetail | 含完整 timeline、attachments；未知/已清理 ID 为 404 |
| GET /v1/push-settings | 200 PushSettings | Bearer 对应设备的关注集合 |
| PUT /v1/push-settings | 200 PushSettings | 完整替换，严格校验后原子写入，重试同一 body 幂等；不接受其他字段 |
| GET /v1/health | 200 Health | 也需 Bearer；不泄漏私密配置或密钥 |

`since` 不是手机时间：服务端分配单调变更序号，游标绑定 schema、设备和读取快照。第一页开始记录 high-water mark，后续页固定该边界，完成后 nextSince 可继续增量。初始快照含全部有效目标和 7 天内已完成目标；删除通过 deletedIds 返回。游标过期（至少保留 7 天）返回 410 CURSOR_EXPIRED，手机重新拉全量。幂等 upsert 以稳定 goal id；同一新请求必须有自己的 goal id，不被旧请求吞掉。

额度超过 15 分钟显示「过旧」；不可达显示上次 readAt，不能用本次打开时间刷新读数。`account` 是稳定、非敏感的 CLI 账号标签，不推断与桌面账号相同。不同账号、不同来源会话不误合并。

## 推送与证据

PushSettings 只有 followedBots / followedGoals，两个集合是 OR 关系。`needsDecision=true` 或有效 `waitingOn.kind=blocked` 恒为推送候选，不提供关闭开关；普通进展仅关注项推送。恒推指产品生成策略，不是保证 Apple 投递。

去重键为 `(goalId, requestId, stage, decisionRevision)`；同阶段普通进展一次，新请求独立。待决内容实质改变才增加 decisionRevision。历史补收不推；勿扰后只合并仍有效项，过期不补。记录跳过原因 `phonePosted|pushCovered|notFollowed|quietHours|historical|expired|permissionDenied|macUnavailable`。通知正文仅「事 · 阶段 · 在等谁」，无摘要原文、URL、分支名或 token。

timeline 的 evidence 明确区分 `toolConfirmed`、`agentReported`、`userMarked`，不把自述变工具确认。同类失败聚合 count/firstAt/lastAt；冲突保留 conflictingEventIds。未完成原请求要求的验收时保持 returning，并在 missingAcceptance 列明；不凭空追加验收。attachments 只提供展示元数据与链接，不由手机自动执行或下载。URL 仅 HTTPS 或已登记的会话 deep link，展示前确认来源；不接受 file/javascript/data scheme。

## JSON Schema

采用 JSON Schema 2020-12。mock 按 `$defs` 对应端点验证；未知响应字段客户端可忽略，未知枚举显示「未知」且保留原值；写入请求拒绝未知字段。`id` 为不透明非空字符串，不能从昵称派生。

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$defs": {
    "PairRequest": {
      "type": "object",
      "properties": {
        "code": {
          "type": "string",
          "pattern": "^[A-Za-z0-9_-]{43}$"
        },
        "deviceName": {
          "type": "string",
          "minLength": 1,
          "maxLength": 80
        },
        "apnsToken": {
          "anyOf": [
            {
              "type": "string",
              "pattern": "^[a-fA-F0-9]{1,512}$"
            },
            {
              "type": "null"
            }
          ]
        },
        "apnsEnvironment": {
          "enum": [
            "sandbox",
            "production"
          ]
        }
      },
      "required": [
        "code",
        "deviceName",
        "apnsToken",
        "apnsEnvironment"
      ],
      "additionalProperties": false
    },
    "PairResponse": {
      "type": "object",
      "properties": {
        "deviceId": {
          "type": "string",
          "minLength": 1,
          "maxLength": 256
        },
        "token": {
          "type": "string",
          "minLength": 43,
          "maxLength": 43
        },
        "schemaVersion": {
          "const": 1
        },
        "fingerprint": {
          "type": "string",
          "pattern": "^[a-f0-9]{64}$"
        }
      },
      "required": [
        "deviceId",
        "token",
        "schemaVersion",
        "fingerprint"
      ],
      "additionalProperties": false
    },
    "Quota": {
      "type": "object",
      "properties": {
        "provider": {
          "type": "string",
          "minLength": 1,
          "maxLength": 256
        },
        "account": {
          "type": "string",
          "minLength": 1,
          "maxLength": 256
        },
        "remainingPct": {
          "anyOf": [
            {
              "type": "number",
              "minimum": 0,
              "maximum": 100
            },
            {
              "type": "null"
            }
          ]
        },
        "resetsAt": {
          "anyOf": [
            {
              "type": "string",
              "format": "date-time"
            },
            {
              "type": "null"
            }
          ]
        },
        "readAt": {
          "type": "string",
          "format": "date-time"
        }
      },
      "required": [
        "provider",
        "account",
        "remainingPct",
        "resetsAt",
        "readAt"
      ],
      "additionalProperties": false
    },
    "WaitingOn": {
      "anyOf": [
        {
          "type": "object",
          "properties": {
            "kind": {
              "enum": [
                "user",
                "agent",
                "external",
                "blocked"
              ]
            },
            "label": {
              "type": "string",
              "maxLength": 200
            }
          },
          "required": [
            "kind",
            "label"
          ],
          "additionalProperties": false
        },
        {
          "type": "null"
        }
      ]
    },
    "Attachment": {
      "type": "object",
      "properties": {
        "id": {
          "type": "string",
          "minLength": 1,
          "maxLength": 256
        },
        "kind": {
          "enum": [
            "session",
            "request",
            "pullRequest"
          ]
        },
        "title": {
          "type": "string"
        },
        "source": {
          "type": "string",
          "minLength": 1,
          "maxLength": 256
        },
        "url": {
          "anyOf": [
            {
              "type": "string",
              "format": "uri"
            },
            {
              "type": "null"
            }
          ]
        }
      },
      "required": [
        "id",
        "kind",
        "title",
        "source",
        "url"
      ],
      "additionalProperties": false
    },
    "TimelineEvent": {
      "type": "object",
      "properties": {
        "id": {
          "type": "string",
          "minLength": 1,
          "maxLength": 256
        },
        "at": {
          "type": "string",
          "format": "date-time"
        },
        "text": {
          "type": "string"
        },
        "evidence": {
          "enum": [
            "toolConfirmed",
            "agentReported",
            "userMarked"
          ]
        },
        "source": {
          "type": "string",
          "minLength": 1,
          "maxLength": 256
        },
        "count": {
          "type": "integer",
          "minimum": 1
        },
        "firstAt": {
          "type": "string",
          "format": "date-time"
        },
        "lastAt": {
          "type": "string",
          "format": "date-time"
        },
        "conflictingEventIds": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1,
            "maxLength": 256
          },
          "uniqueItems": true,
          "maxItems": 1000
        }
      },
      "required": [
        "id",
        "at",
        "text",
        "evidence",
        "source",
        "count",
        "firstAt",
        "lastAt",
        "conflictingEventIds"
      ],
      "additionalProperties": false
    },
    "Goal": {
      "type": "object",
      "properties": {
        "id": {
          "type": "string",
          "minLength": 1,
          "maxLength": 256
        },
        "requestId": {
          "type": "string",
          "minLength": 1,
          "maxLength": 256
        },
        "title": {
          "type": "string"
        },
        "createdAt": {
          "type": "string",
          "format": "date-time"
        },
        "updatedAt": {
          "type": "string",
          "format": "date-time"
        },
        "origin": {
          "type": "object",
          "properties": {
            "provider": {
              "type": "string",
              "minLength": 1,
              "maxLength": 256
            },
            "account": {
              "type": "string",
              "minLength": 1,
              "maxLength": 256
            },
            "botId": {
              "anyOf": [
                {
                  "type": "string",
                  "minLength": 1,
                  "maxLength": 256
                },
                {
                  "type": "null"
                }
              ]
            }
          },
          "required": [
            "provider",
            "account",
            "botId"
          ],
          "additionalProperties": false
        },
        "stage": {
          "enum": [
            "received",
            "running",
            "returning",
            "done"
          ]
        },
        "waitingOn": {
          "$ref": "#/$defs/WaitingOn"
        },
        "needsDecision": {
          "type": "boolean"
        },
        "decisionRevision": {
          "type": "integer",
          "minimum": 0
        },
        "followed": {
          "type": "boolean"
        },
        "doneAt": {
          "anyOf": [
            {
              "type": "string",
              "format": "date-time"
            },
            {
              "type": "null"
            }
          ]
        },
        "missingAcceptance": {
          "type": "array",
          "items": {
            "type": "string"
          }
        },
        "attachmentCount": {
          "type": "integer",
          "minimum": 0
        }
      },
      "required": [
        "id",
        "requestId",
        "title",
        "createdAt",
        "updatedAt",
        "origin",
        "stage",
        "waitingOn",
        "needsDecision",
        "decisionRevision",
        "followed",
        "doneAt",
        "missingAcceptance",
        "attachmentCount"
      ],
      "additionalProperties": false
    },
    "GoalDetail": {
      "type": "object",
      "properties": {
        "id": {
          "type": "string",
          "minLength": 1,
          "maxLength": 256
        },
        "requestId": {
          "type": "string",
          "minLength": 1,
          "maxLength": 256
        },
        "title": {
          "type": "string"
        },
        "createdAt": {
          "type": "string",
          "format": "date-time"
        },
        "updatedAt": {
          "type": "string",
          "format": "date-time"
        },
        "origin": {
          "type": "object",
          "properties": {
            "provider": {
              "type": "string",
              "minLength": 1,
              "maxLength": 256
            },
            "account": {
              "type": "string",
              "minLength": 1,
              "maxLength": 256
            },
            "botId": {
              "anyOf": [
                {
                  "type": "string",
                  "minLength": 1,
                  "maxLength": 256
                },
                {
                  "type": "null"
                }
              ]
            }
          },
          "required": [
            "provider",
            "account",
            "botId"
          ],
          "additionalProperties": false
        },
        "stage": {
          "enum": [
            "received",
            "running",
            "returning",
            "done"
          ]
        },
        "waitingOn": {
          "$ref": "#/$defs/WaitingOn"
        },
        "needsDecision": {
          "type": "boolean"
        },
        "decisionRevision": {
          "type": "integer",
          "minimum": 0
        },
        "followed": {
          "type": "boolean"
        },
        "doneAt": {
          "anyOf": [
            {
              "type": "string",
              "format": "date-time"
            },
            {
              "type": "null"
            }
          ]
        },
        "missingAcceptance": {
          "type": "array",
          "items": {
            "type": "string"
          }
        },
        "attachmentCount": {
          "type": "integer",
          "minimum": 0
        },
        "attachments": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/Attachment"
          }
        },
        "timeline": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/TimelineEvent"
          }
        }
      },
      "required": [
        "id",
        "requestId",
        "title",
        "createdAt",
        "updatedAt",
        "origin",
        "stage",
        "waitingOn",
        "needsDecision",
        "decisionRevision",
        "followed",
        "doneAt",
        "missingAcceptance",
        "attachmentCount",
        "attachments",
        "timeline"
      ],
      "additionalProperties": false
    },
    "GoalPage": {
      "type": "object",
      "properties": {
        "goals": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/Goal"
          }
        },
        "deletedIds": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1,
            "maxLength": 256
          },
          "uniqueItems": true,
          "maxItems": 1000
        },
        "nextSince": {
          "type": "string",
          "minLength": 1,
          "maxLength": 256
        },
        "hasMore": {
          "type": "boolean"
        },
        "readAt": {
          "type": "string",
          "format": "date-time"
        }
      },
      "required": [
        "goals",
        "deletedIds",
        "nextSince",
        "hasMore",
        "readAt"
      ],
      "additionalProperties": false
    },
    "PushSettings": {
      "type": "object",
      "properties": {
        "followedBots": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1,
            "maxLength": 256
          },
          "uniqueItems": true,
          "maxItems": 1000
        },
        "followedGoals": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1,
            "maxLength": 256
          },
          "uniqueItems": true,
          "maxItems": 1000
        }
      },
      "required": [
        "followedBots",
        "followedGoals"
      ],
      "additionalProperties": false
    },
    "Health": {
      "type": "object",
      "properties": {
        "schemaVersion": {
          "const": 1
        },
        "macVersion": {
          "type": "string"
        },
        "lastIngestAt": {
          "anyOf": [
            {
              "type": "string",
              "format": "date-time"
            },
            {
              "type": "null"
            }
          ]
        }
      },
      "required": [
        "schemaVersion",
        "macVersion",
        "lastIngestAt"
      ],
      "additionalProperties": false
    },
    "Error": {
      "type": "object",
      "properties": {
        "error": {
          "type": "object",
          "properties": {
            "code": {
              "type": "string",
              "minLength": 1,
              "maxLength": 256
            },
            "message": {
              "type": "string"
            },
            "retryable": {
              "type": "boolean"
            },
            "requestId": {
              "type": "string",
              "minLength": 1,
              "maxLength": 256
            }
          },
          "required": [
            "code",
            "message",
            "retryable",
            "requestId"
          ],
          "additionalProperties": false
        }
      },
      "required": [
        "error"
      ],
      "additionalProperties": false
    }
  }
}
```

跨字段约束：done 必须有 doneAt，其他阶段 doneAt 为 null；有 missingAcceptance 时不得为 done。timeline 的 firstAt ≤ lastAt，count≥1；余额 null 显示未知；schemaVersion 不兼容时停止解析并提示升级。

## 错误码

统一 Error envelope；不返回堆栈、凭据、配对码或正文。HTTP 429/503 带整数秒 Retry-After；GET 用有界指数退避（1/2/4/8/最多30秒），取消立即停止；PUT 可重发相同 body，POST pair 不自动重试。

| HTTP | code | retryable | 处理 |
|---|---|---|---|
| 400 | INVALID_REQUEST | false | 缺字段、类型/范围/未知写入字段错误 |
| 401 | UNAUTHORIZED / TOKEN_REVOKED | false | 缺失、无效或已撤销 token，重新配对 |
| 403 | PAIRING_NOT_ENABLED | false | Mac 未主动开启配对 |
| 404 | NOT_FOUND | false | 目标不存在或已清理 |
| 409 | PAIR_CODE_USED | false | 一次性码已消费，重新扫码 |
| 410 | PAIR_CODE_EXPIRED / CURSOR_EXPIRED | false | 新码／重新全量 |
| 422 | INVALID_APNS_TOKEN | false | token 格式/环境不匹配 |
| 429 | RATE_LIMITED | true | 遵守 Retry-After |
| 503 | MAC_NOT_READY | true | 正在启动/存储不可用，保留旧状态 |

TLS 指纹不符是客户端 `TLS_PIN_MISMATCH`，未发 HTTP 请求，无服务端错误响应。网络离线为客户端 `MAC_UNREACHABLE`，不清空已有数据。

## Mock 示例

```json
{
  "pairRequest":{"code":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","deviceName":"示例 iPhone","apnsToken":null,"apnsEnvironment":"sandbox"},
  "pairResponse":{"deviceId":"device-demo","token":"BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB","schemaVersion":1,"fingerprint":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"},
  "quota":[{"provider":"qwen","account":"工作 CLI","remainingPct":74.5,"resetsAt":null,"readAt":"2026-10-14T02:20:00Z"}],
  "goals":{"goals":[{"id":"goal-demo","requestId":"request-demo","title":"Mac 里程碑","createdAt":"2026-10-14T02:00:00Z","updatedAt":"2026-10-14T02:20:00Z","origin":{"provider":"yobiru","account":"工作 CLI","botId":"bot-demo"},"stage":"returning","waitingOn":{"kind":"user","label":"选择界面方案"},"needsDecision":true,"decisionRevision":1,"followed":false,"doneAt":null,"missingAcceptance":["原请求要求的界面确认"],"attachmentCount":1}],"deletedIds":[],"nextSince":"opaque-demo-1","hasMore":false,"readAt":"2026-10-14T02:20:00Z"},
  "detailExtras":{"attachments":[{"id":"pr-demo","kind":"pullRequest","title":"示例 PR","source":"github","url":"https://github.com/example/example/pull/1"}],"timeline":[{"id":"event-demo","at":"2026-10-14T02:20:00Z","text":"测试通过，界面确认待完成","evidence":"toolConfirmed","source":"test-run-demo","count":1,"firstAt":"2026-10-14T02:20:00Z","lastAt":"2026-10-14T02:20:00Z","conflictingEventIds":[]}]},
  "pushSettings":{"followedBots":["bot-demo"],"followedGoals":[]},
  "health":{"schemaVersion":1,"macVersion":"0.3.0","lastIngestAt":"2026-10-14T02:20:00Z"},
  "error":{"error":{"code":"TOKEN_REVOKED","message":"请重新扫码配对。","retryable":false,"requestId":"trace-demo"}}
}
```

GET detail 的 mock 为 `goals.goals[0]` 与 `detailExtras` 合并，不把 extras envelope 放在线路上。示例码/token 仅为合成数据，禁止用于生产。Mock 至少覆盖手机规格 P1–P6，以及重复配对、撤销、指纹变化、游标过期、null 额度和 schema 不兼容。
