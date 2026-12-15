#!/usr/bin/env bash
# 0.3.4 확인: 숨김+미니 상태에서 ① 사용자가 멈추지 않은 멈춤(페이지 스크립트로 video.pause())이 복구되는지,
# ② 미디어 키 일시정지는 복구하지 않는지, ③ 미디어 키 다음/이전. 결과는 diag.log와 <tag>.steps.log.
#   bash scripts/measure/stall-check.sh <out-dir> <tag> <videoId> [config-json]
set -uo pipefail
OUT=$1; TAG=$2; VID=$3; CFG=${4:-}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=29432; PROFILE="$OUT/profile-$TAG"; rm -rf "$PROFILE"; mkdir -p "$PROFILE/data"
[ -n "$CFG" ] && echo "$CFG" > "$PROFILE/data/config.json"
PS="powershell -NoProfile -ExecutionPolicy Bypass -File"
CDP="timeout 20 node $ROOT/scripts/measure/cdp.mjs $PORT"
LOG="$OUT/$TAG.steps.log"; : > "$LOG"
st() { $CDP eval "(() => { const p = document.getElementById('movie_player'); const v = document.querySelector('#movie_player video'); return { ad: p.classList.contains('ad-showing'), ps: p.getPlayerState(), paused: v.paused, t: +v.currentTime.toFixed(1), vid: p.getVideoData().video_id } })()"; }
say() { echo "$(date +%T) $*" | tee -a "$LOG"; }
(YTLITE_DATA_DIR=$(cygpath -w "$PROFILE/data") YTLITE_PROFILE_DIR=$(cygpath -w "$PROFILE/wv2") YTLITE_LEGACY_DIR='C:\nonexistent' \
 YTLITE_DEBUG_PORT=$PORT YTLITE_START_URL="https://www.youtube.com/watch?v=$VID" \
 "${EXE:-$ROOT/rust-lite/target/release/ytmusic-lite.exe}" > "$OUT/$TAG.app.log" 2>&1 &)
for i in $(seq 1 30); do curl -s "http://127.0.0.1:$PORT/json/list" | grep -q youtube && break; sleep 1; done
sleep ${HIDE_AFTER:-4}
$PS "$ROOT/scripts/measure/win.ps1" -ProcName ytmusic-lite -Title "YouTube Music Lite" -Action minimize >> "$LOG"
say "minimized; waiting for song (ads play through)"
for i in $(seq 1 60); do s=$(st); echo "$s" | grep -q '"ad":false,"ps":1' && break; sleep 5; done
say "song playing: $s"
sleep 5
say "STEP1 script pause (not user)"; $CDP eval "document.querySelector('#movie_player video').pause()" > /dev/null
for i in 2 4 6 8 10 12 14; do sleep 2; say "  +${i}s $(st)"; done
say "STEP2 media key playpause (user pause)"; $PS "$ROOT/scripts/measure/mediakey.ps1" -Key playpause
for i in 5 10 15 20; do sleep 5; say "  +${i}s $(st)"; done
say "STEP3 media key playpause (resume)"; $PS "$ROOT/scripts/measure/mediakey.ps1" -Key playpause
sleep 4; say "  $(st)"
say "STEP4 media key next"; $PS "$ROOT/scripts/measure/mediakey.ps1" -Key next
for i in 5 10 15 20 25 30; do sleep 5; say "  +${i}s $(st)"; done
say "STEP5 media key prev"; $PS "$ROOT/scripts/measure/mediakey.ps1" -Key prev
for i in 5 10 15 20 25 30; do sleep 5; say "  +${i}s $(st)"; done
say "STEP6 warning check $($CDP eval "(() => ({ enforce: !!document.querySelector('ytd-enforcement-message-view-model'), text: /광고 차단|ad ?blocker/i.test(document.body.innerText) }))()")"
cp "$PROFILE/data/diag.log" "$OUT/$TAG.diag.log" 2>/dev/null
powershell -NoProfile -Command "Stop-Process -Name ytmusic-lite -ErrorAction SilentlyContinue"
sleep 3
