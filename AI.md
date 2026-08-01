# VeloxMeter v1.0.0 维护说明

## 当前边界

- 当前 UI 支持 OpenCode 与 ChatGPT，内部 OpenCode 产品仍拆分为 `opencode_go`、`opencode_zen`。
- 供应商账号必须由用户手动添加；首次启动不探测账号，同一供应商允许多个独立账号和别名。
- 每个 Provider 保存一个 `FetchMethod`，缺省值必须是 `Api`。
- 三种获取方式为 `api`、`cookie_curl`、`browser`。
- OpenCode UI 使用 Cookie 方式；每个供应商账号拥有独立 ID、别名和 Cookie，并聚合 Go 与 Zen。
- Cookie 自动发现 Workspace，不接受用户提供目标 URL。
- 全局预警作用于所有百分比额度；账号可设置独立阈值，Zen 美元余额不参与。
- 账号更新不得通过 GET 回显 Cookie；空 Cookie 表示沿用已保存值。
- ChatGPT 支持本机 Codex 登录、ChatGPT Cookie 与 Access Token；每个账号可配置独立 SOCKS5。
- SOCKS5 新账号默认 `socks5h://127.0.0.1:2080`，编辑账号时保留原地址和留空密码。
- ChatGPT 窗口名称必须由 `limit_window_seconds` 判断，不得把 `primary_window` 固定命名为滚动用量。
- OpenCode HTML 中可能先出现标量 `monthlyUsage`；解析必须继续寻找包含 `usagePercent` 的对象。
- FetchMethod 与 Local/Proxy/SSH ExecutionMode 不得混为一层。

## 方法字段

- API：`{PREFIX}_API_KEY`、`{PREFIX}_API_URL`。
- Cookie：保存在 `provider_accounts` 对应账号中，前端用 textarea 输入。
- Browser：无用户输入 URL，仅允许 opencode.ai HTTPS 地址。

`CredentialField.method` 决定前端条件显示和后端必填校验。更新已有 Provider 时可复用当前方式已保存的敏感字段；切换方式必须补齐新方式字段。

## 关键实现

- `veloxmeter-core/src/config.rs`：`provider_methods` 持久化，缺省 API。
- `veloxmeter-core/src/provider/opencode.rs`：三种方式分派及 Go/Zen 响应解析，包括重复月度字段兼容。
- `veloxmeter-core/src/provider/chatgpt.rs`：ChatGPT 鉴权、内部用量请求和周期分类。
- `veloxmeter-core/src/cache.rs`：Provider 与多账号并发刷新、随机刷新间隔、预警和 stale 缓存。
- `veloxmeter-tauri/src/server.rs`：方式选择、凭证白名单和必填校验。
- `veloxmeter-tauri/frontend/src/AddProvider.jsx`：供应商选择、添加表单、账号编辑弹窗与代理设置。

## 安全约束

- `GET /api/config` 不得包含 credentials。
- `GET /api/credentials` 只返回布尔状态。
- 禁止保存带 `****` 的掩码值。
- HTTP 服务只绑定 loopback，不启用 permissive CORS。
- Provider 错误和日志不得打印 API Key、Cookie、代理或 SSH 密码。
- 不得硬编码或宣称未经官方验证的 OpenCode 个人用量 API。
- Browser 使用独立 `chrome-opencode-profile` 和 DevTools `Runtime.evaluate`；请求在页面内执行，禁止增加读取默认 Chrome Cookie 数据库或导出全部 Cookie 的逻辑。
- `wham/usage` 是 ChatGPT/Codex 内部接口，不得描述为 OpenAI 公开 API；公开组织 Usage API 也不得描述为个人套餐余额接口。

## 版本约束

- 正式版本为 `v1.0.0`。
- `Cargo.toml`、各 crate、`tauri.conf.json`、前端 `package.json` 与页面页脚必须保持 `1.0.0`。
- 文档使用带前缀的展示形式 `v1.0.0`，配置文件使用合法 SemVer `1.0.0`。

## 验证

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm.cmd --prefix veloxmeter-tauri/frontend run build
```
