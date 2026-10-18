# SON-09 免开发环境引导与独立分发

Status: GitHub #8 closed 2026-10-12
Execution: implementation merged; signing, notarization and stranger-user acceptance not included
Dependencies: M4–M6 implementation merged; real acceptance pending

## 范围

验证系统声音基础体验、可选凭据配置、来源权限、独立 bundle/数据/登录项；签名公证及升级卸载。

## 验收

全新用户从安装到第一条真实回报，无个人开发配置；缺权限登录明确交给用户；不改 VibeBuddy/Yobiru 原配置。

## 约束

遵循 [Spec](../PRD.md)。只修改 Sonori；真实来源、服务及用户听音尚未验证时不得以构建代替。

## 2026-10-12 实施记录

为本地闭环提前提供无 API Key 系统声音、会话选择引导和独立 .app 打包脚本；ad-hoc 本机产物已构建运行。正式验收仍等待 SON-04/06/07 全部完成；高级凭据、Developer ID 签名、公证、升级、全新用户与卸载尚未完成。

证据：[本机闭环验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/native-app-loop.md)。

## 本轮推进

首次引导、来源显式确认、系统声音试听、新回报完成判定、独立登录项状态和卸载准备已实现；提供版本化 preview ZIP、校验值及正式分发门禁。129 XCTest（8 跳过）和 46 Swift Testing 通过，隔离原生引导闭环通过。

全新账号、真实来源与听感、系统登录项/升级卸载、Developer ID 签名公证仍待验收，#8 保持开放。详见 [SON-09 QA](../../../../qa/son09-onboarding-distribution.md) 与 [安装说明](../../../../INSTALL.md)。
