# Dock 图标满幅修正（2026-10-15）

用户指出图标未填满。旧 B 图片带圆角和透明边，在 Dock 中形成内嵌小图；本轮使用内置 imagegen 保留人物形象并把蓝色背景扩展至四边，生成 `Resources/Artwork/Anime-20261015/Mac-B-fullbleed.png`，生成器固定读取新版。

## 真实显示验收

用户在更新安装、刷新 Dock 后提供新截图：Sonori 画面填满圆角图标，旧灰色内框消失。此截图完成本轮真实 Dock 验收；此前 CUA 截图工具超时的尝试不作为通过依据。

| 修正前（用户截图） | 安装后（用户截图） |
| --- | --- |
| ![修正前](dock-before-user.png) | ![安装后](dock-after-user.png) |

## 验证与安装

- 回退检查：旧图存在非完全不透明像素；新 1024 图及全部 iconset 尺寸 nonopaque=0，见 alpha-check.txt、sizes-check.txt。静态资源修复没有业务断言的先失败回归；前后真实截图展示视觉缺陷与修复。
- `swift scripts/generate-app-icon.swift`、`iconutil`、`bash scripts/build-app.sh` 成功；包内 ICNS 与资源逐字节一致，codesign --verify --strict 通过。构建注销出现 -10814（未注册）警告，构建成功。
- 用户明确授权安装。以已安装 0.4.1 (5) 包为基础仅替换 ICNS，保留原二进制、配置和 Apple Development 签名身份。生命周期安装入口生成 ZIP 备份，正式 App 已重启，安装 ICNS 与来源 SHA-256 一致，签名检查通过，见 install-result.json。
- 其他任务的合并由其自行完成；本 PR 在独立 clone 从 origin/main 准备，只交付图标改动，未包含来源监控改动或用户 AGENTS.md 修改。
- 没跑到的项目：未重新跑全量业务测试、音频或全部浅深色组合；本轮只改图标与生成器。此次验收不声称覆盖这些行为。

## 生成提示词

内置 imagegen：Preserve the same anime girl identity, face, hairstyle, headphones, clothes, illustration style and composition. Remove the pre-rounded icon mask and all transparent margins; extend the slate blue background fully to all four edges and corners of an opaque square. No frame, border, rounded rectangle, shadow or padding.

## PR #119 审阅补验

固定审阅提交 e083b08，规范与需求两轴均 0 项发现。同步 main c8d2006，HANDOFF/LESSONS 追加冲突保留双方内容，来源监控源码相对 main 无差异。重跑 Swift 图标生成器及 iconutil 后产物无差异；1024 与全部 10 个 iconset 图片 nonopaque=0。ICNS 与正式安装逐字节一致，正式包 codesign --verify --strict 成功，git diff --check 通过。用户安装后截图仍对应相同资源，此轮未重复安装或声称新 GUI 验收。纯资源与文档变更不重跑业务全量测试、音频和全部浅深色组合。用户已授权验证后 squash 合并。
