# 领域文档

工程技能探索代码前如何使用本仓库的领域文档。布局：**单上下文**（根目录一份 `GLOSSARY.md`，决策记录在 `docs/DECISIONS.md`）。

## 探索前先读

- **`GLOSSARY.md`**（仓库根）：Sonori 的领域用语（平台、会话、回报、说话者……），每条带 _Avoid_ 列出不用的同义词。
- **`docs/DECISIONS.md`**：决策台账，一行一条、最新在上。它很长，按工单号或关键词搜索与本次改动相关的条目，不通读。本仓库用它代替 `docs/adr/`；技能提到 ADR 时指这里的条目。

文件不存在时静默继续，不提议新建；`/domain-modeling`（经 `/grill-with-docs`、`/improve-codebase-architecture` 触达）在术语或决策真正落定时再写入。

## 结构

```
/
├── GLOSSARY.md          ← 领域用语
├── docs/DECISIONS.md    ← 决策台账（代替 docs/adr/）
└── Sources/
```

## 用术语表的词

输出里出现领域概念（issue 标题、重构提案、假设、测试名）时，用 `GLOSSARY.md` 的定义词，不漂移到它明确避免的同义词。需要的概念不在表里，要么是在发明项目不用的说法（重想），要么是真缺口（记下交给 `/domain-modeling`）。

## 决策冲突要点明

输出与 `docs/DECISIONS.md` 已有条目相悖时明说，不悄悄推翻：

> _与 DECISIONS 2026-10-19（#176 平台 × 项目分说话者）相悖，但值得重开，因为……_

新的产品或架构取舍按根 `AGENTS.md` 的约定在 DECISIONS 追加一行，不新建 ADR 文件。
