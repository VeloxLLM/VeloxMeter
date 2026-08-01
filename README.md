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
- 🔌 **三种获取方式**：每个 Provider 支持 **API 调用**、**Cookie + cURL 抓取**、**浏览器自动化** 三种策略，缺凭证时自动降级尝试其他方式。
- 📊 **直观仪表盘**：卡片式布局 + 10 格动态颜色进度条（<70% 绿 / 70%~90% 黄 / >90% 红），实时着色预警。
- 🔒 **隐私安全**：完全本地运行，凭证仅存于本地环境变量或本地配置文件，绝不上传第三方服务器。

---

## 🧱 技术栈与架构

- **语言**：Rust 2021
- **桌面/Web 框架**：Tauri 2.x
- **后端**：axum + tower-http（本地 HTTP 服务器）、tokio（异步运行时）
- **网络/数据**：reqwest（JSON）、serde / serde_json
- **错误处理**：anyhow、async-trait

项目采用 Cargo **workspace** 结构，包含两个 crate：

| Crate | 职责 |
| :--- | :--- |
| `veloxmeter-core` | 核心库：数据模型、Provider 抽象层、三种 Fetch 实现、OpenCode Go / Zed AI Provider |
| `veloxmeter-tauri` | Tauri 桌面应用入口，内置 axum Web 服务器，提供 REST API 与前端的静态文件服务 |

### 架构流程

```
┌─────────────────────────────┐
│  veloxmeter-tauri (Tauri)   │
│  ├─ axum HTTP Server (随机端口)
│  ├─ Webview 加载 http://localhost:{PORT}
│  └─ 系统托盘 (显示窗口/打开浏览器/退出)
└──────────────┬──────────────┘
               │ HTTP API
┌──────────────▼──────────────┐
│      veloxmeter-core        │
│  ├─ UsageProvider trait     │
│  ├─ FetchMethod: Api /      │
│  │   CookieCurl / Browser   │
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

### 3. 运行

```bash
cargo run --release
```

启动后：
- 自动打开 Tauri 桌面窗口（仪表盘）。
- 同时可在浏览器访问本地 HTTP 服务器地址（`http://localhost:{PORT}`）使用相同 WebUI。
- 右击系统托盘图标可：显示窗口 / 打开浏览器 / 退出。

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

仪表盘以卡片形式展示各 Provider 用量，每卡片含进度条、百分比与用量数值：

```text
OpenCode Go  ·  Go Subscription
[███░░░░░░░] 30.8%
$18.50 / $60.00 USD
  5-Hour: $2.40 / $12.00 | Monthly: $18.50
  Reset: 2026-08-02 00:00 UTC

Zed AI  ·  Zed Pro
[██░░░░░░░░] 21.3%
$3.20 / $15.00 USD
  Included Credit: $5.00 | Spending Cap: $10
  Reset: 2026-08-15
```

---

## 🧩 支持的服务 (Providers)

| Provider | 环境变量 | 获取方式 | 支持状态 |
| :--- | :--- | :--- | :---: |
| **OpenCode Go** | `OPENCODE_API_KEY`<br>`OPENCODE_COOKIE` + `OPENCODE_URL` | API / Cookie+cURL | ✅ 已规划 |
| **Zed AI** | `ZED_TOKEN`（或 `ZED_API_KEY`）<br>`ZED_COOKIE` + `ZED_URL` | API / Cookie+cURL | ✅ 已规划 |
| **Cursor** | `CURSOR_TOKEN` | — | 🛠️ 计划中 |
| **GitHub Copilot** | `GITHUB_TOKEN` | — | 🛠️ 计划中 |

---

## 🔌 REST API

后端 HTTP 服务器提供以下端点：

| 方法 | 路径 | 说明 |
| :--- | :--- | :--- |
| GET | `/api/usage` | 返回所有 Provider 的用量 JSON |
| GET | `/api/usage/{provider}?method={method}` | 返回指定 Provider 用量（可选获取方式） |
| GET | `/api/providers` | 返回支持的 Provider 列表及可用获取方式 |
| POST | `/api/credentials` | 保存凭证到本地配置文件 |
| GET | `/api/credentials` | 返回已保存凭证（敏感信息掩码） |

---

## 🛠️ 拓展开发 (Add Custom Provider)

在 `veloxmeter-core/src/provider/` 下新建实现文件，并实现 `UsageProvider` Trait：

```rust
use async_trait::async_trait;
use anyhow::Result;

#[async_trait]
pub trait UsageProvider {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn supported_methods(&self) -> Vec<FetchMethod>;
    async fn fetch_usage(&self, method: &FetchMethod) -> Result<Vec<UsageInfo>, ProviderError>;
}
```

三种获取方式由 `FetchMethod` 枚举约束：

```rust
pub enum FetchMethod {
    Api,
    CookieCurl,
    Browser,
}
```

---

## 📄 开源许可

本项目遵循 [MIT License](LICENSE) 开源协议。隶属于 **VeloxLLM** 开源项目。
