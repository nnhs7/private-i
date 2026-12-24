#!/usr/bin/env sh
set -e
fail=0
command -v cargo >/dev/null || { echo "cargo not found: cannot check"; exit 2; }

NET='^(reqwest|hyper|hyper-util|ureq|isahc|attohttpc|curl|surf|tungstenite|tokio-tungstenite|h2|h3|quinn|rustls|native-tls|openssl) v'
for t in x86_64-pc-windows-msvc aarch64-apple-darwin x86_64-apple-darwin; do
  tree=$(cargo tree --workspace --exclude privatei-net --prune privatei-net -e normal --target "$t" --prefix none) || { echo "cargo tree failed for $t"; exit 2; }
  [ -n "$tree" ] || { echo "empty dependency tree for $t"; exit 2; }
  found=$(printf '%s\n' "$tree" | grep -E "$NET" | sort -u || true)
  if [ -n "$found" ]; then
    echo "network crate outside crates/net in the $t build:"; echo "$found"; fail=1
  fi
done

llama=$(cargo tree --workspace -e features -i llama-cpp-sys-2 --prefix none 2>/dev/null || true)
if printf '%s\n' "$llama" | grep -qE 'feature "rpc"'; then
  echo "llama.cpp built with a module that contains network code (rpc)"; fail=1
fi

if grep -rnE 'std::net|TcpStream|UdpSocket|TcpListener|tokio::net|Win32_Networking|WinHttp|WinINet|Command::new|ShellExecute|open::that' \
     --include='*.rs' --include='Cargo.toml' crates src-tauri | grep -v '^crates/net/'; then
  echo "network or process-launch API used outside crates/net"; fail=1
fi

if ! grep -q "connect-src ipc: http://ipc.localhost;" src-tauri/tauri.conf.json \
   || ! grep -q "form-action 'none'" src-tauri/tauri.conf.json; then
  echo "CSP in src-tauri/tauri.conf.json was loosened"; fail=1
fi
if grep -rnE '\bfetch\(|XMLHttpRequest|WebSocket\(|sendBeacon|window\.open|location\.(href|assign|replace)|<form[^>]*action=|https?://' src index.html; then
  echo "network call, navigation or remote URL in the frontend"; fail=1
fi

for exe in "$@"; do
  [ -f "$exe" ] || { echo "binary not found: $exe"; exit 2; }
  if grep -a -i -o -E '(winhttp|wininet|urlmon)\.dll' "$exe" | sort -u | grep .; then
    echo "$exe refers to an OS HTTP library"; fail=1
  fi
done

[ "$fail" = 0 ] && echo "ok: no network access outside crates/net"
exit $fail
