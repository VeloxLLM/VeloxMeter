# VeloxMeter Spec

## Why

VeloxLLM 生态系统中缺少一个统一的桌面工具来实时检测和监控多个 AI 编码工具的用量与额度。开发者需要以多种方式（API、Cookie+cURL、浏览器自动化）获取 OpenCode Go 和 Zed AI 的配额使用情况，并同时拥有**桌面 GUI** 和 **WebUI** 两种访问方式。

## What Changes

- 新建 Rust workspace 项目 `veloxmeter`，包含两个 crate：`veloxmeter-core`（核心库）、`veloxmeter-tauri`（Tauri 桌面应用入口，内置 Web 服务器）
- 实现 Provider 模式架构：定义 `UsageProvider` async trait，支持多平台扩展
- 每个 Provider 支持三种获取方式：**API 调用**、**Cookie+cURL 抓取**、**浏览器自动化**
- 首期支持 OpenCode Go（5-Hour 额度 + Monthly 额度）和 Zed AI（Included Credit + Custom Spending Limit）
- **双模式同时启动**：GUI 桌面窗口 + 本地 HTTP 服务器
- **GUI 套壳 WebUI**：Tauri webview 直接加载本地 WebUI 地址，前端通过 HTTP API 与后端通信（无需 Tauri invoke）
- 并发查询：使用 `tokio::spawn` 同时查询所有已配置的 Provider
- 配置读取：优先从环境变量读取凭证，未配置则自动降级尝试其他获取方式

## Impact

- 新项目，无已有代码影响
- 技术栈：Rust 2021, Tauri 2.x, tokio, reqwest, serde, anyhow, async-trait, axum, tower-http

## ADDED Requirements

### Requirement: 项目结构

系统 SHALL 提供 Cargo workspace 结构，包含 `veloxmeter-core` 和 `veloxmeter-tauri` 两个 crate。

#### Scenario: 编译
- **GIVEN** 用户克隆项目
- **WHEN** 执行 `cargo build`
- **THEN** 两个 crate 均编译成功，生成 Tauri 桌面应用

### Requirement: 双模式同时启动

系统 SHALL 在启动时同时开启 GUI 桌面窗口和本地 HTTP 服务器。

#### Scenario: 启动流程
- **GIVEN** 用户启动应用
- **WHEN** 应用初始化
- **THEN** 1）启动 axum HTTP 服务器（随机端口）；2）打开 Tauri 桌面窗口，webview 加载 `http://localhost:{PORT}`；3）系统托盘图标显示

#### Scenario: 浏览器访问
- **GIVEN** 应用正在运行
- **WHEN** 用户在浏览器中访问 `http://localhost:{PORT}`
- **THEN** 加载与 GUI 完全相同的仪表盘页面

#### Scenario: 系统托盘
- **GIVEN** 应用正在运行
- **WHEN** 用户右击系统托盘图标
- **THEN** 显示菜单：显示窗口、打开浏览器、退出

### Requirement: GUI 套壳 WebUI

Tauri 桌面窗口不注册 invoke 命令，仅作为 WebUI 的壳。

#### Scenario: 零 invoke
- **GIVEN** Tauri 应用启动
- **WHEN** 检查 Tauri 命令注册
- **THEN** 不注册任何 Tauri invoke 命令，所有前后端通信走 HTTP API

#### Scenario: 前端一致性
- **GIVEN** 前端在 GUI 或浏览器中运行
- **WHEN** 执行任何操作
- **THEN** 行为完全一致，因为都通过 HTTP API 与后端通信

### Requirement: FetchMethod 枚举

系统 SHALL 定义 `FetchMethod` 枚举，支持三种获取方式。

#### Scenario: 三种方式
- **GIVEN** 用户查询 Provider 用量
- **WHEN** 执行查询
- **THEN** 支持 `Api`、`CookieCurl`、`Browser` 三种方式

### Requirement: 自动降级策略

每个 Provider 可注册多个 FetchStrategy，系统自动选择可用策略。

#### Scenario: 自动降级
- **GIVEN** Provider 注册了 API 和 CookieCurl 两种策略
- **WHEN** API 凭证未配置
- **THEN** 自动降级尝试 CookieCurl 策略

### Requirement: API 获取方式

系统 SHALL 支持通过 REST API 获取用量数据。

#### Scenario: 有 API Key
- **GIVEN** 环境变量 `OPENCODE_API_KEY` 或 `ZED_TOKEN` 已配置
- **WHEN** 执行 API 查询
- **THEN** 返回结构化用量数据

### Requirement: Cookie+cURL 获取方式

系统 SHALL 支持通过 Cookie 和 HTTP 请求抓取用量页面数据。

#### Scenario: 有 Cookie 配置
- **GIVEN** 环境变量 `{PROVIDER}_COOKIE` 和 `{PROVIDER}_URL` 已配置
- **WHEN** 执行 CookieCurl 查询
- **THEN** 发送带 Cookie 的 HTTP 请求，解析 HTML/JSON 提取用量数据

### Requirement: 浏览器自动化获取方式

系统 SHALL 支持通过浏览器自动访问用量页面获取数据。

#### Scenario: 浏览器获取
- **GIVEN** 用户选择 Browser 方式
- **WHEN** 执行查询
- **THEN** 打开浏览器访问对应 Provider 的用量页面，提取数据

### Requirement: OpenCode Go Provider

系统 SHALL 支持查询 OpenCode Go 的 5-Hour 额度和 Monthly 额度用量。

#### Scenario: 成功查询
- **GIVEN** 至少一种获取方式可用
- **WHEN** 执行查询
- **THEN** 返回 5-Hour 和 Monthly 的用量信息（used, total, percentage）

### Requirement: Zed AI Provider

系统 SHALL 支持查询 Zed AI 的 Included Credit 与 Custom Spending Limit 用量。

#### Scenario: 成功查询
- **GIVEN** 至少一种获取方式可用
- **WHEN** 执行查询
- **THEN** 返回 Included Credit 和 Custom Spending Limit 的用量信息

### Requirement: 并发查询

系统 SHALL 使用 `tokio::spawn` 并发查询所有已配置的 Provider。

#### Scenario: 并发执行
- **GIVEN** 多个 Provider 已配置
- **WHEN** 执行查询
- **THEN** 所有 Provider 的查询任务并发执行，总耗时接近最慢的单个查询

### Requirement: REST API 端点

后端 HTTP 服务器 SHALL 提供以下 REST API 端点。

#### Scenario: 查询所有用量
- **GIVEN** 服务器运行中
- **WHEN** `GET /api/usage`
- **THEN** 返回所有 Provider 的用量 JSON 数据

#### Scenario: 查询指定 Provider
- **GIVEN** 服务器运行中
- **WHEN** `GET /api/usage/{provider}?method={method}`
- **THEN** 返回指定 Provider 的用量 JSON 数据

#### Scenario: 获取 Provider 列表
- **GIVEN** 服务器运行中
- **WHEN** `GET /api/providers`
- **THEN** 返回所有支持的 Provider 名称、描述及可用获取方式

#### Scenario: 保存凭证
- **GIVEN** 服务器运行中
- **WHEN** `POST /api/credentials`
- **THEN** 保存凭证到配置文件

#### Scenario: 获取凭证
- **GIVEN** 服务器运行中
- **WHEN** `GET /api/credentials`
- **THEN** 返回已保存的凭证（掩码敏感信息）

### Requirement: WebUI 仪表盘

前端 SHALL 展示用量仪表盘，包含进度条和动态着色。

#### Scenario: 仪表盘页面
- **GIVEN** 用户打开应用（GUI 或浏览器）
- **WHEN** 页面加载
- **THEN** 显示卡片式布局，每个 Provider 用量卡片包含进度条、百分比、用量数值

#### Scenario: 进度条着色
- **GIVEN** 用量百分比为 P%
- **WHEN** 渲染进度条
- **THEN** 显示 10 格进度条，P < 70% 绿色，70% <= P <= 90% 黄色，P > 90% 红色

#### Scenario: 刷新数据
- **GIVEN** 用户点击刷新按钮
- **WHEN** 触发
- **THEN** 调用 `GET /api/usage` 更新前端显示

#### Scenario: 设置页面
- **GIVEN** 用户导航到设置页
- **WHEN** 页面加载
- **THEN** 可配置各 Provider 的 API Key、Cookie、URL 等凭证信息

## MODIFIED Requirements

N/A

## REMOVED Requirements

N/A