#!/usr/bin/env bash
# 0.3.5: 숨김+미니 재생 중 '그리기 유지'(숨긴 창에서 WebView IsVisible=true)를 억지로 켜 두었을 때의 CPU·메모리를 잰다(광고 중 비용 추정).
#   [EXE=<경로>/ytmusic-lite.exe] bash scripts/measure/render-cost.sh <out-dir> [warmup=30] [runs=3] [seconds=60]
set -euo pipefail
OUT=$1; WARM=${2:-30}; RUNS=${3:-3}; SECS=${4:-60}
ROOT=$(cd "$(dirname "$0")/../.." && pwd); mkdir -p "$OUT"; OUTW=$(cygpath -w "$OUT")
VID=dQw4w9WgXcQ; PORT=29431; PROFILE="$OUT/profile-render"; rm -rf "$PROFILE"; mkdir -p "$PROFILE"
PS="powershell -NoProfile -ExecutionPolicy Bypass -File"; CDP="timeout 30 node $ROOT/scripts/measure/cdp.mjs"
(YTLITE_DATA_DIR=$(cygpath -w "$PROFILE/data") YTLITE_PROFILE_DIR=$(cygpath -w "$PROFILE/wv2") YTLITE_LEGACY_DIR='C:\nonexistent' \
 YTLITE_DEBUG_PORT=$PORT YTLITE_INNER=1280x684 YTLITE_START_URL="https://www.youtube.com/watch?v=$VID" \
 "${EXE:-$ROOT/rust-lite/target/release/ytmusic-lite.exe}" > "$OUT/render.log" 2>&1 &)
sleep 20
ROOTPID=$(powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='ytmusic-lite.exe'\" | Where-Object { (Get-Process -Id \$_.ParentProcessId -ErrorAction SilentlyContinue).ProcessName -ne 'ytmusic-lite' } | Select-Object -First 1 -ExpandProperty ProcessId")
for i in $(seq 1 72); do
  st=$($CDP $PORT eval "(() => { const v = document.querySelector('video'); if (!v) return 'novideo'; if (document.querySelector('.ad-showing')) return 'ad'; v.loop = true; v.volume = 0.5; if (v.paused) { v.play(); return 'paused' } return 'ok' })()" || echo err)
  [ "$st" = '"ok"' ] && break; sleep 5
done
$PS "$ROOT/scripts/measure/win.ps1" -ProcName ytmusic-lite -Title "YouTube Music Lite" -Action minimize | tee -a "$OUT/render.session.log"
sleep 8
# 페이지가 '그리기 유지 켬'을 보낸 것처럼 호스트에 알림(페이지 쪽 상태는 바뀌지 않으므로 끄라는 말도 안 감)
$CDP $PORT eval "(window.ipc.postMessage(JSON.stringify({ t: 'render', on: true, why: 'measure' })), 1)" >/dev/null
sleep 3
echo "probe: $(node $ROOT/scripts/measure/probe-render.mjs $PORT 2000)" | tee -a "$OUT/render.session.log"
$PS "$ROOT/scripts/measure/measure.ps1" -RootPid $ROOTPID -Label "lite-d-hidden-render-hold" -Warmup $WARM -Runs $RUNS -Seconds $SECS -OutCsv "$OUTW\\results.csv" | tee -a "$OUT/render.session.log"
echo "probe-after: $(node $ROOT/scripts/measure/probe-render.mjs $PORT 2000)" | tee -a "$OUT/render.session.log"
taskkill //PID $ROOTPID //T //F > /dev/null 2>&1 || true
sleep 3
