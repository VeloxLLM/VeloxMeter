# Tasks

- [ ] Task 1: Workspace 骨架搭建 — 创建 Cargo workspace 和两个 crate 的目录结构与 Cargo.toml
  - 创建根目录 `Cargo.toml`（workspace），声明 `veloxmeter-core`、`veloxmeter-tauri` 成员
  - 创建 `veloxmeter-core/Cargo.toml`：tokio (full), reqwest (json), serde/serde_json, anyhow, async-trait
  - 创建 `veloxmeter-core/src/lib.rs` 桩文件
  - 创建 `veloxmeter-tauri/Cargo.toml`：依赖 core + tauri 2.x, axum, tower-http, tokio
  - 创建 `veloxmeter-tauri/src/main.rs` 桩文件
  - 确保 `cargo build` 通过

- [ ] Task 2: 核心数据模型 — 定义 `UsageInfo`、`FetchMethod`、`ProviderError` 等核心类型
  - 在 `veloxmeter-core/src/usage.rs` 中定义 `UsageInfo`（name, used, total, percentage）
  - 定义 `ColorLevel` 枚举：Green, Yellow, Red，实现 `color_level()` 方法
  - 定义 `FetchMethod` 枚举：Api, CookieCurl, Browser
  - 在 `veloxmeter-core/src/error.rs` 中定义 `ProviderError` 枚举

- [ ] Task 3: Provider 抽象层 — 定义 `UsageProvider` async trait
  - 在 `veloxmeter-core/src/provider/mod.rs` 中定义 `UsageProvider` trait
  - trait 方法：`fn name()`, `fn description()`, `fn supported_methods()`, `async fn fetch_usage(&self, method: &FetchMethod) -> Result<Vec<UsageInfo>, ProviderError>`
  - 使用 `async_trait` 宏

- [ ] Task 4: Fetch 实现层 — 实现 API、CookieCurl、Browser 三种获取方式的基础设施
  - 在 `veloxmeter-core/src/fetch/mod.rs` 中定义辅助函数
  - `fetch_via_api`：使用 reqwest 发送带 API Key 的 HTTP 请求
  - `fetch_via_cookie_curl`：使用 reqwest 发送带 Cookie 的 HTTP 请求，解析响应
  - `fetch_via_browser`：使用系统浏览器打开页面提取数据

- [ ] Task 5: OpenCode Go Provider — 实现查询 5-Hour 和 Monthly 额度
  - 在 `veloxmeter-core/src/provider/opencode.rs` 中实现 `UsageProvider` trait
  - 支持 API 方式（`OPENCODE_API_KEY` 环境变量）
  - 支持 CookieCurl 方式（`OPENCODE_COOKIE` + `OPENCODE_URL` 环境变量）
  - 返回 `Vec<UsageInfo>`（5-Hour Quota, Monthly Quota）

- [ ] Task 6: Zed AI Provider — 实现查询 Included Credit 和 Custom Spending Limit
  - 在 `veloxmeter-core/src/provider/zed.rs` 中实现 `UsageProvider` trait
  - 支持 API 方式（`ZED_TOKEN` 环境变量）
  - 支持 CookieCurl 方式（`ZED_COOKIE` + `ZED_URL` 环境变量）
  - 返回 `Vec<UsageInfo>`（Included Credit, Custom Spending Limit）

- [ ] Task 7: Tauri 后端 + HTTP 服务器 — 搭建 Tauri 项目，实现 axum 后端，双模式同时启动
  - 初始化 `veloxmeter-tauri` 的 Tauri 配置：`tauri.conf.json`、`capabilities/`
  - 创建 `src/main.rs`：启动 axum HTTP 服务器（随机端口）
  - 注册 REST API 端点：
    - `GET /api/usage` — 查询所有 Provider 用量
    - `GET /api/usage/{provider}` — 查询指定 Provider 用量（可选 `?method=` 参数）
    - `GET /api/providers` — 获取支持的 Provider 列表
    - `POST /api/credentials` — 保存凭证
    - `GET /api/credentials` — 获取凭证（掩码）
  - 静态文件服务：提供前端构建产物
  - 获取可用端口，Tauri webview 加载 `http://localhost:{PORT}`
  - 实现系统托盘：显示窗口、打开浏览器、退出
  - **不注册任何 Tauri invoke 命令**

- [ ] Task 8: 前端 — React/Vue 用量仪表盘（通过 HTTP API 通信）
  - 创建前端项目（React 或 Vue），配置 Vite
  - 封装统一的 HTTP API 调用层（`/api/usage`, `/api/providers`, `/api/credentials`）
  - 实现仪表盘页面：卡片式布局展示所有 Provider 用量
  - 实现进度条组件，带颜色指示（<70% 绿，70%-90% 黄，>90% 红）
  - 实现刷新按钮
  - 实现设置页面：配置各 Provider 的凭证信息
  - 前端构建产物输出到 `veloxmeter-tauri/dist/` 供后端静态服务

# Task Dependencies

- [Task 1] 是基础依赖
- [Task 2] 依赖 [Task 1]
- [Task 3] 依赖 [Task 1, Task 2]
- [Task 4] 依赖 [Task 2]
- [Task 5] 依赖 [Task 3, Task 4]
- [Task 6] 依赖 [Task 3, Task 4]
- [Task 7] 依赖 [Task 1, Task 3, Task 4, Task 5, Task 6]
- [Task 8] 依赖 [Task 7]

并行分组建议：
- 第一轮：Task 1
- 第二轮（并行）：Task 2
- 第三轮（并行）：Task 3, Task 4
- 第四轮（并行）：Task 5, Task 6
- 第五轮：Task 7
- 第六轮：Task 8