# VeloxMeter

VeloxMeter 是本地运行的 AI 账号用量查看器，目前支持：

- **OpenCode Go**：5 小时、每周、每月用量。
- **OpenCode Zen**：可用余额。
- **ChatGPT Plus/Pro/Codex**：显示账号接口实际返回的额度周期与重置时间。

首次启动显示“添加供应商账号”，可选择 OpenCode 或 ChatGPT。每个账号设置独立别名，
同一供应商可添加多个账号。OpenCode 使用 Cookie；ChatGPT 可读取本机 Codex 登录、使用
ChatGPT Cookie 换取短期 Access Token，或直接使用 Access Token。

已有账号可以修改别名、凭证和代理。编辑时 Cookie、Token 或代理密码留空表示保留原值。顶部提供全局“剩余额度”
百分比预警，各账号可以沿用全局值或设置独立阈值；Zen 美元余额不参与百分比预警。

## 获取方式

当前 OpenCode 界面采用 Cookie 方式。用户只需在多行文本框粘贴完整 Cookie；Go 与 Zen
共用 `OPENCODE_COOKIE`。程序从 `https://opencode.ai/auth` 进入并自动识别 workspace，再分别
读取 Go 和 Billing 页面，不需要填写网址。Cookie 只会附加到 HTTPS `opencode.ai` 或其子域名。

### 浏览器登录方式

浏览器方式不读取日常 Chrome 的 Cookie 数据库。首次刷新时，VeloxMeter 使用普通已安装 Chrome 启动独立配置目录 `%APPDATA%/veloxmeter/chrome-opencode-profile`。你只需在打开的窗口登录 OpenCode。之后请求在 `opencode.ai` 页面上下文中执行，Chrome 自己附加登录态，VeloxMeter 只接收用量响应正文。允许的网址严格限制为 `https://opencode.ai` 及其子域名。

Chrome 127 起在 Windows 使用 App-Bound Encryption，Chrome 136 起也不允许通过远程调试读取默认用户目录。本项目遵循这些限制，不尝试解密或导出默认 Chrome Cookie。

Cookie 自动发现目前只在 Local 模式运行；API 仍可使用 Local、Proxy 或 SSH 执行。

### ChatGPT 鉴权与 SOCKS5

ChatGPT 额度来自 `https://chatgpt.com/backend-api/wham/usage`。这是 ChatGPT/Codex 客户端使用的
内部接口，不属于公开 OpenAI Platform Usage API，可能随服务调整。程序根据
`limit_window_seconds` 自动识别滚动、每日、每周和每月窗口；接口没有返回的周期不会被虚构。
例如，某个账号只返回 168 小时窗口时，页面只显示“每周用量”。支持三种凭证来源：

1. **读取本机 Codex 登录（推荐）**：读取 `CODEX_HOME/auth.json`，默认是 `~/.codex/auth.json`。
   如果 Codex 使用系统凭据库而没有该文件，请改用 Cookie 或 Access Token。
2. **ChatGPT Cookie**：先请求 `https://chatgpt.com/api/auth/session` 获取短期 Access Token，再查询用量。
   Cookie 本身通常是会话标识，并不等同于 Access Token。
3. **Access Token**：手动粘贴 Bearer Token；页面读取接口不会返回原文。

每个 ChatGPT 账号可以单独开启 SOCKS5。默认地址是 `socks5h://127.0.0.1:2080`，也支持
`socks5://`；`socks5h://` 会让域名解析一并经过代理。用户名与密码使用独立字段，不允许嵌入
代理 URL。代理不会影响其他账号，编辑已有账号时也不会覆盖其已保存地址。

OpenAI 公布的 `/v1/organization/usage/*` 与 `/v1/organization/costs` 用于 OpenAI API Platform
的组织调用量和费用统计，需要组织管理员密钥，不能查询个人 ChatGPT Plus/Pro 套餐的 Codex
剩余百分比。个人套餐目前只能依赖 Codex 用量页、限额提示或上述内部接口。

### OpenCode 月度额度解析

OpenCode Go 页面可能同时包含账户累计字段 `monthlyUsage: 0` 和真正的月度额度对象。解析器会
跳过不包含 `usagePercent` 的同名摘要字段，继续查找带百分比及重置时间的额度对象。因此 Go 的
5 小时、每周和每月窗口会分别展示；只有页面确实没有返回某个窗口时才省略它。

## 使用

### 构建

```powershell
npm.cmd --prefix veloxmeter-tauri/frontend install
npm.cmd --prefix veloxmeter-tauri/frontend run build
cargo build --workspace
```

### 运行

```powershell
cargo run -p veloxmeter-tauri
```

在“添加供应商账号”中选择供应商并填写凭证。应用会立即读取用量，
之后每轮随机等待 60–120 秒自动刷新。

当前正式版本：`v1.0.0`。Cargo workspace、Tauri 配置、前端包与页面页脚使用同一版本号。

## 本地配置

- Windows：`%APPDATA%/veloxmeter/config.json`
- Linux/macOS：`$XDG_CONFIG_HOME/veloxmeter/config.json` 或 `~/.config/veloxmeter/config.json`

配置记录每个 Provider 的获取方式、对应凭证、账号级 SOCKS5、刷新间隔和执行设置。GET API
只返回字段是否已配置，不返回 Cookie、Access Token 或代理密码。配置文件包含本地凭证，
应当像密码文件一样保护，禁止提交到版本库或发送给他人。

## 本地 API

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/api/providers` | Go/Zen 目录、三种方式、当前选择及配置状态 |
| GET | `/api/usage` | 已添加 Provider 的缓存快照 |
| GET | `/api/usage/:provider` | 查询单个 Provider；可用 `method`、`mode` 参数覆盖 |
| POST | `/api/refresh` | 立即刷新 |
| GET/POST | `/api/config` | 非敏感设置 |
| GET/POST | `/api/accounts` | 账号列表与增量添加/编辑；GET 不返回凭证原文 |
| DELETE | `/api/accounts/:id` | 移除账号 |
| GET/POST | `/api/credentials` | 凭证状态、方式选择与增量更新 |

## 质量检查

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm.cmd --prefix veloxmeter-tauri/frontend run build
```

OpenCode 的产品和模型 API 说明见官方 [Go 文档](https://opencode.ai/docs/go/) 与 [Zen 文档](https://opencode.ai/docs/zen)。当前账号界面使用 Cookie 读取官方页面，不硬编码或宣称未经验证的 OpenCode 个人用量 API。

## License

[MIT](LICENSE)
