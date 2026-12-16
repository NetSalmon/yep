# 鸣潮（云游戏测试包）`wuthering-waves-cloud`

参考 [ok-oldking/ok-wuthering-waves](https://github.com/ok-oldking/ok-wuthering-waves) 设计的 `yep` 示例游戏包，用于验证云鸣潮在 Linux / Windows 浏览器（CDP）及离线 Mock 环境下的捕获、COCO 模板匹配、输入与触发器闭环。

## 包含任务
- `diagnosis`（OneTime）：截取当前画面、测试核心模板匹配并保存诊断截图。
- `auto_login`（OneTime）：识别 `cloud_enter_game` 按钮并点击进入云游戏。
- `auto_pick_and_skip`（Trigger，500ms 轮询）：自动点击 `dialog_skip` 或按 `F` 交互拾取。

## 快速运行
```bash
# 查看任务与自动推导的配置 Schema
cargo run --bin yep -- pack inspect packs/wuthering-waves-cloud

# 离线 Mock 验证
cargo run --bin yep -- run packs/wuthering-waves-cloud diagnosis --backend mock

# 启动受控浏览器访问云鸣潮（自动隔离 Profile）
cargo run --bin yep -- run packs/wuthering-waves-cloud diagnosis --backend cdp

# 启动 MCP Server 让 AI 代理结合真实云鸣潮画面采集模板并迭代脚本
cargo run --bin yep -- mcp --pack packs/wuthering-waves-cloud --backend cdp
```

> 说明：`assets/images/cloud_ref_720p.png` 为用于离线自测的合成占位参考图；在真实云鸣潮页面运行时，可通过 MCP 的 `screenshot` 抓帧后替换为真实截图并更新 `assets/coco.json`。
