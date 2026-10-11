# SON-09 免开发环境引导与独立分发

Status: ready-for-agent
Execution: in-progress
Blocked by: 04,06,07

## 范围

验证系统声音基础体验、可选凭据配置、来源权限、独立 bundle/数据/登录项；签名公证及升级卸载。

## 验收

全新用户从安装到第一条真实回报，无个人开发配置；缺权限登录明确交给用户；不改 VibeBuddy/Yobiru 原配置。

## 约束

遵循 [Spec](../PRD.md)。只修改 Sonori；真实来源、服务及用户听音尚未验证时不得以构建代替。

## 2026-10-12 实施记录

为本地闭环提前提供无 API Key 系统声音、会话选择引导和独立 .app 打包脚本；ad-hoc 本机产物已构建运行。正式验收仍等待 SON-04/06/07 全部完成；高级凭据、Developer ID 签名、公证、升级、全新用户与卸载尚未完成。

证据：[本机闭环验收](../../../../qa/native-app-loop.md)。
