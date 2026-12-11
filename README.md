# Pumice

基于 [Ghostty](https://ghostty.org) 终端内核、用 [NSH](https://nsh.dev) 构建的终端应用。

Pumice 只做一件事：把 Ghostty 已经打磨多年的终端行为（VT 解析、屏幕/回滚缓冲、样式、光标、模式、标题、查询应答）放进一个原生、轻量的 NSH 应用外壳里。渲染、字体、键盘和输入法由 NSH 的平台后端负责，Pumice 负责 PTY、标签页、配置和快捷键。

```
PTY（shell）──字节──▶ libghostty-vt（解析 + 终端状态）──行/样式──▶ NSH Terminal 元素（文本排版与绘制）
     ▲                                                                       │
     └──────────────────────── 键盘、粘贴、查询应答 ◀────────────────────────┘
```

## 要求

- macOS 14+（当前验证平台；NSH 也支持 Linux / Windows）
- Rust 1.85+（`cargo`）
- [NSH](https://nsh.dev/docs/installation) 0.5.1+
- Zig 0.17.x —— 仅首次构建需要，用来编译 libghostty-vt（`scripts/build-ghostty-vt.sh` 会自动下载并校验固定版本的源码）

## 构建与运行

```sh
cargo run                         # 直接运行（窗口标题 Pumice）
nsh run                           # 用 NSH 的开发宿主运行
nsh test                          # Rust 测试 + App.test.tsx（无窗口）
```

首次构建会自动把 libghostty-vt 1.1.0 构建到 `vendor/ghostty-vt/out`（约 1–2 分钟）。也可以手动执行：

```sh
./scripts/build-ghostty-vt.sh          # 幂等
./scripts/build-ghostty-vt.sh --force  # 重新构建
```

如果机器上已有 libghostty-vt 安装，用 `PUMICE_GHOSTTY_VT_DIR=/path/to/prefix` 指向它（`lib/` + `include/`）。

## 配置

配置文件：`$PUMICE_CONFIG`，否则 `$XDG_CONFIG_HOME/pumice/config.toml`，否则 `~/.config/pumice/config.toml`。文件不存在即全部默认值；解析失败会记录一条警告并继续用默认值，不会挡住终端启动。

```toml
# 默认：$SHELL，并以登录 shell 启动（-l）
shell = "/bin/zsh"
shell-args = ["-l"]

scrollback = 10000   # 回滚行数

[font]
family = "JetBrains Mono"  # 省略则用主题的 font-mono
size = 13
line-height = 18

[window]
width = 1024
height = 704
```

完整示例见 `config.example.toml`。

## 快捷键

| 按键 | 动作 |
| --- | --- |
| `Cmd+T` | 新建标签页（新 shell） |
| `Cmd+W` | 关闭当前标签页 |
| `Cmd+1` … `Cmd+9` | 切换到第 1–9 个标签页 |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | 下一个 / 上一个标签页 |

标签条支持方向键、Home/End 切换（NSH `Tabs` 的行为），每个标签都有可读名称和关闭按钮。

## 内置命令 `pumice`

每个标签页的 shell 里都有 `pumice`，不需要另外安装：Pumice 启动时把它写进自己的数据目录
（`$PUMICE_BIN_DIR`，否则 `$XDG_DATA_HOME/pumice/bin`，否则 `~/.local/share/pumice/bin`），
并把该目录放在每个 shell 的 `PATH` 最前面。它只做一件事：把主流 AI CLI 与编辑器的安装命令
收在一处，按平台挑对的那条。

```sh
pumice                          # 用法与全部预设
pumice list ai                  # 只看 AI CLI（editors 同理）
pumice info claude-code         # 一个预设的命令、别名、说明
pumice install claude-code      # 先确认，再执行
pumice install zed nvim -y      # 不再确认
pumice install codex --dry-run  # 只打印命令
```

| 预设 | 别名 | 类别 |
| --- | --- | --- |
| `claude-code` | `claude` | AI CLI |
| `codex` | `codex` | AI CLI |
| `deepseek-harness` | `deepseek` `dsh` | AI CLI |
| `mimo-code` | `mimo` | AI CLI |
| `zed` | | 编辑器 |
| `vscode` | `code` `vscode` | 编辑器 |
| `nvim` | `neovim` | 编辑器 |
| `vim` | | 编辑器 |
| `emacs` | | 编辑器 |

命令取自各家官方文档，按 `uname -s` 选 macOS（Homebrew 或官方脚本）或 Linux（官方脚本，
或在 `nvim` / `vim` / `emacs` 上用 apt-get / dnf / pacman / zypper / apk）。已经装了的预设会跳过，
`-f` 强制重装；Windows 暂不支持（内置命令是 POSIX `sh` 脚本）。预设表是
`src/builtin/pumice.sh` 里的一段制表符分隔文本，改它就是改 `pumice install`。

## 目录

```
src/
  builtin/   内置命令：pumice.sh（安装预设）与写入数据目录、前置 PATH 的逻辑
  ghostty/   libghostty-vt 的 FFI 绑定与 TerminalEmulator 适配（核心）
  pty.rs     伪终端会话：启动 shell、读线程、写入、窗口大小
  app.rs     窗口：标签页、每个标签的 shell/终端状态、快捷键
  ui/        应用自己的样式层（图标、图标按钮、标签）
  config.rs  配置文件
  utf8.rs    跨读取块的 UTF-8 增量解码
scripts/build-ghostty-vt.sh   固定版本下载 + SHA-256 校验 + zig 构建
theme.json                    应用主题（shadcn cssVars 格式，浅色/深色）
docs/ARCHITECTURE.md          设计取舍：ghostty 集成方式、PTY、IME、字体、GPU、打包
DESIGN.md                     设计规范与动效清单
```

## 当前范围与已知限制

MVP 已实现：单窗口、多标签页、Ghostty 终端核心、PTY、配置读取、主题（跟随系统浅色/深色）、快捷键、标题上报、内置 `pumice` 命令（AI CLI 与编辑器的安装预设）。

未做（见 `docs/ARCHITECTURE.md` 的路线部分）：鼠标上报、Kitty 图形/图像协议、超链接、终端内搜索、分屏、多窗口、自定义 ANSI 调色板、连字（由 NSH 文本引擎决定）。
