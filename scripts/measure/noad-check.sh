#!/usr/bin/env bash
# 0.3.2 확인: 광고가 그대로 재생된 뒤 본곡으로 넘어가는지 + 광고 차단 경고 화면 여부를 기록한다(비로그인 스크래치 프로필).
#   bash scripts/measure/noad-check.sh <out-dir> <videoId> [seconds] [hideAfterSec|none]
set -uo pipefail
OUT=$1; VID=$2; SECS=${3:-150}; HIDE=${4:-4}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=29431; PROFILE="$OUT/profile-$VID"; rm -rf "$PROFILE"; mkdir -p "$PROFILE"
PS="powershell -NoProfile -ExecutionPolicy Bypass -File"
(YTLITE_DATA_DIR=$(cygpath -w "$PROFILE/data") YTLITE_PROFILE_DIR=$(cygpath -w "$PROFILE/wv2") YTLITE_LEGACY_DIR='C:\nonexistent' \
 YTLITE_DEBUG_PORT=$PORT YTLITE_START_URL="https://www.youtube.com/watch?v=$VID" \
 "${EXE:-$ROOT/rust-lite/target/release/ytmusic-lite.exe}" > "$OUT/$VID.app.log" 2>&1 &)
for i in $(seq 1 30); do curl -s "http://127.0.0.1:$PORT/json/list" | grep -q youtube && break; sleep 1; done
node "$ROOT/scripts/measure/adwatch.mjs" $PORT $SECS 250 > "$OUT/$VID.adwatch.log" 2>&1 &
AW=$!
if [ "$HIDE" != none ]; then sleep $HIDE; $PS "$ROOT/scripts/measure/win.ps1" -ProcName ytmusic-lite -Title "YouTube Music Lite" -Action minimize >> "$OUT/$VID.session.log"; fi
WARN="(() => { const t = document.body ? document.body.innerText : ''; return { enforce: !!document.querySelector('ytd-enforcement-message-view-model'), text: /광고 차단|ad ?blocker|Ad blockers/i.test(t), vis: document.visibilityState, url: location.href } })()"
for i in $(seq 1 $((SECS / 15))); do
  sleep 15
  echo "$(date +%T) $(timeout 20 node "$ROOT/scripts/measure/cdp.mjs" $PORT eval "$WARN")" >> "$OUT/$VID.session.log"
done
wait $AW
cp "$PROFILE/data/diag.log" "$OUT/$VID.diag.log" 2>/dev/null
powershell -NoProfile -Command "Stop-Process -Name ytmusic-lite -ErrorAction SilentlyContinue"
sleep 3
