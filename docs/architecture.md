# yep 项目架构设计文档

> **定位**：参考 [ok-oldking/ok-script](https://github.com/ok-oldking/ok-script) 的理念与能力，使用 **Rust** 构建的**一体化游戏/应用自动化运行时与桌面客户端**。  
> **核心差异**：`yep` 提供全部底层能力与统一客户端；适配不同游戏不再需要重新开发/打包客户端，只需编写或导入对应的 **Game Pack（游戏适配包 = 模板素材 + TypeScript/JS 用户脚本 + 声明式配置）**。

---

## 1. 设计目标与架构对比

| 维度 | ok-script (Python) | yep (Rust) |
| --- | --- | --- |
| **分发形态** | 每个游戏基于 `ok-script-app` 打包独立客户端 `.exe` | **单一统一客户端**，支持多 Game Pack 热切换与管理 |
| **游戏适配内容** | Python 工程 + 依赖 + 打包配置 | **Game Pack**：`pack.toml` + COCO 模板 + `.ts/.js` 脚本 |
| **脚本语言** | Python | **TypeScript / JavaScript**（内置 `oxc` 去类型 + `rquickjs` 执行，附带完整 `.d.ts`） |
| **模板匹配** | OpenCV (C++) | **纯 Rust 默认实现**（零 C++ 依赖，交叉编译极简） |
| **桌面 GUI** | PySide6 | **Tauri v2**（Rust 后端 + Web 前端），任务配置表单由脚本 Schema 自动生成 |
| **目标平台（一期）** | Windows + Android/ADB | **Windows（原生窗口 + 浏览器云游戏）**、**Linux（浏览器云游戏）**；架构预留 Android/ADB 扩展槽 |
| **AI / Vibe Coding** | 内建本地 MCP Server | **一等公民内建 MCP Server**，支持截图、类型查询、热重载、试跑、日志与视觉调试 |

---

## 2. 总体分层架构

```mermaid
flowchart TB
    subgraph Clients["入口与交互层"]
        GUI["apps/yep-desktop (Tauri v2 GUI)"]
        CLI["crates/yep-cli (无头 CLI)"]
        MCP["crates/yep-mcp (本地 MCP Server)"]
    end

    subgraph Runtime["核心运行时 (UI 无关)"]
        Core["crates/yep-core\nPack 管理 / 任务调度 / EventBus / 配置持久化 / 通知"]
        Script["crates/yep-script\nrquickjs + oxc (TS->JS) / 沙箱 / 协作取消 / .d.ts 生成"]
    end

    subgraph Capabilities["能力引擎层"]
        Vision["crates/yep-vision\n分辨率自适应 / COCO 模板匹配 / 颜色过滤 / ONNX OCR / YOLO"]
        Device["crates/yep-device\nCaptureBackend & InputBackend Trait"]
    end

    subgraph Backends["平台与设备后端"]
        CDP["Browser Cloud (CDP)\nWindows + Linux 通用"]
        Win["Windows Native\nWGC / BitBlt / DXGI\nPostMessage / SendInput"]
        Mock["Image / Replay\n离线单测与 CI"]
    end

    GUI --> Core
    GUI -.可选内置.-> MCP
    CLI --> Core
    CLI --> MCP
    MCP --> Core

    Core --> Script
    Script --> Vision
    Script --> Device
    Core --> Vision
    Core --> Device

    Device --> CDP
    Device --> Win
    Device --> Mock
```

### 核心解耦原则
1. **Core 与 UI 彻底隔离**：`yep-core` 不依赖 Tauri 或任何窗口系统，所有状态变化通过 `EventBus`（`tokio::sync::broadcast`）向外广播；Tauri 前端、CLI 和 MCP 都是 `yep-core` 的消费者。
2. **重计算在 Rust，编排在 TS**：截图缓冲、图像缩放、模板匹配、OCR/YOLO 推理全部在 Rust 中以零拷贝（`Arc<Frame>`）方式执行；TypeScript 脚本仅负责状态机、业务判断与动作编排。
3. **后端 Trait 化**：所有平台相关代码严格隔离在 `yep-device` 的子模块与 `#[cfg(target_os = "windows")]` 门控内，确保在 Linux 上可以无痛编译、开发与跑完整测试。

---

## 3. Cargo Workspace 目录规划

```text
yep/
├── Cargo.toml                  # Workspace 根配置
├── crates/
│   ├── yep-core/               # 运行时核心：Pack 加载、任务执行器、调度、配置、EventBus、日志、通知
│   ├── yep-device/             # 捕获与输入抽象 + 浏览器 CDP 后端 + 离线图源后端 (+ 后续 Windows 后端)
│   ├── yep-vision/             # 视觉管线：分辨率坐标映射、COCO 模板管理、纯 Rust 匹配、ONNX OCR/YOLO
│   ├── yep-script/             # 脚本运行时抽象 + rquickjs/oxc 实现 + Host API 绑定 + .d.ts 类型导出
│   ├── yep-mcp/                # 内建 MCP Server (Streamable HTTP + Bearer Token + 内置 Agent Skills)
│   └── yep-cli/                # 命令行入口：`yep run` / `yep mcp` / `yep pack` / `yep types`
├── apps/
│   └── yep-desktop/            # Tauri v2 桌面客户端（Phase 4）
├── sdk/
│   └── yep.d.ts                # 自动生成的全局/模块 TypeScript 类型定义
├── packs/                      # 示例游戏包
└── docs/
    └── architecture.md         # 本架构文档
```

---

## 4. 关键子系统设计

### 4.1 Game Pack（游戏适配包）规范

```text
packs/my-cloud-game/
├── pack.toml                   # 包清单：ID、版本、目标配置、参考分辨率、权限声明
├── assets/
│   ├── coco.json               # COCO 格式模板标注
│   └── images/                 # 参考分辨率下的截图/模板图
├── models/                     # 可选：专用 YOLO/分类 ONNX 模型
├── locales/
│   ├── zh-CN.json
│   └── en-US.json
└── scripts/
    ├── shared/                 # 公共模块
    └── tasks/                  # 任务入口
        ├── daily.ts            # OneTimeTask
        └── auto_skip.ts        # TriggerTask
```

### 4.2 脚本引擎层（`yep-script`）
- 抽象 `ScriptEngine` trait，默认实现 `QuickJsEngine`（`rquickjs` + `oxc` 纯 Rust TS 剥离，零 Node.js 依赖）。
- 支持 `CancellationToken` 绑定 QuickJS interrupt handler，即使死循环也能毫秒级终止。
- 导出 `sdk/yep.d.ts`，为 IDE 和 AI 代理提供精确类型补全。

### 4.3 设备捕获与输入层（`yep-device`）
- **Browser Cloud Gaming（CDP，Windows + Linux 通用）**：
  - **模式 1（默认，Phase 1 实现）**：自动拉起独立 Profile 的受控 Chromium/Chrome 浏览器（`--remote-debugging-port=0`），隔离登录态且免手动配置。
  - **模式 2（配置预留，后续实现）**：`attach_endpoint`（连接用户已开启调试端口的浏览器，如 `http://127.0.0.1:9222`），当前在配置模型中保留字段并在调用时明确返回 `NotImplemented` 提示。
- **Windows 原生窗口后端（Phase 3）**：`#[cfg(target_os = "windows")]` 门控下的 WGC / BitBlt / DXGI + PostMessage / SendInput。
- **Mock / Image 后端（Phase 1）**：支持静态图或内存画布，便于无浏览器环境下的单测与 CI。

### 4.4 视觉引擎（`yep-vision`，Phase 2）
- 纯 Rust 实现分辨率自适应坐标体系、COCO 模板加载、NCC 模板匹配与颜色区间过滤。
- 基于 `ort`（ONNX Runtime）实现 OCR 与 YOLO 检测。

### 4.5 内建 MCP Server（`yep-mcp`，Phase 2）
- 仅监听 `127.0.0.1`，Streamable HTTP + Bearer Token（写入 `logs/mcp/connections/<pid>-<port>.json`）。
- 提供 `list_skills` / `get_skill` / `get_api_types` / `screenshot` / `test_match` / `test_ocr` / `list_tasks` / `run_task` / `get_run_status` / `stop_task` / `reload_pack`。

### 4.6 Tauri v2 统一桌面端（`apps/yep-desktop`，Phase 4）
- 多游戏 Pack 管理器、基于任务 Schema 自动生成的配置表单、实时画面 + Debug Box 浮层、可视化 COCO 模板标注器、MCP 开关与日志面板。

---

## 5. 分阶段实施路线图

- **Phase 1（当前）**：Workspace 骨架 + `yep-device`（Browser CDP 自动拉起 + `attach_endpoint` 预留 + Mock 后端）+ `yep-script`（`rquickjs` + `oxc` + `yep.d.ts`）+ `yep-core`（Pack 加载/配置/OneTimeTask 执行/EventBus）+ `yep-cli` + 示例 Pack。
- **Phase 2**：`yep-vision`（COCO 模板匹配 + 颜色过滤 + ONNX OCR）+ `yep-mcp`（Vibe Coding 闭环）。
- **Phase 3**：Windows 原生窗口捕获与输入 + YOLO 检测 + TriggerTask/定时调度。
- **Phase 4**：Tauri v2 桌面统一客户端。
