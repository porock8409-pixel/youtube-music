#!/usr/bin/env bash
# 0.3.5 확인: 창을 숨기고(최소화=트레이+미니) 커스텀 큐(앱 재생목록 8곡)로 곡을 여러 번 넘긴다(비로그인 스크래치 프로필).
#   [EXE=<exe>] [ENVX="YTLITE_NO_RENDER_HOLD=1"] bash scripts/measure/cq-hidden.sh <out-dir> <tag> [seconds=900] [maxSongs=10]
set -uo pipefail
OUT=$1; TAG=$2; SECS=${3:-900}; MAX=${4:-10}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=29434; PROFILE="$OUT/profile-$TAG"; rm -rf "$PROFILE"; mkdir -p "$PROFILE/data"
S=""; for v in kJQP7kiw5Fk JGwWNGJdvx8 9bZkp7q19f0 OPf0YbXqDm0 RgKAFK5djSk fJ9rUzIMcZQ 60ItHLz5WEA dQw4w9WgXcQ hT_nvWreIhg CevxZvSJLk8 YQHsXMglC9A; do
  S="$S{\"videoId\":\"$v\",\"title\":\"t-$v\",\"artist\":\"a\",\"url\":\"https://www.youtube.com/watch?v=$v\"},"; done
echo "{\"version\":1,\"activePlaylistId\":\"t1\",\"playlists\":[{\"id\":\"t1\",\"name\":\"test\",\"createdAt\":\"2026-12-15T00:00:00Z\",\"updatedAt\":\"2026-12-15T00:00:00Z\",\"songs\":[${S%,}]}]}" > "$PROFILE/data/playlists.json"
PROC=$(basename "${EXE:-ytmusic-lite.exe}" .exe)
(env ${ENVX:-} YTLITE_DATA_DIR=$(cygpath -w "$PROFILE/data") YTLITE_PROFILE_DIR=$(cygpath -w "$PROFILE/wv2") YTLITE_LEGACY_DIR='C:\nonexistent' \
 YTLITE_DEBUG_PORT=$PORT YTLITE_START_URL="https://www.youtube.com/watch?v=kJQP7kiw5Fk" \
 "${EXE:-$ROOT/rust-lite/target/release/ytmusic-lite.exe}" > "$OUT/$TAG.app.log" 2>&1 &)
for i in $(seq 1 30); do curl -s "http://127.0.0.1:$PORT/json/list" | grep -q youtube && break; sleep 1; done
sleep 15
powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT/scripts/measure/win.ps1" -ProcName $PROC -Title "YouTube Music Lite" -Action minimize > "$OUT/$TAG.session.log"
for i in $(seq 1 20); do node "$ROOT/scripts/measure/cdp.mjs" $PORT targets | grep -q mini && break; sleep 2; done
echo "mini wait $i" >> "$OUT/$TAG.session.log"
echo "play: $(CDP_URL_MATCH=mini node "$ROOT/scripts/measure/cdp.mjs" $PORT eval "(window.electronAPI.playFromQueue(0), 1)")" >> "$OUT/$TAG.session.log"
sleep 3
node "$ROOT/scripts/measure/cq-watch.mjs" $PORT $SECS $MAX > "$OUT/$TAG.watch.log" 2>&1
powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT/scripts/measure/win.ps1" -ProcName $PROC -Action list >> "$OUT/$TAG.session.log"
cp "$PROFILE/data/diag.log" "$OUT/$TAG.diag.log" 2>/dev/null
powershell -NoProfile -Command "Stop-Process -Name $PROC -ErrorAction SilentlyContinue"
sleep 3
