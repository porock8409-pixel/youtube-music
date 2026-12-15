#!/usr/bin/env bash
# 0.3.8 CPU 비교: run-session.sh(0.3.8 → 0.3.7 → 0.3.8 → 0.3.7) + 0.3.8 '미니 모드로 시작'(창을 한 번도 안 띄운 숨김 + 막대) 3×60초
set -u
ROOT=$(cd "$(dirname "$0")/../.." && pwd); R=$ROOT/measure-results/v038; O=$R/cpu; mkdir -p "$O"
export YTLITE_ALLOW_MULTI=1
n=0
for v in 038 037 038 037; do
  n=$((n+1))
  EXE=$R/exe$v/ytmusic-lite.exe bash "$ROOT/scripts/measure/run-session.sh" lite "$O/v$v-run$n" 30 3 60 > "$O/v$v-run$n.out" 2>&1
done
# 미니 모드로 시작: 같은 곡(기록 첫 곡)으로 시작, 볼륨 0.5·반복, 광고가 끝나 재생될 때까지 기다린 뒤 측정
P=$O/startmini-profile; rm -rf "$P"; mkdir -p "$P/data"
echo '{"miniPlayer":{"overlayLeft":930}}' > "$P/data/config.json"
echo '[{"title":"Rick Astley - Never Gonna Give You Up","artist":"Rick Astley","videoId":"dQw4w9WgXcQ","url":"https://www.youtube.com/watch?v=dQw4w9WgXcQ","playedAt":1}]' > "$P/data/history.json"
mkdir -p "$P/wv2/EBWebView"   # 'WebView2 폴더 있음' = 미니 모드로 시작하는 조건
ENVX="YTLITE_TEST_LOGIN=1 YTLITE_INNER=1280x684" bash "$ROOT/scripts/measure/plaunch.sh" "$R/exe038/ytmusic-lite.exe" "$P" none
sleep 20
CDP="timeout 30 node $ROOT/scripts/measure/cdp.mjs"
for i in $(seq 1 72); do
  st=$($CDP 29431 eval "(() => { const v = document.querySelector('video'); if (!v) return 'novideo'; if (document.querySelector('.ad-showing')) return 'ad'; v.loop = true; v.volume = 0.5; v.muted = false; if (v.paused) { v.play(); return 'paused' } return 'ok' })()" || echo err)
  echo "[startmini/ready $i] $st" >> "$O/startmini.out"
  [ "$st" = '"ok"' ] && break; sleep 5
done
ROOTPID=$(powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='ytmusic-lite.exe'\" | Where-Object { (Get-Process -Id \$_.ParentProcessId -ErrorAction SilentlyContinue).ProcessName -ne 'ytmusic-lite' } | Select-Object -First 1 -ExpandProperty ProcessId")
powershell -NoProfile -File "$ROOT/scripts/measure/popprobe.ps1" -Action rects >> "$O/startmini.out"
$CDP 29431 status >> "$O/startmini.out"; echo >> "$O/startmini.out"
powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT/scripts/measure/measure.ps1" -RootPid $ROOTPID -Label "lite038-startmini-hidden-playing" -Warmup 30 -Runs 3 -Seconds 60 -OutCsv "$(cygpath -aw "$O")\\startmini.csv" >> "$O/startmini.out" 2>&1
$CDP 29431 status >> "$O/startmini.out"
taskkill //IM ytmusic-lite.exe //T //F > /dev/null 2>&1
echo done >> "$O/startmini.out"
