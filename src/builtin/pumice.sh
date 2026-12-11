#!/bin/sh
# pumice — the built-in command of the Pumice terminal.
#
# Pumice writes this file into its data directory at startup (by default
# ~/.local/share/pumice/bin/pumice, or under $XDG_DATA_HOME, or wherever
# $PUMICE_BIN_DIR points) and puts that directory first in every tab's PATH,
# so `pumice` works without installing anything. Pumice rewrites the file on
# every launch: edits do not survive, and there is nothing here to configure.
#
# It has one job: keep the install commands of the mainstream AI CLIs and
# editors in one place, and run the right one for this machine.

set -u

PUMICE_VERSION="@PUMICE_VERSION@"

# ---------------------------------------------------------------------------
# 预设表：每行 8 个字段，制表符分隔，字段不为空（没有值写 -）。
#
#   id  类别  名称  命令名  别名  macOS 命令  Linux 命令  说明
#
# Linux 命令开头的 {pm} 换成检测到的包管理器（apt-get / dnf / pacman …）。
# 命令来自各家官方文档（2026-12 核对）；改这里就是改 `pumice install`。
# ---------------------------------------------------------------------------
presets() {
	cat <<'PRESETS'
# id	category	label	binary	aliases	macos	linux	hint
claude-code	ai	Claude Code	claude	claude	curl -fsSL https://claude.ai/install.sh | bash	curl -fsSL https://claude.ai/install.sh | bash	Anthropic 官方安装脚本；Homebrew 也可用 brew install --cask claude-code
codex	ai	Codex	codex	codex	curl -fsSL https://chatgpt.com/codex/install.sh | sh	curl -fsSL https://chatgpt.com/codex/install.sh | sh	OpenAI 官方安装脚本；也可用 npm install -g @openai/codex
deepseek-harness	ai	DeepSeek Harness	dsh	deepseek dsh	npm install -g @deepseek-ai/dsh	npm install -g @deepseek-ai/dsh	需要 Node.js；官方起步：npx @deepseek-ai/dsh web
mimo-code	ai	MiMo Code	mimo	mimo	curl -fsSL https://mimo.xiaomi.com/install | bash	curl -fsSL https://mimo.xiaomi.com/install | bash	小米 MiMo 官方安装脚本
zed	editors	Zed	zed	-	brew install --cask zed	curl -f https://zed.dev/install.sh | sh	-
vscode	editors	VS Code	code	code vscode	brew install --cask visual-studio-code	sudo snap install --classic code	Linux 用 snap；Debian/Ubuntu 也可用微软的 apt 源
nvim	editors	Neovim	nvim	neovim	brew install neovim	{pm} neovim	-
vim	editors	Vim	vim	-	brew install vim	{pm} vim	macOS 自带 vim；Homebrew 的版本更新
emacs	editors	Emacs	emacs	-	brew install --cask emacs	{pm} emacs	-
PRESETS
}

tab=$(printf '\t')

bold=''
dim=''
reset=''
if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
	bold=$(printf '\033[1m')
	dim=$(printf '\033[2m')
	reset=$(printf '\033[0m')
fi

fail() {
	printf 'pumice: %s\n' "$1" >&2
	exit "${2:-1}"
}

category_label() {
	case $1 in
	ai) printf '%s\n' 'AI CLI' ;;
	editors) printf '%s\n' '编辑器' ;;
	*) printf '%s\n' "$1" ;;
	esac
}

# 一个预设的一个字段（category / label / binary / aliases / macos / linux / hint）。
preset_field() {
	_want_id=$1
	_want_field=$2
	presets | {
		while IFS=$tab read -r id category label binary aliases macos linux hint; do
			case $id in ''|'#'*) continue ;; esac
			[ "$id" = "$_want_id" ] || continue
			case $_want_field in
			category) printf '%s\n' "$category" ;;
			label) printf '%s\n' "$label" ;;
			binary) printf '%s\n' "$binary" ;;
			aliases) printf '%s\n' "$aliases" ;;
			macos) printf '%s\n' "$macos" ;;
			linux) printf '%s\n' "$linux" ;;
			hint) printf '%s\n' "$hint" ;;
			esac
			exit 0
		done
	}
}

# 预设名或别名 → 预设 id；找不到时输出为空。
# （`case` 的 `模式)` 不写在 `$( … )` 里：macOS 的 /bin/sh 是 bash 3.2，
# 它会把模式末尾的 `)` 当成命令替换的结束。调用方用 `[ -n ]` 判断。）
resolve_id() {
	_want=$1
	presets | {
		while IFS=$tab read -r id category label binary aliases macos linux hint; do
			case $id in ''|'#'*) continue ;; esac
			if [ "$id" = "$_want" ]; then
				printf '%s\n' "$id"
				exit 0
			fi
			for _alias in $aliases; do
				if [ "$_alias" = "$_want" ]; then
					printf '%s\n' "$id"
					exit 0
				fi
			done
		done
	}
}

# Linux 上把 {pm} 换成当前发行版的安装前缀。
package_manager() {
	if command -v apt-get >/dev/null 2>&1; then
		printf '%s\n' 'sudo apt-get install -y'
	elif command -v dnf >/dev/null 2>&1; then
		printf '%s\n' 'sudo dnf install -y'
	elif command -v pacman >/dev/null 2>&1; then
		printf '%s\n' 'sudo pacman -S --needed'
	elif command -v zypper >/dev/null 2>&1; then
		printf '%s\n' 'sudo zypper install -y'
	elif command -v apk >/dev/null 2>&1; then
		printf '%s\n' 'sudo apk add'
	else
		return 1
	fi
}

# 这个预设在这台机器上要执行的命令。
install_command() {
	case $(uname -s) in
	Darwin)
		preset_field "$1" macos
		;;
	Linux)
		_cmd=$(preset_field "$1" linux)
		case $_cmd in
		'{pm} '*)
			_pm=$(package_manager) || {
				printf 'pumice: 找不到包管理器（apt-get / dnf / pacman / zypper / apk）。\n' >&2
				return 1
			}
			printf '%s\n' "$_pm ${_cmd#{pm} }"
			;;
		*) printf '%s\n' "$_cmd" ;;
		esac
		;;
	*)
		printf 'pumice: 当前系统（%s）不在预设范围内。\n' "$(uname -s)" >&2
		return 1
		;;
	esac
}

# 命令需要、但机器上没有的工具（没有则为空）。
missing_tool() {
	case $1 in
	'brew '*) command -v brew >/dev/null 2>&1 || printf '%s\n' brew ;;
	'npm '*) command -v npm >/dev/null 2>&1 || printf '%s\n' npm ;;
	'curl '*) command -v curl >/dev/null 2>&1 || printf '%s\n' curl ;;
	'sudo snap '*) command -v snap >/dev/null 2>&1 || printf '%s\n' snap ;;
	esac
}

tool_hint() {
	case $1 in
	brew) printf '%s\n' '先装 Homebrew：https://brew.sh' ;;
	npm) printf '%s\n' '先装 Node.js：https://nodejs.org' ;;
	curl) printf '%s\n' '先装 curl' ;;
	snap) printf '%s\n' '先装 snapd' ;;
	esac
}

usage() {
	printf '%s%s%s — Pumice 终端的内置命令\n' "$bold" "pumice $PUMICE_VERSION" "$reset"
	printf '%s\n' '把主流 AI CLI 与编辑器的安装命令收在一处，按平台选对的那条。'
	printf '\n%s用法：%s\n' "$bold" "$reset"
	printf '  %-30s %s\n' 'pumice' '这份说明'
	printf '  %-30s %s\n' 'pumice list [ai|editors]' '预设（默认全部）'
	printf '  %-30s %s\n' 'pumice info <preset>' '一个预设的安装命令与说明'
	printf '  %-30s %s\n' 'pumice install <preset>...' '安装；默认先确认'
	printf '  %-30s %s\n' 'pumice version' '版本'
	printf '\n%sinstall 的选项：%s\n' "$bold" "$reset"
	printf '  %-30s %s\n' '-y, --yes' '不再确认'
	printf '  %-30s %s\n' '-n, --dry-run' '只打印命令，不执行'
	printf '  %-30s %s\n' '-f, --force' '已安装时也重新安装'
	printf '\n%s预设：%s\n' "$bold" "$reset"
	cmd_list
}

cmd_list() {
	_want=${1:-}
	case $_want in
	''|ai|editors) ;;
	*) fail "未知类别：$_want（ai 或 editors）" 2 ;;
	esac
	_last=''
	presets | {
		while IFS=$tab read -r id category label binary aliases macos linux hint; do
			case $id in ''|'#'*) continue ;; esac
			if [ -n "$_want" ] && [ "$category" != "$_want" ]; then
				continue
			fi
			if [ "$category" != "$_last" ]; then
				[ -z "$_last" ] || printf '\n'
				printf '%s%s%s\n' "$bold" "$(category_label "$category")" "$reset"
				_last=$category
			fi
			if [ "$aliases" = '-' ]; then
				printf '  %-18s %s\n' "$id" "$label"
			else
				printf '  %-18s %-18s %s别名 %s%s\n' "$id" "$label" "$dim" "$aliases" "$reset"
			fi
		done
	}
}

cmd_info() {
	[ $# -eq 1 ] || fail '用法：pumice info <预设>' 2
	_id=$(resolve_id "$1")
	[ -n "$_id" ] || fail "未知预设：$1（pumice list 看全部）" 2
	_label=$(preset_field "$_id" label)
	_category=$(preset_field "$_id" category)
	_binary=$(preset_field "$_id" binary)
	_aliases=$(preset_field "$_id" aliases)
	_hint=$(preset_field "$_id" hint)

	printf '%s%s%s — %s\n' "$bold" "$_id" "$reset" "$_label"
	printf '  类别：%s\n' "$(category_label "$_category")"
	printf '  命令：%s\n' "$_binary"
	[ "$_aliases" = '-' ] || printf '  别名：%s\n' "$_aliases"
	_linux=$(preset_field "$_id" linux)
	case $_linux in
	'{pm} '*)
		_pm=$(package_manager) && _linux="$_pm ${_linux#{pm} }"
		;;
	esac
	printf '  macOS：%s\n' "$(preset_field "$_id" macos)"
	printf '  Linux：%s\n' "$_linux"
	[ "$_hint" = '-' ] || printf '  说明：%s\n' "$_hint"
}

cmd_install() {
	_yes=0
	_dry=0
	_force=0
	_ids=''
	for _arg in "$@"; do
		case $_arg in
		-y|--yes) _yes=1 ;;
		-n|--dry-run) _dry=1 ;;
		-f|--force) _force=1 ;;
		-h|--help) usage; return 0 ;;
		-*) fail "未知选项：$_arg（pumice help）" 2 ;;
		*) _ids="$_ids $_arg" ;;
		esac
	done
	[ -n "$_ids" ] || fail '用法：pumice install <预设>… [-y] [--dry-run] [-f]' 2

	# 先把所有名字解析完：拼错一个就不开始装。
	_resolved=''
	for _want in $_ids; do
		_id=$(resolve_id "$_want")
		[ -n "$_id" ] || fail "未知预设：$_want（pumice list 看全部）" 2
		_resolved="$_resolved $_id"
	done

	for _id in $_resolved; do
		_label=$(preset_field "$_id" label)
		_binary=$(preset_field "$_id" binary)
		_cmd=$(install_command "$_id") || return 1

		if [ "$_dry" = 1 ]; then
			printf '%s\n' "$_cmd"
			continue
		fi

		if [ "$_force" = 0 ] && command -v "$_binary" >/dev/null 2>&1; then
			printf '已安装：%s（%s）；用 -f 重新安装。\n' "$_label" "$_binary"
			continue
		fi

		_missing=$(missing_tool "$_cmd")
		if [ -n "$_missing" ]; then
			fail "安装 $_label 需要 $_missing；$(tool_hint "$_missing")"
		fi

		if [ "$_yes" = 0 ]; then
			if [ -t 0 ]; then
				printf '安装 %s：\n  %s\n继续？[y/N] ' "$_label" "$_cmd"
				read -r _answer || _answer=''
				case $_answer in
				y|Y|yes|YES) ;;
				*) printf '%s\n' '已取消。'; return 1 ;;
				esac
			else
				fail '没有可确认的终端；加 -y 直接执行，或用 --dry-run 只查看命令。'
			fi
		fi

		printf '正在安装 %s …\n' "$_label"
		if sh -c "$_cmd"; then
			printf '完成：%s（%s）。新装的命令可能需要新开一个标签页才能在 PATH 里找到。\n' "$_label" "$_binary"
		else
			_status=$?
			fail "$_label 安装失败（退出码 $_status）。"
		fi
	done
	return 0
}

case ${1:-} in
''|help|-h|--help) usage ;;
list|ls) shift; cmd_list "${1:-}" ;;
info|show) shift; cmd_info "$@" ;;
install|add) shift; cmd_install "$@" ;;
ai|editors) cmd_list "$1" ;;
version|-v|--version) printf 'pumice %s\n' "$PUMICE_VERSION" ;;
*) fail "未知命令：$1（pumice help）" 2 ;;
esac