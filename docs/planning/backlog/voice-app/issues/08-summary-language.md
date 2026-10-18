# SON-08 可选摘要与语言处理

Status: superseded by SPEC-ui-v1 M6 → GitHub #7 (closed 2026-10-12)
Execution: completed via M6
Blocked by: 02,03

## 范围

从 CompletionSummary 中抽取文本处理服务，去掉开发会话上下文；未配置时保留原文；选择供应商才发送文本。

## 验收

摘要与原文可对照；失败不捏造摘要；语言及声音兼容性清楚；模型服务独立于语音供应商。

## 约束

遵循 [Spec](../PRD.md)。只修改 Sonori；真实来源、服务及用户听音尚未验证时不得以构建代替。

## 2026-10-12 实施

已接入 per-agent 全文／摘要与原语言／中／英／日设置、独立文本服务和专属钥匙串、原文与生成结果对照、不可变队列快照、处理失败及语言不兼容提示。无配置原语言摘要回退原文；翻译失败不读错误语言；关闭服务撤销待播请求并取消当前处理。已生成文本重启后复用，晚到结果不覆盖跳过任务。

构建、默认测试、隔离模拟服务、模拟摘要的实际系统语音及原生设置界面验收通过；未配置真实模型，摘要忠实度、翻译质量和用户听音待验收。见 [SON-08 验收记录](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/summary-language.md)。
