#!/usr/bin/env bash
# 轻点 Linux 打包：依赖 tauri-cli 与系统 WebView 依赖。
# 用法：bash scripts/build-linux.sh [debug|release]
set -euo pipefail
cd "$(dirname "$0")/.."

PROFILE="${1:-release}"
if ! command -v cargo-tauri >/dev/null 2>&1 && ! cargo tauri --version >/dev/null 2>&1; then
  echo "未安装 tauri-cli，安装中（cargo install tauri-cli --locked）…"
  cargo install tauri-cli --locked
fi

# Debian/Ubuntu 依赖（首次运行可手动执行）：
# sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf

if [ "$PROFILE" = "debug" ]; then
  cargo tauri build --debug --bundles deb,appimage
else
  cargo tauri build --bundles deb,appimage
fi

echo "产物：apps/desktop/target/release/bundle/{deb,appimage}/"
