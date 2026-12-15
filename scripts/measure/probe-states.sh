#!/usr/bin/env bash
# 0.3.5 조사: 창 표시 / 숨김(최소화=트레이) / 숨김+3초 그리기 요청 상태에서 페이지가 실제로 그려지는지 잰다.
#   [EXE=<exe>] bash scripts/measure/probe-states.sh <out-dir> <tag> <videoId>
set -uo pipefail
OUT=$1; TAG=$2; VID=$3
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=29433; PROFILE="$OUT/profile-$TAG"; rm -rf "$PROFILE"; mkdir -p "$PROFILE/data"
PS="powershell -NoProfile -ExecutionPolicy Bypass -File"
(YTLITE_DATA_DIR=$(cygpath -w "$PROFILE/data") YTLITE_PROFILE_DIR=$(cygpath -w "$PROFILE/wv2") YTLITE_LEGACY_DIR='C:\nonexistent' \
 YTLITE_DEBUG_PORT=$PORT YTLITE_START_URL="https://www.youtube.com/watch?v=$VID" \
 "${EXE:-$ROOT/rust-lite/target/release/ytmusic-lite.exe}" > "$OUT/$TAG.app.log" 2>&1 &)
for i in $(seq 1 30); do curl -s "http://127.0.0.1:$PORT/json/list" | grep -q youtube && break; sleep 1; done
sleep 12
P="node $ROOT/scripts/measure/probe-render.mjs $PORT 3000"
{ echo "visible:      $($P 0)"
  $PS "$ROOT/scripts/measure/win.ps1" -ProcName ${PROC:-ytmusic-lite} -Title "YouTube Music Lite" -Action minimize >/dev/null
  sleep 5
  echo "hidden:       $($P 0)"
  sleep 4
  echo "hidden+stuck: $($P 1)"
  sleep 4
  echo "hidden again: $($P 0)"
  $PS "$ROOT/scripts/measure/win.ps1" -ProcName ${PROC:-ytmusic-lite} -Title "YouTube Music Lite" -Action list
} | tee "$OUT/$TAG.probe.log"
cp "$PROFILE/data/diag.log" "$OUT/$TAG.diag.log" 2>/dev/null
powershell -NoProfile -Command "Stop-Process -Name ${PROC:-ytmusic-lite} -ErrorAction SilentlyContinue"
sleep 3
