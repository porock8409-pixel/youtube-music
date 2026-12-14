#!/usr/bin/env bash
# 진단: 시제품의 숨김 상태((b) 재생 + 최소화 + 미니 플레이어, (c) 일시정지 + 미니)에서 프로세스별 CPU를 본다.
#   NAME=base [EXE=path] [LITE_CONFIG='{"miniPlayer":{"autoShow":false}}'] [YTLITE_...=...] bash scripts/measure/exp-hidden.sh <out-dir> [warm] [secs]
# 조건: run-session.sh와 같은 곡·볼륨·창 크기·비로그인 스크래치 프로필. 측정 전후 PC 전체 CPU%, 숨김 중 영상 프레임 수(디코드 여부)·재생 위치 기록.
set -uo pipefail
OUT=$1; WARM=${2:-30}; SECS=${3:-60}; NAME=${NAME:-base}
ROOT=$(cd "$(dirname "$0")/../.." && pwd); M="$ROOT/scripts/measure"; mkdir -p "$OUT"
EXE=${EXE:-$ROOT/rust-lite/target/release/ytmusic-lite.exe}
VID=dQw4w9WgXcQ; PORT=29451; P="$OUT/profile-$NAME"; rm -rf "$P"; mkdir -p "$P/data"
[ -n "${LITE_CONFIG:-}" ] && echo "$LITE_CONFIG" > "$P/data/config.json"
(YTLITE_DATA_DIR=$(cygpath -w "$P/data") YTLITE_PROFILE_DIR=$(cygpath -w "$P/wv2") YTLITE_LEGACY_DIR='C:\nonexistent' \
 YTLITE_DEBUG_PORT=$PORT YTLITE_INNER=1280x684 YTLITE_START_URL="https://www.youtube.com/watch?v=$VID" YTLITE_ALLOW_MULTI=1 \
 "$EXE" > "$OUT/$NAME.log" 2>&1 &)
sleep 8
ok=0
for i in $(seq 1 72); do
  st=$(node "$M/cdp.mjs" $PORT eval "(() => { const v = document.querySelector('video'); if (!v) return 'novideo'; if (document.querySelector('.ad-showing')) { if (v.paused) v.play(); return 'ad' } v.loop = true; v.volume = 0.5; v.muted = false; if (v.paused) { v.play(); return 'paused' } return 'ok' })()" 2>/dev/null)
  [ "$st" = '"ok"' ] && { ok=1; break; }; sleep 5
done
LP=$(powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='ytmusic-lite.exe'\" | Sort-Object CreationDate -Descending | Select-Object -First 1 -ExpandProperty ProcessId")
sys() { powershell -NoProfile -Command "\$c=(Get-Counter '\Processor(_Total)\% Processor Time' -SampleInterval 1 -MaxSamples 5).CounterSamples.CookedValue; 'sysCPU {0:N1}' -f ((\$c | Measure-Object -Average).Average)"; }
ST="(()=>{const v=document.querySelector('video');const q=v.getVideoPlaybackQuality();const p=document.getElementById('movie_player');const s=p&&p.getStatsForNerds?p.getStatsForNerds():{};return JSON.stringify({paused:v.paused,t:+v.currentTime.toFixed(1),ad:!!document.querySelector('.ad-showing'),frames:q.totalVideoFrames,dropped:q.droppedVideoFrames,codecs:s.codecs,res:s.resolution,vis:document.visibilityState,url:location.href.slice(-30)})})()"
{
  echo "== $NAME  ok=$ok exe=$(basename "$EXE") cfg='${LITE_CONFIG:-}' extra='${YTLITE_EXTRA_ARGS:-}' feat='${YTLITE_DISABLE_FEATURES:-}' $(date +%T)"
  powershell -NoProfile -File "$M/win.ps1" -ProcName ytmusic-lite -Title "YouTube Music Lite" -Action minimize
  sleep $WARM
  echo "b-before $(sys) $(node "$M/cdp.mjs" $PORT eval "$ST")"
  powershell -NoProfile -File "$M/breakdown.ps1" -RootPid $LP -Seconds $SECS
  echo "b-after $(sys) $(node "$M/cdp.mjs" $PORT eval "$ST")"
  powershell -NoProfile -File "$M/win.ps1" -ProcName ytmusic-lite -Action list
  if [ -z "${SKIP_C:-}" ]; then
    node "$M/cdp.mjs" $PORT eval "document.querySelector('video').pause()" > /dev/null
    sleep 20
    echo "c-before $(sys)"
    powershell -NoProfile -File "$M/breakdown.ps1" -RootPid $LP -Seconds $SECS
    echo "c-after $(sys) $(node "$M/cdp.mjs" $PORT eval "$ST")"
  fi
} 2>&1 | tee -a "$OUT/exp.log"
taskkill //PID $LP //T //F > /dev/null 2>&1; sleep 3
