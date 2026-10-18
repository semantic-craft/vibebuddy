# SON-01 独立项目与声音模块移植

Status: done (PR #1)
Resolution: completed
Execution: completed
Blocked by: 无

## 范围

建立独立 Swift package；迁移合成适配器、目录、分段及队列；去掉旧钥匙串和偏好依赖；记录源文件和许可。

## 验收

独立 checkout 可构建；音频协议、解码、取消与队列回归通过；原项目 diff 不变。

## 约束

遵循 [Spec](../PRD.md)。只修改 Sonori；真实来源、服务及用户听音尚未验证时不得以构建代替。

## 交付证据

[声音移植验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/audio-port.md)；SonoriAudio 与 SonoriUI 均独立编译，19 项检查通过。真实服务、窗口和听音属于后续验收，不计入本票完成声明。
