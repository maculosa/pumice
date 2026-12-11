# Pumice 架构与设计取舍

本文回答任务里「待明确」的四个问题：Ghostty 的嵌入方式、PTY / 输入法 / 字体 / GPU 渲染的接入点、MVP 范围、构建与分发。结论先行，后面是依据和后续路线。

## 结论

| 问题 | 选择 | 理由 |
| --- | --- | --- |
| Ghostty 集成 | 链接 **`libghostty-vt` 1.1.0**（Ghostty 官方发布的 C 库），实现 NSH `Terminal` 元素的 `TerminalEmulator` 接口 | 这是 Ghostty 当前唯一稳定发布的嵌入式形态；NSH 的接口本来就是为 libghostty 这类内核预留的，视图/键盘/IME 全部复用 |
| 渲染 | 由 **NSH 平台后端**排版与绘制（原生文本引擎）；不嵌入 Ghostty 的 Metal 渲染器 | 换来 IME、无障碍、文本选择、跨平台与一致的 UI；代价见「放弃的部分」 |
| PTY | `portable-pty` 启动 `$SHELL`，独立读线程 → 通道 → UI；`TIOCSWINSZ` 同步窗口大小 | 成熟的跨平台 PTY 封装，正确设置控制终端、窗口大小与子进程回收 |
| 输入与 IME | NSH `Terminal` 元素的隐藏输入与组合处理，Pumice 只转发 `on_data` | 拼音/假名在光标处组合、候选、`sendComposing=false`，不需要自己接 IME |
| 字体 | 配置 `font.family/size/line-height`，默认主题的 `font-mono`；列宽由 NSH 量测 | 终端网格要求等宽与精确列宽，NSH 已按单元格排版 |
| MVP | 单窗口 + 多标签、Ghostty 终端核心、配置、主题、快捷键 | 满足「首个可用版本」并保持实现面最小 |
| 分发 | `nsh package --target macos`（默认 ad-hoc 签名）；正式发布用 Developer ID 签名 + 公证 | NSH 原生支持 .app 打包、签名与公证流程 |

## 1. Ghostty 的嵌入方式

### 为什么是 libghostty-vt，而不是完整 libghostty

Ghostty 把可嵌入能力拆成多个库。目前**已发布、API 可依赖**的是 `libghostty-vt`（独立版本号 `vt-X.Y.Z`，官方源码 tarball、SHA-256 与 minisign 签名、C 头文件、XCFramework / wasm / Windows 预编译产物）。它提供 VT 解析与完整终端状态：屏幕与回滚网格、样式、光标、模式、标题、OSC、查询应答等。

完整 `libghostty`（含渲染器、应用运行时）尚未作为可嵌入库发布。把它当作依赖意味着跟踪一个仍在变动的 API 与巨大的构建面（Metal/CoreText、字体发现、GTK 等）。

### 接缝：NSH 的 `TerminalEmulator`

NSH 的 `Terminal` 元素把「视图」和「模拟器」分开：元素的文档明确写出可以用 libghostty / alacritty_terminal 替换内建的 `vte` 实现。接口很小：

```rust
pub trait TerminalEmulator {
    fn feed(&mut self, bytes: &[u8]);
    fn resize(&mut self, size: TerminalSize);
    fn line_count(&self) -> usize;
    fn line(&self, index: usize) -> TerminalLine;   // 一段段带样式的 run
    fn cursor(&self) -> Option<TerminalCursor>;
    fn take_events(&mut self) -> Vec<TerminalEmulatorEvent>; // Title / Bell / Reply
    fn modes(&self) -> TerminalModes;               // DECCKM、2004 括号粘贴
}
```

`src/ghostty/` 就是这层适配：

- 创建：`ghostty_terminal_new(NULL, &t, cols, rows)`，用 `GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES` 设回滚上限，用 `OPT_USERDATA` + `OPT_WRITE_PTY` / `OPT_BELL` / `OPT_TITLE_CHANGED` 注册回调。
- `feed`：`ghostty_terminal_vt_write`。程序的查询应答（DSR、DA、XTVERSION 等）由 `WRITE_PTY` 回调交回，包装成 `Reply` 事件，NSH 再经 `on_data` 送回 PTY。
- `line`：以 `GHOSTTY_POINT_TAG_SCREEN` 的坐标取 `ghostty_terminal_grid_ref`，逐列读 `ghostty_grid_ref_cell` / `ghostty_grid_ref_style` / `ghostty_grid_ref_graphemes`，把同风格相邻单元格合并成 run；行尾默认空白按 NSH 内建模拟器的约定裁掉。
- `modes`：用 `GHOSTTY_TERMINAL_DATA_MODE` 查询 DECCKM 与括号粘贴。
- 光标：`CURSOR_VISIBLE` / `CURSOR_X` / `CURSOR_Y`。
- 生命周期：`Drop` 里 `ghostty_terminal_free`。

### 状态归属：标签页切换不丢屏幕

一个标签的 Ghostty 状态放在 `Rc<RefCell<State>>` 里，`GhosttyEmulator` 是它的视图（clone 即同一状态）。标签的 `TerminalEmulatorFactory` 返回同一个状态的视图，因此：

- 只有当前标签的 `Terminal` 元素被挂载（其余不布局，PTY 也不会被错误地 resize 成 0）；
- 隐藏标签页的输出仍被喂进它自己的状态（`feed_output`），切回来时屏幕和回滚都在。

当前标签时输出走元素自己的 `write()`（元素负责重绘、上报标题、应答查询）；隐藏时 Pumice 直接喂状态并自行处理 `Reply`（写回 PTY）与 `Title`。

### 性能

`line(index)` 只为可见行调用，并且被 NSH 的 `computed` 绑定在「有输出」的版本号上，所以每列一次 FFI 只发生在内容变化时。数据量更大时（4K 宽屏、每秒数十次刷新）可以改用 libghostty 的 **render state** API（`ghostty_render_state_*`，含脏行、overscan、行身份），一次 update 取回整屏；接口不需要变，只改适配层。当前 MVP 不引入这层复杂度。

### 放弃的部分

不嵌入 Ghostty 渲染器意味着以下能力不在 MVP 内：Kitty 图形/图像协议、终端自定义字形（glyph protocol）、Ghostty 的连字/字体特性与 Metal 渲染管线、鼠标上报（尚未接线）、同步输出的一帧内合成（状态正确，绘制由 NSH 调度）。这些在「路线」里按价值排序。

## 2. PTY、输入法、字体与 GPU

### PTY（`src/pty.rs`）

- `portable-pty` 的 `native_pty_system().openpty(...)`，`CommandBuilder` 启动配置里的 shell（默认 `$SHELL -l`），工作目录 `$HOME`，注入 `TERM=xterm-256color`、`COLORTERM=truecolor`、`TERM_PROGRAM=Pumice`。
- 关闭父进程侧的 slave，父进程只留 master：程序退出时读端自然结束。
- 独立读线程（`pumice-pty-read`）以 16 KiB 缓冲读取，经 `tokio::sync::mpsc` 送到 UI 线程上的任务；结束时投递 `Exited`，标签自动关闭。
- 写入与 `flush` 在 UI 线程完成（按键量小）；窗口大小用 `MasterPty::resize` → `TIOCSWINSZ` → 内核向程序发 `SIGWINCH`。
- 字节流按 `Utf8Decoder` 增量解码（`src/utf8.rs`）：跨读取块的多字节字符不会被替换成 U+FFFD；真正非法的字节各替换一次。

### 输入与输入法

- NSH `Terminal` 元素内部有一个隐藏输入：文本、非文本按键、粘贴（程序请求时加括号）、查询应答都统一为 `onData`。Pumice 只把它写进 PTY，并按 `modes()` 处理无需自己判断的模式（元素内部处理）。
- 输入法（拼音、假名）在光标处组合、带下划线、候选在下方，组合期间隐藏光标；`sendComposing` 保持默认 `false`，所以组合过程中不会把字母发给 shell。这些都在元素内部实现，Pumice 不接触 IME API。

### 字体

- `font.family`（默认主题 `font-mono`）、`font.size`、`font.line-height` 直接传给 `Terminal` 元素；列宽由元素用平台文本引擎量测，终端网格据此换算 `cols/rows` 并 resize PTY。
- 连字/字形回退由平台文本引擎决定，不受 Pumice 控制。

### GPU 渲染

Pumice 不直接接触 GPU：绘制由 NSH 的 macOS 后端完成（原生视图与文本绘制，`Shader` 元素另有 WGSL 通道）。若将来需要 Ghostty 的 Metal 渲染器或 Kitty 图像，正确路径是把 Ghostty 的渲染视图注册为 **native component**，让 Terminal 元素整个让位给 Ghostty 的视图；那会失去 NSH 的文本选择与无障碍语义，所以不作为默认。

## 3. MVP 范围

已实现：

- 单窗口、多标签页；新建 / 关闭 / 切换 / 方向键导航；关闭最后一个标签会新开一个
- Ghostty 终端核心：VT 解析、回滚、样式（16/256/24-bit 色）、光标、备用屏、标题、铃声、设备查询应答、DECCKM 与括号粘贴模式
- PTY：登录 shell、窗口大小同步、进程退出自动关标签、UTF-8 边界
- 配置：shell 与参数、回滚行数、字体、窗口尺寸；容错（坏配置不会挡住启动）
- 主题：`theme.json`（shadcn cssVars，浅色/深色），所有界面颜色来自主题 token
- 快捷键：`Cmd+T/W/1–9`、`Ctrl+Tab`、`Ctrl+Shift+Tab`
- 内置命令 `pumice`：启动时写入数据目录（`src/builtin/`），在每个 shell 的 `PATH` 前置；
  提供主流 AI CLI（Claude Code / Codex / DeepSeek Harness / MiMo Code）与编辑器
  （Zed / VS Code / Neovim / Vim / Emacs）的安装预设，按平台选命令

明确不在 MVP：鼠标上报、Kitty 图像、超链接、终端内搜索、分屏、多窗口、自定义 ANSI 调色板（NSH 视图当前使用内置 VS Code 调色板）、Tab 拖拽排序、Shell 集成（OSC 133 提示符标记已有数据，未用于 UI）。

## 4. 构建与分发

三层构建：

1. **libghostty-vt 静态库**：`scripts/build-ghostty-vt.sh` 固定版本 1.1.0，下载官方源码与依赖 tarball，按 `SHA256SUMS` 校验，用 Zig 0.17.x `zig build --system <deps> -Doptimize=ReleaseFast -Dcpu=baseline` 构建，只保留 `libghostty-vt.a`（删除 dylib，确保单文件可执行）。`build.rs` 在缺失时自动执行，并 `cargo:rustc-link-lib=static=ghostty-vt`（该标志会传递给链接本库的工具，如 `nsh check` 的 describe 二进制）。
2. **Rust 应用**：`cargo build` / `nsh run`。`nsh.json` 提供 `name`、`id`、`root`、`theme`。
3. **macOS 打包**：
   ```sh
   nsh package --target macos --arch universal
   # 正式分发：
   nsh package --target macos --arch universal \
     --sign "Developer ID Application: <Team> (TEAMID)"
   cd .nsh/out
   ditto -c -k --keepParent Pumice.app Pumice-notarize.zip
   xcrun notarytool submit Pumice-notarize.zip --keychain-profile <profile> --wait
   xcrun stapler staple Pumice.app
   spctl --assess --type execute --verbose Pumice.app
   ```
   不带 `--sign` 时 NSH 做 ad-hoc 签名（本机运行可以，分发不行）。最低系统版本默认 macOS 14，可用 `nsh.json` 的 `macos.infoPlist.LSMinimumSystemVersion` 调整；图标、entitlements 也在 `nsh.json` 的 `macos` 段配置。通用二进制需要先 `rustup target add x86_64-apple-darwin`。

macOS 代码签名不会自动包含第三方静态库的许可证文本；分发时需在应用内附带 libghostty-vt 的 MIT 许可证（见 `vendor/ghostty-vt/src/LICENSE`，`cargo` 构建完成后存在）。

## 5. 被否决的方案

| 方案 | 否决原因 |
| --- | --- |
| 启动外部 `ghostty` 进程并通过 socket 收字节 | 需要自带/依赖用户安装 Ghostty，渲染与控制都不受应用掌控，窗口与标签页无法统一 |
| 完整 libghostty（含渲染器） | 尚未作为可嵌入库发布；构建面巨大，且与 NSH 的视图/IME/无障碍冲突 |
| 把 Ghostty 渲染视图注册为 native component | 技术上可行，但等于放弃 NSH 的文本选择、无障碍与统一主题；留作图像协议/GPU 渲染的后续选项 |
| 自己写 VT 解析器 | Ghostty 的核心价值就在解析与兼容性，重写没有意义 |
| 用 NSH 内建 `VtEmulator`（vte） | 可行且零成本（默认行为），但任务目标就是基于 Ghostty；作为回退路径保留（不提供 factory 即回到内建模拟器） |

## 6. 路线

1. **输入与鼠标**：鼠标上报（1000/1002/1003 + SGR 1006）接到 NSH 的指针事件；焦点事件。
2. **滚动与选择**：用元素自带的选择与回滚列表（已可用），加 `Cmd+F` 搜索（libghostty-vt 有 `search.h`）。
3. **渲染与图像**：评估 native component 方案引入 Ghostty 渲染器（Metal + Kitty 图形），或以 render state API 提升大屏刷新性能。
4. **Shell 集成**：OSC 7（当前目录，`GHOSTTY_TERMINAL_DATA_PWD` 已可用）→ 标签标题；OSC 133 → 提示符跳转。
5. **平台**：Linux/Windows 验证（PTY 与 NSH 平台后端已跨平台）；macOS 打包签名进入发布流水线。
