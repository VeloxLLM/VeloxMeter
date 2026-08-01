# VeloxMeter v1.0.0 整合与交付说明

## 产品范围

本文件是 `.trae/specs/veloxmeter-cli`（v1）、`.trae/specs/veloxmeter-v2`（v2）与后续修正的最终整合结果。正式版本为 `v1.0.0`。

- 架构采用 v2：Rust Core + Tauri + localhost HTTP API + React WebUI。
- 界面提供 OpenCode 与 ChatGPT；OpenCode 同时读取 Go 与 Zen，ChatGPT 读取 Plus/Pro/Codex 额度。
- 首屏是“添加供应商账号”，由用户选择供应商、设置别名；同一供应商支持多个账号。
- 保留 v1/v2 的三种获取方式：API、Cookie、浏览器。
- 当前 OpenCode 产品界面采用 Cookie 获取方式。
- Cookie 使用共享字段 `OPENCODE_COOKIE`，从 `/auth` 进入，固定限定 opencode.ai 域名并自动发现 Workspace。
- OpenCode Go 分别解析 5 小时、每周和每月窗口；重复出现的 `monthlyUsage` 摘要字段不会遮蔽真正的月度对象。
- ChatGPT 只展示内部用量接口实际返回的窗口，按窗口秒数识别滚动、每日、每周或每月周期。
- Local、Proxy、SSH 是请求执行位置，与获取方式独立组合。

## 配置模型

每个 Provider 保存：

1. `provider_methods[provider_id]`：`api` / `cookie_curl` / `browser`，未设置时为 `api`。
2. API 字段：API Key、用量 API 地址。
3. 每个账号独立保存别名和 Cookie，由 textarea 输入，无网址字段。
4. Browser 内部能力保留；使用独立 Chrome Profile，不读取默认 Chrome Cookie。
5. 全局执行模式与刷新间隔。
6. ChatGPT 支持 Codex 本地登录、Cookie 换取 Token、Access Token，以及账号级 SOCKS5；新账号默认 `socks5h://127.0.0.1:2080`。
7. 全局剩余额度预警与账号独立覆盖；百分比预警不作用于 Zen 美元余额。

只有当前选择方式的必填字段齐全时，Provider 才算已添加并参与刷新。切换方式不会静默降级到其他方式。

## 数据与运行链路

```text
用户在“添加供应商账号”选择 OpenCode
  -> 填写账号别名并在 textarea 粘贴完整 Cookie
  -> 每个账号同时获取 Go 用量和 Zen 余额
  -> 后端校验并持久化
  -> 缓存按 provider_methods 并发刷新
  -> Go/Zen parser 转为 UsageQuota
  -> WebUI 展示额度、错误或旧数据状态

用户选择 ChatGPT
  -> 选择本机 Codex / Cookie / Access Token
  -> 可选账号级 socks5:// 或 socks5h:// 代理，默认 socks5h://127.0.0.1:2080
  -> 请求 ChatGPT 会话与 wham/usage 接口
  -> 根据 limit_window_seconds 解析接口实际返回的额度周期与重置时间
  -> WebUI 展示额度、错误或旧数据状态
```

## 接口边界

- OpenCode 账号由 Cookie 读取 `/workspace/{workspace}/go` 与 `/billing` 页面；Go 与 Zen 共用登录态。
- ChatGPT 使用 `https://chatgpt.com/backend-api/wham/usage`。它是客户端内部接口，不是公开稳定 API。
- OpenAI 公开的 `/v1/organization/usage/*` 和 `/v1/organization/costs` 统计 API Platform 组织用量与费用，不能替代个人 ChatGPT Plus/Pro 的 Codex 余额查询。
- 不存在的月度窗口不得根据每周数据推算或伪造；如需月度趋势，只能另做本地历史统计并明确标注为估算。

## 完成状态

- [x] 随机 localhost 端口、GUI/WebUI 共用 HTTP API。
- [x] OpenCode Go/Zen 首版目录。
- [x] 用户手动添加后才刷新。
- [x] API / Cookie / Browser 三种方式建模。
- [x] API 默认；按 Provider 持久化选择。
- [x] OpenCode 单一供应商入口、多账号别名、独立 Cookie textarea、自动发现 Workspace。
- [x] 每轮随机 60–120 秒自动刷新。
- [x] 已有账号编辑别名/Cookie，Cookie 留空时保留旧值。
- [x] 全局剩余额度预警与账号独立覆盖。
- [x] 应用与页面版本统一为 v1.0.0。
- [x] Browser 使用独立 Chrome 配置和 DevTools 接口，不读取默认 Chrome Cookie。
- [x] Local/Proxy/SSH 执行层。
- [x] 缓存、定时刷新、手动刷新与 stale 数据。
- [x] 凭证 GET 不返回原文。
- [x] Windows 发布构建和内嵌 WebUI。
- [x] ChatGPT Plus/Pro/Codex 额度 Provider。
- [x] 本机 Codex、Cookie 与 Access Token 三种 ChatGPT 鉴权来源。
- [x] ChatGPT 账号级 SOCKS5 开关、地址与可选用户名密码。
- [x] 账号 GET 不返回 Cookie、Access Token 或代理密码。
- [x] ChatGPT 主窗口按实际持续时间命名，168 小时窗口显示为每周用量。
- [x] OpenCode 重复 `monthlyUsage` 字段兼容，月度额度恢复显示。
- [x] 新增 ChatGPT 账号的 SOCKS5 默认地址为 `socks5h://127.0.0.1:2080`。
- [x] 当前代码、安装包配置和页面版本统一为 `v1.0.0`。

## 验收门槛

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- 前端 production build
- 发布版启动后 `/` 返回 WebUI，添加页显示 OpenCode 与 ChatGPT。
- 隔离配置中验证共享 Cookie、Workspace 发现、Go/Zen 同时启用。
- 隔离配置中验证 ChatGPT 单窗口/多窗口分类、Codex 本地凭证结构和 SOCKS5 配置。
- 使用含标量与对象两次 `monthlyUsage` 的 OpenCode 页面样本验证月度窗口不会丢失。
