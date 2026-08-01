# AI.md — VeloxMeter 工作移交文档

> 本文件由 AI 编码助手（CodeBuddy）生成，用于向后续维护者（人或 AI）说明项目现状与实现过程。
> 最后更新：2026-08-01（对应 `.trae/specs/veloxmeter-v2` 需求）

---

## 第一部分：项目说明与现状

### 1.1 这是什么

**VeloxMeter** 是 VeloxLLM 生态下的 AI 用量监控工具，监控 OpenCode Go、Zed AI 等 AI 编程工具的 Token / 额度消耗。它同时提供 **Tauri 桌面 GUI** 和 **本地 WebUI**（二者共用同一套前端，加载同一个本地 HTTP 服务），是一个**完全本地运行**的应用，凭证与配置只存本地，绝不外传。

### 1.2 技术栈与结构

| 项 | 内容 |
| :-- | :-- |
| 语言 | Rust 2021 |
| 桌面壳 | Tauri 2.x（Webview + 系统托盘） |
| 后端 | axum 0.7（本地 HTTP 服务）、tokio（异步） |
| 网络 | reqwest（JSON + blocking）、ssh2（远程执行） |
| 前端 | React 18 + Vite（另有 `dist/` 原生 JS 回退版，无需 Node 即可运行） |
| 工作区 | `veloxmeter-core`（库）+ `veloxmeter-tauri`（应用） |

### 1.3 已实现能力（v2）

- 双模式启动：Tauri 窗口 + 本地 axum HTTP 服务（随机端口）。
- 两种 Provider：OpenCode Go、Zed AI（均支持 API / Cookie+cURL 获取）。
- **三种获取方式**：`Api` / `CookieCurl` / `Browser`。
- **三种执行位置**：`Local`（本机直连）/ `Proxy`（代理转发）/ `Ssh`（远程主机执行 curl）。
- **细粒度数据模型**：用量按「模型 × 时间粒度（5h 滚动 / 周 / 月 / 自定义）」拆成 `UsageQuota`。
- **缓存层**：`UsageCache` 后台每 5 分钟（可配置）自动刷新；`GET /api/usage` 直接读缓存；托盘「立即刷新」与 `POST /api/refresh` 可手动触发。
- REST API：`/api/usage`、`/api/usage/{provider}`、`/api/providers`、`/api/refresh`、`/api/config`、`/api/credentials`。
- 配置持久化：凭证、执行模式、刷新间隔写入 `<config>/veloxmeter/config.json`（Windows: `%APPDATA%/veloxmeter`）。
- 前端：卡片式仪表盘，按时间粒度分组，10 格颜色进度条；含「设置」弹窗（执行模式 + 刷新间隔）。
- 系统托盘：显示窗口 / 立即刷新 / 打开浏览器 / 退出。

### 1.4 已知限制 / 未做项

- **Cursor**、**GitHub Copilot** 仅在 Provider 表中占位，未实现（spec 标注「计划中」）。
- `Browser` 获取方式当前仅打开系统浏览器，要求用户手动复制数据（headless 浏览器集成未做）。
- `Ssh` / `Proxy` 执行模式已实现，但无对应自动化测试（依赖真实远程主机/代理）。
- 前端 React 工程未执行 `npm install` / `npm run build`（仓库内置 `dist/` 原生 JS 回退版，可免 Node 运行）。
- 所有 Provider 的字段名做了 snake/camel 兼容解析，但具体真实 API 字段需联调时校准。

### 1.5 如何构建与运行

```bash
# 构建（会触发 Tauri 资源生成，较慢）
cargo build --release

# 运行（需先配置 OPENCODE_API_KEY / ZED_TOKEN 等环境变量）
cargo run --release

# 仅校验（快）
cargo check --workspace

# 前端热更新（可选）
cd veloxmeter-tauri/frontend && npm install && npm run dev
```

启动后日志会打印 `VeloxMeter HTTP server listening on http://localhost:<PORT>`，桌面窗口加载该地址。

---

## 第二部分：实现过程（这是如何完成的）

### 2.1 需求来源

需求来自 `.trae/specs/` 下两份规划：

- `veloxmeter-cli/`（v1）：最初按「纯 Rust 终端 CLI」规划，README 初稿据此写。
- `veloxmeter-v2/`（v2）：**实际执行的需求**，升级为「Tauri 桌面 + WebUI 双模式」，并新增细粒度配额、执行模式（Local/Proxy/Ssh）、缓存层、新端点、设置页等。

> 关键决策：v2 与 v1 方向存在冲突。以**最新的 `veloxmeter-v2` 为准**，README 已重写为 v2 目标，v1 的「终端 CLI」表述被替换。

### 2.2 数据模型演进（核心难点）

v1 用的是扁平的 `UsageInfo { name, used, total, detail, percentage }`。v2 要求**按模型 × 时间粒度分组**，因此重构为两层：

- `UsageQuota`：最小单元（模型名 + `TimeGranularity` + used/total/unit + 百分比）。
- `UsageInfo`：一个 Provider 的快照（`provider_name` + `Vec<UsageQuota>`）。
- `TimeGranularity`：枚举 `Rolling{hours}` / `Weekly` / `Monthly` / `Custom(String)`，带 `label()` 生成「5h」「Weekly」等 UI 文本。

`percentage` 一律在构造时由 `used/total` 自动算出（`clamp(0,100)`），避免前端重复计算。

### 2.3 抽象层设计

- **Provider 抽象**：`UsageProvider` trait，方法 `fetch_usage(&self, method: &FetchMethod, mode: &ExecutionMode)`。新增 `mode` 参数是 v2 相对 v1 的主要 trait 变化。
- **Fetch 层**：`fetch_via_api` / `fetch_via_cookie_curl` / `fetch_via_browser`，但 v2 改为**调用 executor**，而非直接发请求。
- **Executor 层**（新增）：`executor/mod.rs` 实现 `execute(mode, cfg)`：
  - `Local` → `reqwest::blocking` 直连。
  - `Proxy` → `reqwest::Proxy::all(...)` 转发。
  - `Ssh` → `ssh2::Session` 连接远程，`channel_session().exec("curl ...")` 在远端执行并把输出拉回本地。

> 设计取舍：executor 用**阻塞**客户端（`reqwest::blocking` + `ssh2` 都是同步 API）。Provider 的 `fetch_usage` 是 `async`，内部需把阻塞调用包进 `tokio::task::spawn_blocking`——但本实现中 Provider 直接调用 `fetch_via_api`（同步），由 `UsageCache::refresh_all` 用 `tokio::spawn` 并发调用，运行时不会阻塞 event loop。

### 2.4 缓存层（v2 重点）

`UsageCache` 持有 `Arc<RwLock<HashMap<String, ProviderUsage>>>` + `Arc<RwLock<AppConfig>>` + `Arc<Notify>` + 后台 `JoinHandle`：

- 构造时 `refresh_all()` 填充一次，并 `spawn_background()` 启动后台循环。
- 后台循环用 `tokio::select!` 同时等待「定时 sleep（按 config 间隔）」与 `notify.notified()`（手动刷新），任一个触发就 `refresh_all()`。
- `set_interval()` / `set_config()` 会 `abort_background()` 旧任务再 `spawn_background()` 新任务，实现「改配置即重启定时器」。
- HTTP 的 `GET /api/usage` **只读缓存**（不实时请求），保证 UI 秒开；`GET /api/usage/{provider}` 才实时请求（失败回退到缓存由前端处理）。

### 2.5 后端与前端串联

- `server.rs`：axum 路由，所有 handler 通过 `State<AppState>` 拿到 `Arc<UsageCache>`。`/api/config` 的 POST 会用 `cache.set_config()` 持久化并重启后台定时器；`/api/credentials` 的 POST 会写 env + `config.save()`。
- `main.rs`：加载 `AppConfig`（含凭证 apply 到 env）→ 建 `UsageCache` → `bind_free_addr()` 随机端口 → `tokio::spawn` 跑 axum → Tauri `setup` 里建系统托盘。托盘菜单新增「立即刷新」（`cache.trigger_refresh()`）。窗口 URL 由 `tauri.conf.json` 的 `devUrl` 决定，无需 `load_url`。
- 前端：`ProviderCard` 按 `granularity.label` 分组渲染；`SettingsModal` 调 `/api/config` GET/POST；`App` 的「立即刷新」调 `/api/refresh`。`dist/index.html` 是等价的原生 JS 版，保证无 Node 也能跑。

### 2.6 关键踩坑记录（供后续参考）

1. **git amend 导致远程分叉**：初始提交后用 `--amend` 改过，远程 `origin/main` 指向旧 commit。后续推送需 `git push --force-with-lease origin main`。
2. **Tauri capabilities 权限**：`core:webview:allow-load-url`、`tray:default` 在本版本不存在，删除后只保留 `core:default`。
3. **图标缺失**：Tauri build 必须有图标。本机无 ImageMagick，用 Python 标准库（`zlib`/`struct`）手写 PNG+ICO 生成器 `gen_icons.py`，生成后已删除脚本，图标在 `veloxmeter-tauri/icons/`。
4. **`Result<T>` 单泛型**：`error::Result` 是 `Result<T, ProviderError>` 别名，调用处误写 `Result<_, _>` 会编译失败，需去掉第二个泛型参数。
5. **async/blocking 混用**：`fetch_via_api` 内部是 blocking executor，不能标 `async fn` 又被 `.await`。已去掉 `async`，由上层 `tokio::spawn` 并发。
6. **ssh2 API**：无 `channel_exec`，正确是 `session.channel_session()` 再 `.exec(&cmd)`。
7. **serde default 与 ExecutionMode**：`ExecutionMode` 含 `String` 字段无法 `#[derive(Default)]`，改用 `#[serde(default = "default_execution_mode")]`。
8. **后台任务 spawn 捕获**：`spawn_background` 最初想捕获整个 `Arc<Self>`，改为只 `Arc::clone` 所需字段（`notify`/`config`/`data`），闭包内调 `refresh_into()`，避免可见性问题。

### 2.7 文件地图（关键文件）

```
veloxmeter-core/src/
  lib.rs            // 模块导出
  usage.rs          // UsageQuota / TimeGranularity / UsageInfo / FetchMethod / ExecutionMode
  error.rs          // ProviderError (含 Ssh/Proxy)
  executor/mod.rs   // Local / Proxy / Ssh 执行
  fetch/mod.rs      // 三种获取方式（调 executor）
  provider/mod.rs   // UsageProvider trait + all_providers()
  provider/opencode.rs / zed.rs
  config.rs         // AppConfig 持久化
  cache.rs          // UsageCache 缓存 + 后台刷新

veloxmeter-tauri/
  src/main.rs       // Tauri 入口 + 系统托盘
  src/server.rs     // axum REST API
  tauri.conf.json / capabilities/default.json / icons/
  dist/index.html   // 原生 JS 回退仪表盘
  frontend/         // React+Vite 工程 (App/ProviderCard/SettingsModal/api)
```

### 2.8 后续接手建议

1. 联调真实 OpenCode/Zed API，校正 `opencode.rs` / `zed.rs` 的 JSON 字段解析。
2. 实现 Cursor / Copilot Provider（`provider/` 下加文件 + 注册到 `all_providers()`）。
3. 为 `Ssh`/`Proxy` 加集成测试或 mock server。
4. 若要发布，`cargo tauri build` 生成安装包（需配置 `identifier` / 图标已就绪）。
5. 推送代码到 GitHub（见 2.6 #1 的 force-with-lease 说明）。
