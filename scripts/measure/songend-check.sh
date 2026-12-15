#!/usr/bin/env bash
# 0.3.4 확인: 숨김+미니(최소화) 상태로 여러 곡 끝 → 광고 → 다음 곡을 기록한다(비로그인 스크래치 프로필).
#   [EXE=<exe>] [CFG=<config json>] bash scripts/measure/songend-check.sh <out-dir> <tag> <videoId> [seconds=900] [seekEnd=1]
set -uo pipefail
OUT=$1; TAG=$2; VID=$3; SECS=${4:-900}; SEEK=${5:-1}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=29432; PROFILE="$OUT/profile-$TAG"; rm -rf "$PROFILE"; mkdir -p "$PROFILE/data"
# 시작 설정: CFG='{"autoSkipAdButton":false}' 처럼
[ -n "${CFG:-}" ] && echo "$CFG" > "$PROFILE/data/config.json"
PS="powershell -NoProfile -ExecutionPolicy Bypass -File"
(env ${ENVX:-} YTLITE_DATA_DIR=$(cygpath -w "$PROFILE/data") YTLITE_PROFILE_DIR=$(cygpath -w "$PROFILE/wv2") YTLITE_LEGACY_DIR='C:\nonexistent' \
 YTLITE_DEBUG_PORT=$PORT YTLITE_START_URL="https://www.youtube.com/watch?v=$VID" \
 "${EXE:-$ROOT/rust-lite/target/release/ytmusic-lite.exe}" > "$OUT/$TAG.app.log" 2>&1 &)
for i in $(seq 1 30); do curl -s "http://127.0.0.1:$PORT/json/list" | grep -q youtube && break; sleep 1; done
sleep ${HIDE_AFTER:-4}
$PS "$ROOT/scripts/measure/win.ps1" -ProcName ${PROC:-ytmusic-lite} -Title "YouTube Music Lite" -Action minimize >> "$OUT/$TAG.session.log"
node "$ROOT/scripts/measure/songend-watch.mjs" $PORT $SECS 5000 $SEEK > "$OUT/$TAG.watch.log" 2>&1
cp "$PROFILE/data/diag.log" "$OUT/$TAG.diag.log" 2>/dev/null
cp "$PROFILE/data/config.json" "$OUT/$TAG.config.json" 2>/dev/null
powershell -NoProfile -Command "Stop-Process -Name ${PROC:-ytmusic-lite} -ErrorAction SilentlyContinue"
sleep 3
