# VeloxMeter Spec v2

## Version History

| Version | Date | Changes |
|---------|------|---------|
| v2 | 2026-08-01 | 用量细化到最小粒度配额项；新增 5 分钟自动刷新；新增三种执行模式（Local/Proxy/SSH） |

## Why

VeloxLLM 生态系统中缺少一个统一的桌面工具来实时检测和监控多个 AI 编码工具的用量与额度。开发者需要查看各 Provider 下**细粒度配额项**（如按模型、按时段）的用量，并支持通过**本地**、**代理**或 **SSH 远程服务器**三种方式执行数据获取，同时默认每 5 分钟自动刷新。

## What Changes

- 新建 Rust workspace 项目 `veloxmeter` v2，包含两个 crate：`veloxmeter-core`（核心库）、`veloxmeter-tauri`（Tauri 桌面应用入口，内置 Web 服务器）
- 实现 Provider 模式架构：定义 `UsageProvider` async trait，支持多平台扩展
- 每个 Provider 支持三种获取方式：**API 调用**、**Cookie+cURL 抓取**、**浏览器自动化**
- 每种获取方式支持三种**执行模式**：**Local**（本地直连）、**Proxy**（通过代理服务器）、**SSH**（通过远程服务器执行）
- 用量数据**细化到最小配额单位**：每个 Provider 返回多个 `UsageQuota` 项，每个项包含名称、时间粒度（Rolling/Weekly/Monthly）、已用量、总量、单位
- 首期支持 OpenCode Go（滚动 5 小时、每周、每月额度）和 Zed AI（Included Credit、Custom Spending Limit）
- **默认 5 分钟自动刷新**：后台定时任务缓存结果，API 返回最新缓存
- **双模式同时启动**：GUI 桌面窗口 + 本地 HTTP 服务器
- **GUI 套壳 WebUI**：Tauri webview 直接加载本地 WebUI 地址，前端通过 HTTP API 与后端通信
- 系统配置：支持通过 WebUI 设置页配置凭证、代理、SSH 连接、刷新间隔

## Impact

- 新项目，无已有代码影响
- 技术栈：Rust 2021, Tauri 2.x, tokio, reqwest, serde, anyhow, async-trait, axum, tower-http, ssh2（用于 SSH 执行模式）

## ADDED Requirements

### Requirement: 项目结构（v2）

系统 SHALL 提供 Cargo workspace 结构，包含 `veloxmeter-core` 和 `veloxmeter-tauri` 两个 crate。

#### Scenario: 编译
- **GIVEN** 用户克隆项目
- **WHEN** 执行 `cargo build`
- **THEN** 两个 crate 均编译成功，生成 Tauri 桌面应用

### Requirement: 双模式同时启动（v2）

系统 SHALL 在启动时同时开启 GUI 桌面窗口和本地 HTTP 服务器。

#### Scenario: 启动流程
- **GIVEN** 用户启动应用
- **WHEN** 应用初始化
- **THEN** 1）启动 axum HTTP 服务器（随机端口）；2）启动 5 分钟定时刷新任务；3）打开 Tauri 桌面窗口，webview 加载 `http://localhost:{PORT}`；4）系统托盘图标显示

#### Scenario: 浏览器访问
- **GIVEN** 应用正在运行
- **WHEN** 用户在浏览器中访问 `http://localhost:{PORT}`
- **THEN** 加载与 GUI 完全相同的仪表盘页面

#### Scenario: 系统托盘
- **GIVEN** 应用正在运行
- **WHEN** 用户右击系统托盘图标
- **THEN** 显示菜单：显示窗口、打开浏览器、立即刷新、退出

### Requirement: GUI 套壳 WebUI（v2）

Tauri 桌面窗口不注册 invoke 命令，仅作为 WebUI 的壳。

#### Scenario: 零 invoke
- **GIVEN** Tauri 应用启动
- **WHEN** 检查 Tauri 命令注册
- **THEN** 不注册任何 Tauri invoke 命令，所有前后端通信走 HTTP API

### Requirement: 细粒度用量模型（v2 新增）

系统 SHALL 定义 `UsageQuota` 结构体作为最小用量单位，包含 `TimeGranularity` 枚举。

#### Scenario: 配额结构
- **GIVEN** 一个 Provider 返回用量数据
- **WHEN** 数据结构化
- **THEN** 每个 `UsageQuota` 包含：name（配额名称）、granularity（时间粒度）、used（已用量）、total（总量）、unit（单位）

#### Scenario: 时间粒度
- **GIVEN** 系统定义时间粒度
- **WHEN** 枚举取值
- **THEN** 支持 `Rolling { hours: u32 }`、`Weekly`、`Monthly`、`Custom(String)` 四种变体

#### Scenario: 示例数据
- **GIVEN** OpenCode Go Provider
- **WHEN** 返回配额列表
- **THEN** 包含：`GPT-4 Turbo (5h Rolling)`、`GPT-4 Turbo (Monthly)`、`Claude 3.5 (5h Rolling)`、`Claude 3.5 (Monthly)` 等细粒度项

### Requirement: 执行模式（v2 新增）

系统 SHALL 支持三种执行模式：Local、Proxy、SSH。

#### Scenario: Local 模式
- **GIVEN** 用户选择 Local 模式
- **WHEN** 执行数据获取
- **THEN** 直接在本地机器上发起 HTTP 请求

#### Scenario: Proxy 模式
- **GIVEN** 用户配置了代理服务器
- **WHEN** 执行数据获取
- **THEN** 通过指定的 HTTP/SOCKS 代理服务器转发请求

#### Scenario: SSH 模式
- **GIVEN** 用户配置了 SSH 连接
- **WHEN** 执行数据获取
- **THEN** 通过 SSH 连接到远程服务器，在远程执行 curl/HTTP 请求，返回结果到本地

### Requirement: 自动刷新（v2 新增）

系统 SHALL 默认每 5 分钟自动刷新所有 Provider 的用量数据。

#### Scenario: 定时刷新
- **GIVEN** 应用启动
- **WHEN** 定时器触发
- **THEN** 后台并发查询所有已配置 Provider 的用量，更新缓存

#### Scenario: 手动刷新
- **GIVEN** 用户点击刷新按钮
- **WHEN** 触发
- **THEN** 立即重新查询，更新缓存，前端更新显示

#### Scenario: 缓存命中
- **GIVEN** API 请求到达
- **WHEN** 查询用量
- **THEN** 返回缓存中的最新数据（非实时查询）

#### Scenario: 可配置刷新间隔
- **GIVEN** 用户进入设置页
- **WHEN** 修改刷新间隔
- **THEN** 定时器更新为新的间隔（单位：秒）

### Requirement: FetchMethod 枚举（v2）

系统 SHALL 定义 `FetchMethod` 枚举，支持三种获取方式。

#### Scenario: 三种方式
- **GIVEN** 用户查询 Provider 用量
- **WHEN** 执行查询
- **THEN** 支持 `Api`、`CookieCurl`、`Browser` 三种方式

### Requirement: API 获取方式（v2）

系统 SHALL 支持通过 REST API 获取用量数据。

#### Scenario: 有 API Key
- **GIVEN** 环境变量或配置文件中 API Key 已配置
- **WHEN** 执行 API 查询
- **THEN** 返回结构化用量数据

### Requirement: Cookie+cURL 获取方式（v2）

系统 SHALL 支持通过 Cookie 和 HTTP 请求抓取用量页面数据。

#### Scenario: 有 Cookie 配置
- **GIVEN** Cookie 和 URL 已配置
- **WHEN** 执行 CookieCurl 查询
- **THEN** 发送带 Cookie 的 HTTP 请求，解析 HTML/JSON 提取用量数据

### Requirement: 浏览器自动化获取方式（v2）

系统 SHALL 支持通过浏览器自动访问用量页面获取数据。

#### Scenario: 浏览器获取
- **GIVEN** 用户选择 Browser 方式
- **WHEN** 执行查询
- **THEN** 打开浏览器访问对应 Provider 的用量页面，提取数据

### Requirement: OpenCode Go Provider（v2）

系统 SHALL 支持查询 OpenCode Go 的细粒度配额用量。

#### Scenario: 配额项
- **GIVEN** OpenCode API 可用
- **WHEN** 查询用量
- **THEN** 返回多个 `UsageQuota` 项，涵盖不同模型（GPT-4、Claude 等）在不同时间粒度（Rolling 5h、Weekly、Monthly）的用量

### Requirement: Zed AI Provider（v2）

系统 SHALL 支持查询 Zed AI 的细粒度配额用量。

#### Scenario: 配额项
- **GIVEN** Zed API 可用
- **WHEN** 查询用量
- **THEN** 返回多个 `UsageQuota` 项，涵盖不同模型在不同时间粒度的用量

### Requirement: 并发查询（v2）

系统 SHALL 使用 `tokio::spawn` 并发查询所有已配置的 Provider。

#### Scenario: 并发执行
- **GIVEN** 多个 Provider 已配置
- **WHEN** 执行查询
- **THEN** 所有 Provider 的查询任务并发执行，总耗时接近最慢的单个查询

### Requirement: REST API 端点（v2）

后端 HTTP 服务器 SHALL 提供以下 REST API 端点。

#### Scenario: 查询所有用量
- **GIVEN** 服务器运行中
- **WHEN** `GET /api/usage`
- **THEN** 返回缓存中所有 Provider 的细粒度用量 JSON 数据

#### Scenario: 查询指定 Provider
- **GIVEN** 服务器运行中
- **WHEN** `GET /api/usage/{provider}?method={method}&mode={mode}`
- **THEN** 返回指定 Provider 的用量 JSON 数据（method=api/cookie-curl/browser，mode=local/proxy/ssh）

#### Scenario: 立即刷新
- **GIVEN** 服务器运行中
- **WHEN** `POST /api/refresh`
- **THEN** 触发立即刷新，返回新数据

#### Scenario: 获取 Provider 列表
- **GIVEN** 服务器运行中
- **WHEN** `GET /api/providers`
- **THEN** 返回所有支持的 Provider 名称、描述、可用获取方式及可用执行模式

#### Scenario: 配置管理
- **GIVEN** 服务器运行中
- **WHEN** `GET /api/config` 和 `POST /api/config`
- **THEN** 读取/保存完整配置（凭证、代理、SSH、刷新间隔等）

### Requirement: WebUI 仪表盘（v2）

前端 SHALL 展示细粒度用量仪表盘，包含进度条和动态着色。

#### Scenario: 仪表盘页面
- **GIVEN** 用户打开应用（GUI 或浏览器）
- **WHEN** 页面加载
- **THEN** 显示卡片式布局，每个 Provider 分组展示，配额项按粒度分组

#### Scenario: 进度条着色
- **GIVEN** 用量百分比为 P%
- **WHEN** 渲染进度条
- **THEN** 显示 10 格进度条，P < 70% 绿色，70% <= P <= 90% 黄色，P > 90% 红色

#### Scenario: 配额项展开
- **GIVEN** 用户点击 Provider 卡片
- **WHEN** 展开
- **THEN** 显示该 Provider 下所有细粒度配额项（按模型、按时段）

#### Scenario: 设置页面
- **GIVEN** 用户导航到设置页
- **WHEN** 页面加载
- **THEN** 可配置：凭证信息、执行模式（Local/Proxy/SSH）、代理地址、SSH 连接参数、刷新间隔

## MODIFIED Requirements

N/A

## REMOVED Requirements

N/A