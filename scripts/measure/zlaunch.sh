#!/usr/bin/env bash
# 시험용 시제품 실행(비로그인 스크래치 프로필) → 최소화(트레이 + 미니 막대)
#   bash zlaunch.sh <exe> <out-dir>     (같은 out-dir의 profile을 다시 씀)
set -u
EXE=$1; OUT=$2; D=$(cd "$(dirname "$0")" && pwd); P=$OUT/profile; mkdir -p "$P/data"
taskkill //IM ytmusic-lite.exe //T //F > /dev/null 2>&1; sleep 2
(YTLITE_DATA_DIR=$(cygpath -w "$P/data") YTLITE_PROFILE_DIR=$(cygpath -w "$P/wv2") YTLITE_LEGACY_DIR='C:\nonexistent' YTLITE_DEBUG_PORT=29431 \
 YTLITE_START_URL="https://www.youtube.com/watch?v=dQw4w9WgXcQ" env ${ENVX:-} "$EXE" > "$OUT/app.log" 2>&1 &)
sleep 15
powershell -NoProfile -File "$D/win.ps1" -ProcName ytmusic-lite -Title "YouTube Music Lite" -Action minimize; sleep 3
powershell -NoProfile -File "$D/zprobe.ps1" -Action state | head -3
