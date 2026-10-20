#!/usr/bin/env bash
# 参考代码检索：把与 Sonori 同类的开源仓库按固定提交克隆到本机缓存，并用 XERJ 建索引。
# 用法：bash scripts/xerj-refs.sh [sync|index|all]   默认 all
# 不安装 xerj，也不启动节点；缺少时报告阻塞后退出。用法与许可边界见 AGENTS.md「参考代码检索」。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
REF_DIR="${SONORI_REF_DIR:-$HOME/.cache/xerj-ref/sonori}"
STATE_DIR="${SONORI_XERJ_STATE:-$HOME/.local/share/xerj/state}"
XERJ_URL="${XERJ_URL:-http://127.0.0.1:9200}"
XERJ="$(command -v xerj || echo "$HOME/.local/bin/xerj")"

# 名称|仓库|固定提交|稀疏路径（空格分隔，留空为整库）|许可
REPOS=(
  "edge-tts|https://github.com/rany2/edge-tts|bd44c1d1aaebdc1db7f47456ee12431b42ec7cac||LGPL-3.0"
  "CodexBar|https://github.com/steipete/CodexBar|6480977b47f6e4ffd5dcaae1cb0c7fdf34ee449e||MIT"
  "ccusage|https://github.com/ryoppippi/ccusage|f56bb3d281544b09bfd4128339d4a491c7c2e045||MIT"
  "MenuBarExtraAccess|https://github.com/orchetect/MenuBarExtraAccess|e93e3a5b814714bf4d4cea67bf63a6b6a8323968||MIT"
  "LaunchAtLogin-Modern|https://github.com/sindresorhus/LaunchAtLogin-Modern|a04ec1c363be3627734f6dad757d82f5d4fa8fcc||MIT"
  "claude-code-hooks-mastery|https://github.com/disler/claude-code-hooks-mastery|052ad1cbd5aeb1ec4a1def22012d1293c6225625||none"
  "codex|https://github.com/openai/codex|89461ea6833832b0551ce24ee32205824d5c108d|codex-rs/protocol codex-rs/rollout codex-rs/core/src/rollout docs|Apache-2.0"
  "AgentVibes|https://github.com/paulpreibisch/AgentVibes|f62c8ff7d53e449243537a241024b19f855cea80||Apache-2.0"
)

sync_repo() {
  local name=$1 url=$2 sha=$3 sparse=$4 dir="$REF_DIR/$1"
  if [ ! -d "$dir/.git" ]; then
    if [ -n "$sparse" ]; then
      GIT_TERMINAL_PROMPT=0 git clone -q --filter=blob:none --sparse --no-checkout "$url" "$dir"
      # shellcheck disable=SC2086
      git -C "$dir" sparse-checkout set $sparse
    else
      GIT_TERMINAL_PROMPT=0 git clone -q --filter=blob:none --no-checkout "$url" "$dir"
    fi
  fi
  if [ "$(git -C "$dir" rev-parse HEAD 2>/dev/null)" != "$sha" ]; then
    git -C "$dir" fetch -q --depth 1 origin "$sha"
    git -C "$dir" -c advice.detachedHead=false checkout -q "$sha"
  fi
  echo "synced $name @ ${sha:0:12}"
}

index_tree() {
  local dir=$1 prefix=$2 state=$3 rc=0
  "$XERJ" autoindex "$dir" --url "$XERJ_URL" --prefix "$prefix" --state-dir "$state" --progress plain 2>&1 \
    | grep -E '^(xerj-done|error)' || rc=${PIPESTATUS[0]}
  # exit 3 = 含无法解析文件但已完成，按成功处理
  case $rc in 0|3) ;; *) echo "autoindex $prefix failed (exit $rc)" >&2; return 1 ;; esac
}

need_node() {
  [ -x "$XERJ" ] || { echo "blocked: 找不到 xerj（见 https://xerj.org/llms.txt），本脚本不负责安装" >&2; exit 1; }
  curl -fs "$XERJ_URL/_cluster/health" >/dev/null || {
    echo "blocked: $XERJ_URL 没有 XERJ 节点；先启动，例如 xerj --insecure --data-dir ~/.local/share/xerj/data" >&2; exit 1; }
}

cmd=${1:-all}
case $cmd in sync|index|all) ;; *) echo "usage: $0 [sync|index|all]" >&2; exit 2 ;; esac

if [ "$cmd" != index ]; then
  mkdir -p "$REF_DIR"
  for row in "${REPOS[@]}"; do IFS='|' read -r name url sha sparse _ <<<"$row"; sync_repo "$name" "$url" "$sha" "$sparse"; done
fi

if [ "$cmd" != sync ]; then
  need_node
  index_tree "$ROOT" sonori "$STATE_DIR/sonori"
  for row in "${REPOS[@]}"; do
    IFS='|' read -r name _ <<<"$row"
    slug=$(echo "$name" | tr '[:upper:]' '[:lower:]')
    index_tree "$REF_DIR/$name" "sonoriref-$slug" "$STATE_DIR/sonoriref/$slug"
  done
fi
