# Tasks (v2)

- [ ] Task 1: Workspace 骨架搭建 — 创建 Cargo workspace 和两个 crate 的目录结构与 Cargo.toml
  - 创建根目录 `Cargo.toml`（workspace），声明 `veloxmeter-core`、`veloxmeter-tauri` 成员
  - 创建 `veloxmeter-core/Cargo.toml`：tokio (full), reqwest (json, socks), serde/serde_json, anyhow, async-trait, ssh2
  - 创建 `veloxmeter-core/src/lib.rs` 桩文件
  - 创建 `veloxmeter-tauri/Cargo.toml`：依赖 core + tauri 2.x, axum, tower-http, tokio, serde
  - 创建 `veloxmeter-tauri/src/main.rs` 桩文件
  - 确保 `cargo build` 通过

- [ ] Task 2: 核心数据模型 — 定义 `UsageQuota`、`TimeGranularity`、`FetchMethod`、`ExecutionMode`、`ProviderError`
  - 在 `veloxmeter-core/src/usage.rs` 中定义：
    - `UsageQuota` 结构体：name, granularity, used, total, unit
    - `TimeGranularity` 枚举：Rolling { hours: u32 }, Weekly, Monthly, Custom(String)
    - `UsageInfo` 结构体：provider_name, quotas: Vec<UsageQuota>
    - `ColorLevel` 枚举，`color_level()` 方法
  - 定义 `FetchMethod` 枚举：Api, CookieCurl, Browser
  - 定义 `ExecutionMode` 枚举：Local, Proxy { url, auth_type, auth_value }, Ssh { host, port, user, auth_type, auth_value }
  - 在 `veloxmeter-core/src/error.rs` 中定义 `ProviderError` 枚举

- [ ] Task 3: Provider 抽象层 — 定义 `UsageProvider` async trait
  - 在 `veloxmeter-core/src/provider/mod.rs` 中定义 `UsageProvider` trait
  - trait 方法：`fn name()`, `fn description()`, `fn supported_methods()`, `fn supported_modes()`, `async fn fetch_usage(&self, method: &FetchMethod, mode: &ExecutionMode) -> Result<Vec<UsageQuota>, ProviderError>`
  - 使用 `async_trait` 宏

- [ ] Task 4: 执行模式实现层 — 实现 Local、Proxy、SSH 三种执行模式
  - 在 `veloxmeter-core/src/executor/mod.rs` 中定义 `Executor` trait
  - `execute_local`：使用 reqwest 直接发起 HTTP 请求
  - `execute_proxy`：使用 reqwest 配置代理（HTTP/SOCKS）发起请求
  - `execute_ssh`：使用 ssh2 crate 连接远程服务器，执行 curl 命令，返回结果
  - 每个执行模式接收 `FetchConfig`，返回原始响应字符串

- [ ] Task 5: Fetch 实现层 — 实现 API、CookieCurl、Browser 三种获取方式
  - 在 `veloxmeter-core/src/fetch/mod.rs` 中定义辅助函数
  - `fetch_via_api`：使用 API Key 和执行模式获取数据
  - `fetch_via_cookie_curl`：使用 Cookie 和执行模式获取数据，解析响应
  - `fetch_via_browser`：使用系统浏览器打开页面提取数据

- [ ] Task 6: OpenCode Go Provider — 实现细粒度配额查询
  - 在 `veloxmeter-core/src/provider/opencode.rs` 中实现 `UsageProvider` trait
  - 支持 API 方式（`OPENCODE_API_KEY` 环境变量）
  - 支持 CookieCurl 方式（`OPENCODE_COOKIE` + `OPENCODE_URL` 环境变量）
  - 返回多个 `UsageQuota`：按模型（GPT-4 Turbo、Claude 3.5 等）x 时间粒度（Rolling 5h、Weekly、Monthly）

- [ ] Task 7: Zed AI Provider — 实现细粒度配额查询
  - 在 `veloxmeter-core/src/provider/zed.rs` 中实现 `UsageProvider` trait
  - 支持 API 方式（`ZED_TOKEN` 环境变量）
  - 支持 CookieCurl 方式（`ZED_COOKIE` + `ZED_URL` 环境变量）
  - 返回多个 `UsageQuota`：按类型（Included Credit、Custom Spending Limit 等）x 时间粒度

- [ ] Task 8: 配置管理 — 实现 `AppConfig` 持久化
  - 在 `veloxmeter-core/src/config.rs` 中定义 `AppConfig` 结构体
  - 包含：credentials（凭证字典）、proxy（代理配置）、ssh（SSH 连接配置）、refresh_interval_secs（刷新间隔，默认 300）
  - 通过 `serde` 序列化/反序列化到 JSON 文件
  - 默认路径：`{config_dir}/veloxmeter/config.json`

- [ ] Task 9: 自动刷新缓存 — 实现定时刷新和缓存机制
  - 在 `veloxmeter-core/src/cache.rs` 中定义 `UsageCache`
  - 使用 `Arc<RwLock<>>` 存储缓存数据
  - 后台 tokio 任务：每 `refresh_interval_secs` 秒触发一次全量刷新
  - 手动刷新接口：`POST /api/refresh`
  - 缓存键：provider + method + mode

- [ ] Task 10: Tauri 后端 + HTTP 服务器 — 搭建 Tauri 项目，实现 axum 后端
  - 初始化 `veloxmeter-tauri` 的 Tauri 配置：`tauri.conf.json`、`capabilities/`
  - 创建 `src/main.rs`：启动 axum HTTP 服务器（随机端口），启动定时刷新任务
  - 注册 REST API 端点：
    - `GET /api/usage` — 返回缓存中所有 Provider 的细粒度用量
    - `GET /api/usage/{provider}` — 查询指定 Provider（可选 `?method=&mode=`）
    - `POST /api/refresh` — 立即刷新
    - `GET /api/providers` — 获取支持的 Provider 列表
    - `GET /api/config` — 获取配置
    - `POST /api/config` — 保存配置
  - 静态文件服务：提供前端构建产物
  - Tauri webview 加载 `http://localhost:{PORT}`
  - 实现系统托盘：显示窗口、打开浏览器、立即刷新、退出
  - **不注册任何 Tauri invoke 命令**

- [ ] Task 11: 前端 — React/Vue 用量仪表盘（v2 细化展示）
  - 创建前端项目（React 或 Vue），配置 Vite
  - 封装统一的 HTTP API 调用层
  - 实现仪表盘页面：Provider 卡片 + 细粒度配额展开列表
  - 每个配额项显示：名称、时间粒度标签、已用量/总量、单位、进度条（着色）
  - 实现刷新按钮（立即刷新 + 上次刷新时间）
  - 实现设置页面：凭证管理、执行模式配置、代理/SSH 参数、刷新间隔
  - 前端构建产物输出到 `veloxmeter-tauri/dist/` 供后端静态服务

# Task Dependencies

- [Task 1] 是基础依赖
- [Task 2] 依赖 [Task 1]
- [Task 3] 依赖 [Task 1, Task 2]
- [Task 4] 依赖 [Task 2]
- [Task 5] 依赖 [Task 4]
- [Task 6] 依赖 [Task 3, Task 5]
- [Task 7] 依赖 [Task 3, Task 5]
- [Task 8] 依赖 [Task 2]
- [Task 9] 依赖 [Task 6, Task 7, Task 8]
- [Task 10] 依赖 [Task 1, Task 9]
- [Task 11] 依赖 [Task 10]

并行分组建议：
- 第一轮：Task 1
- 第二轮（并行）：Task 2, Task 8
- 第三轮（并行）：Task 3, Task 4
- 第四轮：Task 5
- 第五轮（并行）：Task 6, Task 7
- 第六轮：Task 9
- 第七轮：Task 10
- 第八轮：Task 11