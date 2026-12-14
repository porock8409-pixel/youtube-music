#!/usr/bin/env bash
# 진단: 시제품 (a) 재생+창 표시 상태에서 한 가지 설정만 바꿔 프로세스 종류별 CPU를 본다.
#   NAME=av1off YTLITE_BLOCK_AV1=1 bash scripts/measure/exp-a.sh <out-dir> [warm] [secs]
# 조건: run-session.sh와 같은 곡·볼륨·창 크기·비로그인 스크래치 프로필. 측정 전후 PC 전체 CPU% 기록.
set -uo pipefail
OUT=$1; WARM=${2:-20}; SECS=${3:-60}; NAME=${NAME:-base}
ROOT=$(cd "$(dirname "$0")/../.." && pwd); M="$ROOT/scripts/measure"; mkdir -p "$OUT"
VID=dQw4w9WgXcQ; PORT=29450; P="$OUT/profile-$NAME"; rm -rf "$P"; mkdir -p "$P"
(YTLITE_DATA_DIR=$(cygpath -w "$P/data") YTLITE_PROFILE_DIR=$(cygpath -w "$P/wv2") YTLITE_LEGACY_DIR='C:\nonexistent' \
 YTLITE_DEBUG_PORT=$PORT YTLITE_INNER=1280x684 YTLITE_START_URL="https://www.youtube.com/watch?v=$VID" YTLITE_ALLOW_MULTI=1 \
 "$ROOT/rust-lite/target/release/ytmusic-lite.exe" > "$OUT/$NAME.log" 2>&1 &)
sleep 8
for i in $(seq 1 72); do
  st=$(node "$M/cdp.mjs" $PORT eval "(() => { const v = document.querySelector('video'); if (!v) return 'novideo'; if (document.querySelector('.ad-showing')) { if (v.paused) v.play(); return 'ad' } v.loop = true; v.volume = 0.5; v.muted = false; if (v.paused) { v.play(); return 'paused' } return 'ok' })()" 2>/dev/null)
  [ "$st" = '"ok"' ] && break; sleep 5
done
LP=$(powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='ytmusic-lite.exe'\" | Select-Object -First 1 -ExpandProperty ProcessId")
sys() { powershell -NoProfile -Command "\$c=(Get-Counter '\Processor(_Total)\% Processor Time' -SampleInterval 1 -MaxSamples 5).CounterSamples.CookedValue; 'sysCPU {0:N1}' -f ((\$c | Measure-Object -Average).Average)"; }
sleep $WARM
{
  echo "== $NAME  extra='${YTLITE_EXTRA_ARGS:-}' av1block=${YTLITE_BLOCK_AV1:-}"
  echo "before $(sys)"
  powershell -NoProfile -File "$M/breakdown.ps1" -RootPid $LP -Seconds $SECS
  echo "after $(sys)"
  node "$M/cdp.mjs" $PORT eval "(()=>{const p=document.getElementById('movie_player');const s=p.getStatsForNerds?p.getStatsForNerds():{};const v=document.querySelector('video');const q=v.getVideoPlaybackQuality();return JSON.stringify({codecs:s.codecs,res:s.resolution,paused:v.paused,ad:!!document.querySelector('.ad-showing'),frames:q.totalVideoFrames})})()"
} | tee -a "$OUT/exp.log"
taskkill //PID $LP //T //F > /dev/null 2>&1; sleep 3
