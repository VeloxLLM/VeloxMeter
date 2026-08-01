# VeloxMeter ⏱️

<p align="center">
  <img src="https://img.shields.io/badge/Rust-2021-orange.svg" alt="Rust Version" />
  <img src="https://img.shields.io/badge/Ecosystem-VeloxLLM-blue.svg" alt="VeloxLLM Ecosystem" />
  <img src="https://img.shields.io/badge/GUI-Tauri%202.x-9cf.svg" alt="Tauri" />
  <img src="https://img.shields.io/badge/License-MIT-green.svg" alt="License" />
</p>

**VeloxMeter** (`veloxmeter`) 是 **VeloxLLM** 生态中的用量监控工具，用于实时检测和监控各大 AI 编程工具与 LLM 服务的用量、Token 消耗以及订阅额度。

VeloxMeter 同时提供 **桌面 GUI** 与 **WebUI** 两种访问方式——Tauri 桌面窗口本质是一个加载本地 WebUI 的壳，前端通过 HTTP API 与后端通信，因此 GUI 与浏览器体验完全一致。

---

## ✨ 核心特性

- ⚡ **极致性能**：基于 Rust 2021 与 Tokio 异步架构，并发查询所有已配置的 Provider。
- 🖥️ **双模式同时启动**：启动即同时开启 GUI 桌面窗口与本地 HTTP 服务器，浏览器访问同一地址也能使用。
- 🔌 **三种获取方式 × 三种执行模式**：每个 Provider 支持 **API / Cookie+cURL / 浏览器自动化** 获取策略，并可在 **本地 / 代理(Proxy) / 远程 SSH** 三种执行位置运行数据请求。
- 📊 **细粒度仪表盘**：按**模型 × 时间粒度**（5 小时滚动 / 周 / 月 / 自定义）分组展示配额，10 格动态颜色进度条（<70% 绿 / 70%~90% 黄 / >90% 红）实时着色预警。
- 🗄️ **后台缓存 + 自动刷新**：后端缓存用量快照，后台每 5 分钟（可配置）自动刷新，托盘菜单可「立即刷新」。
- 🔒 **隐私安全**：完全本地运行，凭证与配置仅存于本地配置文件，绝不上传第三方服务器。

---

## 🧱 技术栈与架构

- **语言**：Rust 2021
- **桌面/Web 框架**：Tauri 2.x
- **后端**：axum + tower-http（本地 HTTP 服务器）、tokio（异步运行时）
- **获取/执行**：reqwest（JSON + 阻塞客户端）、ssh2（远程 SSH 执行 curl）
- **网络/数据**：serde / serde_json
- **错误处理**：anyhow、async-trait

项目采用 Cargo **workspace** 结构，包含两个 crate：

| Crate | 职责 |
| :--- | :--- |
| `veloxmeter-core` | 核心库：数据模型、Provider 抽象层、三种 Fetch 实现、三种 Executor、缓存、配置、OpenCode Go / Zed AI Provider |
| `veloxmeter-tauri` | Tauri 桌面应用入口，内置 axum Web 服务器 + `UsageCache`，提供 REST API 与前端的静态文件服务 |

### 架构流程

```
┌─────────────────────────────┐
│  veloxmeter-tauri (Tauri)   │
│  ├─ axum HTTP Server (随机端口)
│  ├─ UsageCache (后台 5min 刷新, 托盘「立即刷新」)
│  ├─ Webview 加载 http://localhost:{PORT}
│  └─ 系统托盘 (显示窗口/立即刷新/打开浏览器/退出)
└──────────────┬──────────────┘
               │ HTTP API
┌──────────────▼──────────────┐
│      veloxmeter-core        │
│  ├─ UsageProvider trait     │
│  ├─ FetchMethod: Api /      │
│  │   CookieCurl / Browser   │
│  ├─ Executor: Local /       │
│  │   Proxy / Ssh            │
│  ├─ UsageCache (缓存层)     │
│  ├─ OpenCode Go Provider    │
│  └─ Zed AI Provider         │
└─────────────────────────────┘
```

---

## 🚀 快速开始

### 1. 安装 (从源码编译)

确保本地已安装 Rust 开发环境及 Tauri 2.x 所需的系统依赖（WebView2 等）。

```bash
git clone https://github.com/VeloxLLM/VeloxMeter.git
cd VeloxMeter
cargo build --release
```

### 2. 配置环境变量

VeloxMeter 优先从环境变量读取凭证，未配置时自动降级尝试其他获取方式：

```bash
# OpenCode Go —— API 方式
export OPENCODE_API_KEY="your_opencode_key_here"
# OpenCode Go —— Cookie + cURL 方式（可选）
export OPENCODE_COOKIE="your_cookie_here"
export OPENCODE_URL="https://your_opencode_usage_url"

# Zed AI —— API 方式
export ZED_TOKEN="your_zed_token_here"
# Zed AI —— Cookie + cURL 方式（可选）
export ZED_COOKIE="your_cookie_here"
export ZED_URL="https://your_zed_usage_url"
```

也可在 GUI「设置」面板中填写凭证与执行模式，配置会持久化到本地 `config.json`。

### 3. 运行

```bash
cargo run --release
```

启动后：
- 自动打开 Tauri 桌面窗口（仪表盘），并触发一次初始刷新。
- 同时可在浏览器访问本地 HTTP 服务器地址（`http://localhost:{PORT}`）使用相同 WebUI。
- 右击系统托盘图标可：显示窗口 / **立即刷新** / 打开浏览器 / 退出。

### 4. (可选) 前端开发模式

默认情况下 axum 会直接服务 `veloxmeter-tauri/dist/` 中的静态仪表盘（无需 Node）。
若需修改 React 前端并热更新：

```bash
cd veloxmeter-tauri/frontend
npm install
npm run dev      # 启动 Vite 开发服务器 (http://127.0.0.1:1420)
npm run build    # 产出到 ../dist (axum 静态服务)
```

> `dist/` 已内置一份纯原生 JS 的回退仪表盘，未执行 `npm run build` 时同样可用。

---

## 🖥️ 运行效果示例

仪表盘以卡片形式展示各 Provider 用量，**按时间粒度分组**（5h / 周 / 月），每配额含进度条、百分比与用量数值：

```text
┌─ OpenCode Go ──────────────────────────────┐
│  5h                                          │
│   GPT-4 Turbo   [███░░░░░░░] 30.8%           │
│               $2.40 / $12.00 USD            │
│   Claude 3.5   [██░░░░░░░░] 12.1%           │
│               $1.45 / $12.00 USD            │
│  Monthly                                      │
│   GPT-4 Turbo   [████░░░░░░] 41.2%          │
│               $18.50 / $45.00 USD           │
└─────────────────────────────────────────────┘

┌─ Zed AI ───────────────────────────────────┐
│  Monthly                                     │
│   Included Credit   [██░░░░░░░░] 21.3%       │
│                  $3.20 / $15.00 USD         │
│   Custom Spending   [█░░░░░░░░░] 9.6%       │
│                  $0.96 / $10.00 USD         │
└─────────────────────────────────────────────┘
```

---

## 🧩 支持的服务 (Providers)

| Provider | 环境变量 | 获取方式 | 执行模式 | 支持状态 |
| :--- | :--- | :--- | :--- | :---: |
| **OpenCode Go** | `OPENCODE_API_KEY`<br>`OPENCODE_COOKIE` + `OPENCODE_URL` | API / Cookie+cURL | Local / Proxy / Ssh | ✅ 已实现 |
| **Zed AI** | `ZED_TOKEN`（或 `ZED_API_KEY`）<br>`ZED_COOKIE` + `ZED_URL` | API / Cookie+cURL | Local / Proxy / Ssh | ✅ 已实现 |
| **Cursor** | `CURSOR_TOKEN` | — | — | 🛠️ 计划中 |
| **GitHub Copilot** | `GITHUB_TOKEN` | — | — | 🛠️ 计划中 |

---

## 🔌 REST API

后端 HTTP 服务器提供以下端点：

| 方法 | 路径 | 说明 |
| :--- | :--- | :--- |
| GET | `/api/usage` | 返回所有 Provider 的**缓存**用量快照（细粒度配额） |
| GET | `/api/usage/{provider}?method=&mode=` | 实时查询指定 Provider（可选获取方式 / 执行模式） |
| GET | `/api/providers` | 返回支持的 Provider 列表及可用获取方式 / 执行模式 |
| POST | `/api/refresh` | 触发立即刷新缓存（可选 `{"provider": "..."}`） |
| GET / POST | `/api/config` | 读取 / 更新执行模式与刷新间隔 |
| GET / POST | `/api/credentials` | 读取（掩码）/ 保存凭证到本地配置 |

### 数据模型（响应示例）

```json
{
  "name": "opencode_go",
  "description": "OpenCode Go — per-model 5h Rolling / Weekly / Monthly quotas",
  "method": "api",
  "mode": "local",
  "error": null,
  "quotas": [
    {
      "name": "GPT-4 Turbo",
      "granularity": { "Rolling": { "hours": 5 } },
      "used": 2.40, "total": 12.00, "unit": "USD",
      "percentage": 20.0
    }
  ]
}
```

---

## 🛠️ 拓展开发 (Add Custom Provider)

在 `veloxmeter-core/src/provider/` 下新建实现文件，并实现 `UsageProvider` Trait：

```rust
use async_trait::async_trait;
use veloxmeter_core::error::ProviderError;
use veloxmeter_core::usage::{ExecutionMode, FetchMethod, UsageQuota};

#[async_trait]
pub trait UsageProvider: Send + Sync {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn supported_methods(&self) -> Vec<FetchMethod>;
    fn supported_modes(&self) -> Vec<ExecutionMode> { vec![ExecutionMode::Local] }
    async fn fetch_usage(
        &self,
        method: &FetchMethod,
        mode: &ExecutionMode,
    ) -> Result<Vec<UsageQuota>, ProviderError>;
}
```

- 细粒度数据通过 `UsageQuota` 返回，用 `TimeGranularity::Rolling { hours: 5 }` / `Weekly` / `Monthly` / `Custom(String)` 描述时间粒度。
- 三种执行模式由 `executor` 模块统一处理（Local 直连 / Proxy 代理 / Ssh 远程 curl），Provider 无需关心请求在哪运行。

---

## 📄 开源许可

本项目遵循 [MIT License](LICENSE) 开源协议。隶属于 **VeloxLLM** 开源项目。
