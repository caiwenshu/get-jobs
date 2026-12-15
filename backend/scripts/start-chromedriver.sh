#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
backend_dir="$(cd -- "$script_dir/.." && pwd)"
driver_port="${1:-9515}"
if [[ ! "$driver_port" =~ ^[0-9]{1,5}$ ]] || (( 10#$driver_port < 1024 || 10#$driver_port > 65535 )); then
  echo '端口应为1024～65535之间的整数。' >&2
  exit 1
fi
driver_binary="${CHROMEDRIVER_BINARY:-$backend_dir/tools/chromedriver}"
if [[ ! -x "$driver_binary" ]] && [[ -z "${CHROMEDRIVER_BINARY:-}" ]]; then
  driver_binary="$(command -v chromedriver || true)"
fi
if [[ -z "$driver_binary" ]] || [[ ! -x "$driver_binary" ]]; then
  echo '未找到 ChromeDriver。请将与本机 Chrome 匹配的官方驱动放在 backend/tools/chromedriver，或安装到 PATH。' >&2
  echo '也可用 CHROMEDRIVER_BINARY 指定已安装的驱动；详见 doc/configuration.md。' >&2
  exit 1
fi
"$driver_binary" --version
echo "正在启动本机 ChromeDriver，端口 ${driver_port}；扫码登录和采集期间请保持此终端开启。"
# ChromeDriver defaults to local-only binding; a non-empty allowed-ips list enables remote binding.
exec "$driver_binary" --port="$driver_port"
