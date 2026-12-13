# SimQSO

[![Build & Release](https://github.com/Murasame-BH8HJY/SimQSO/actions/workflows/build.yml/badge.svg)](https://github.com/Murasame-BH8HJY/SimQSO/actions/workflows/build.yml)

一个面向业余无线电通联的轻量、离线 QSO 日志。界面使用 Rust / GPUI 原生绘制，
硬直角、低饱和配色，数据全部保存在本机。

预构建的 Windows、macOS 和 Linux 包见 [GitHub Releases](https://github.com/Murasame-BH8HJY/SimQSO/releases)。

> **当前范围**：GPUI 桌面版。开发环境已验证 Linux（Wayland / X11），构建目标为
> Windows 与 macOS；Android 端尚未实现。原因是上游 GPUI 目前没有 Android 后端，
> 移动端需要等待上游支持，或接入实验性的社区后端。核心数据、ADIF 与存储层不依赖
> GPUI，后续可以复用。

## 功能

- 新增、编辑、删除通联记录，删除前二次确认
- 全字段搜索：呼号、波段、频率、模式、RST、网格、QTH、设备、天线、备注
- 扩展字段：UTC 日期/时间、呼号、波段、频率、模式、RST 收发、功率、网格、QTH、
  设备、天线、QSL 状态、备注
- 新建记录时自动填入当前 UTC 日期和时间
- ADIF 3.1.4 导入 / 导出（系统原生文件选择器）
- 深色 / 浅色主题即时切换并持久化
- 内置思源黑体 CN 可变字体，三端中文显示一致
- 所有写盘操作原子替换，并保留上一份 `logbook.json.bak`
- 不联网，无遥测

## 构建

需要当前稳定版 Rust 工具链。GPUI 0.3 是预 1.0 框架，建议保持工具链和依赖更新。
仓库的 `.github/workflows/build.yml` 会在 Linux、Windows 和 macOS 上构建安装包；
推送 `v*` 标签时会自动创建 GitHub Release。仅修改文档、LICENSE 或发布说明时不会触发
构建。

```bash
cargo run --release
```

平台准备：

- **Windows**：安装 Visual Studio 2022 Build Tools 的“使用 C++ 的桌面开发”和
  Windows SDK。
- **macOS**：安装 Xcode 或 Command Line Tools。
- **Linux**（开发环境）：需要常见的 Wayland/X11 开发库和 Vulkan 驱动。Linux 不是
  本项目的发布目标，但可用于开发和验证。

生成的可执行文件位于 `target/release/simqso`（Windows 为 `simqso.exe`）。当前没有
提供安装包；macOS 可执行文件可直接从终端启动，或自行封装为 `.app`。

> 本仓库的开发环境为 Linux。Windows 和 macOS 目标使用 GPUI 的对应后端，业务逻辑
> 没有平台专属分支，但尚未在这两个系统上实际编译和运行验证。

## 数据位置

| 系统 | 数据文件 |
| --- | --- |
| Windows | `%APPDATA%\SimQSO\SimQSO\data\logbook.json` |
| macOS | `~/Library/Application Support/io.SimQSO.SimQSO/logbook.json` |
| Linux | `$XDG_DATA_HOME/simqso/logbook.json` 或 `~/.local/share/simqso/logbook.json` |

上一版本备份在同一目录的 `logbook.json.bak`。也可以设置环境变量
`SIMQSO_DATA_DIR=/path/to/dir` 覆盖数据目录，便于测试或在移动硬盘上携带日志。

数据为可读的 JSON；关闭程序后可以直接备份整个目录。若 JSON 损坏，程序会拒绝启动
并显示错误，而不会用空日志覆盖原文件，方便手工恢复。

## 使用

- 点击行：编辑该条记录。
- `DEL`：删除记录，随后在确认框中确认。
- `Tab` / `Shift+Tab`：在编辑表单中移动焦点。
- `Esc`：关闭编辑框或确认框；没有弹层时关闭提示条。
- 文本字段支持 `Ctrl/Cmd+A/C/V/X`。
- 导入采用追加模式，不做去重；需要去重时请先在外部工具处理。
- 备注字段为单行；导入的多行备注会被转换为空格。

## ADIF 兼容性

导出的文件包含标准头、`QSO_DATE`、`TIME_ON`、`CALL`、`BAND`、`FREQ`、`MODE`、
RST、`TX_PWR`、`GRIDSQUARE`、`QTH`、`MY_RIG`、`MY_ANTENNA`、`QSL_SENT`、
`QSL_RCVD` 和 `NOTES`。导入时也接受无长度标记的标签，并可从 `FREQ` 推断常见波段。

ADIF 3.1.4 的 ADI 文本规范只正式支持 ASCII；SimQSO 为中文备注输出 UTF-8，并按
UTF-8 字节数写入字段长度。多数现代日志软件可以直接读取，但严格按 ASCII 校验的工具
可能拒绝这类文件。只包含 ASCII 字段时，导出文件完全符合常见实现。

## 测试

```bash
cargo test --lib
```

测试覆盖表单校验、搜索、ADIF 往返、本地存储、原子保存、主题持久化，以及 GPUI 中的
按钮点击、表单输入、Tab 焦点、Esc 关闭、编辑、删除确认等交互流程。

## 结构

```
src/model.rs       QSO 模型、表单校验、搜索
src/store.rs       JSON 持久化、备份、原子写入
src/adif.rs        ADIF 导入 / 导出
src/prefs.rs       主题偏好
src/ui/app.rs      主界面、表单、弹层与交互
src/ui/text_input.rs  单行文本输入组件（改编自 GPUI 示例）
src/ui/theme.rs    两套低饱和调色板和字体选择
assets/fonts/      内置思源黑体 CN 可变字体
third_party/       第三方组件与字体许可证
```

## 后续 Android 路径

如果继续做 Android，先确定以下之一：

1. 上游 GPUI 增加 Android 后端；
2. 使用社区后端 `gpui-mobile`（wgpu Vulkan/GLES，当前仍属实验性，IME、生命周期等
   需要逐项验证）；
3. 保留本仓库的 `model`、`store`、`adif` 核心，用另一套移动 UI 前端重写界面。

数据模型刻意不依赖 GPUI，第三种方案成本最低。跟踪进度可参考上游 issue：
<https://github.com/zed-industries/zed/issues/43207>。

## 许可与来源

本项目使用 [MIT License](LICENSE)。`src/ui/text_input.rs` 改编自 GPUI 的
Apache-2.0 示例，界面内置思源黑体（SIL OFL 1.1）。第三方声明和许可证全文见
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)。
