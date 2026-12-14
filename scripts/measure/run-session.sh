#!/usr/bin/env bash
# 한 앱의 3개 상태를 차례로 측정한다. 두 앱을 동시에 띄우지 않는다(순차 실행).
#   bash scripts/measure/run-session.sh electron|lite <out-dir> [warmup] [runs] [seconds]
#   시제품의 다른 빌드: EXE=<경로>/ytmusic-lite.exe (파일 이름은 ytmusic-lite.exe여야 프로세스를 찾는다)
# 조건: 같은 곡(dQw4w9WgXcQ, loop), 같은 볼륨(video.volume=0.5), 음악 전용 모드 기본값(ON, 최저 화질) 양쪽 동일,
#       YouTube 뷰포트 1280x684(기존판 1280x720 창 - 타이틀바 36), 비로그인 별도 프로필(스크래치), 원격 디버깅 포트 켬(양쪽).
# 상태: a=재생+창 표시, b=재생+최소화(→둘 다 메인 창을 숨기고 미니 플레이어(확장 모드)를 띄움. 시제품 0.2.0부터 같은 조건), c=일시정지(숨김 상태 유지)
set -euo pipefail
APP=$1; OUT=$2; WARM=${3:-30}; RUNS=${4:-3}; SECS=${5:-60}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$OUT"; OUTW=$(cygpath -w "$OUT")
VID=dQw4w9WgXcQ
PS="powershell -NoProfile -ExecutionPolicy Bypass -File"
WIN="$PS $ROOT/scripts/measure/win.ps1"
MEAS="$PS $ROOT/scripts/measure/measure.ps1"
CDP="timeout 30 node $ROOT/scripts/measure/cdp.mjs"
PROFILE="$OUT/profile-$APP"; rm -rf "$PROFILE"; mkdir -p "$PROFILE"

if [ "$APP" = electron ]; then
  PORT=29432; PROC=electron; TITLE="YouTube Music"; W=1280; H=720
  echo '{ "onboardingComplete": true }' > "$PROFILE/config.json"
  echo "[{\"title\":\"Rick Astley - Never Gonna Give You Up\",\"artist\":\"Rick Astley\",\"videoId\":\"$VID\",\"url\":\"https://www.youtube.com/watch?v=$VID\",\"playedAt\":1}]" > "$PROFILE/history.json"
  (cd "$ROOT" && ./node_modules/electron/dist/electron.exe . --user-data-dir="$(cygpath -w "$PROFILE")" --remote-debugging-port=$PORT > "$OUT/$APP.log" 2>&1 &)
else
  PORT=29431; PROC=ytmusic-lite; TITLE="YouTube Music Lite"; W=0; H=0
  # 진단용: LITE_CONFIG='{"miniPlayer":{"marquee":false}}' 처럼 시작 설정을 줄 수 있다
  if [ -n "${LITE_CONFIG:-}" ]; then mkdir -p "$PROFILE/data"; echo "$LITE_CONFIG" > "$PROFILE/data/config.json"; fi
  (YTLITE_DATA_DIR=$(cygpath -w "$PROFILE/data") YTLITE_PROFILE_DIR=$(cygpath -w "$PROFILE/wv2") YTLITE_LEGACY_DIR='C:\nonexistent' \
   YTLITE_DEBUG_PORT=$PORT YTLITE_INNER=1280x684 YTLITE_START_URL="https://www.youtube.com/watch?v=$VID" \
   "${EXE:-$ROOT/rust-lite/target/release/ytmusic-lite.exe}" > "$OUT/$APP.log" 2>&1 &)
fi
sleep 20
ROOTPID=$(powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='$PROC.exe'\" | Where-Object { (Get-Process -Id \$_.ParentProcessId -ErrorAction SilentlyContinue).ProcessName -ne '$PROC' } | Select-Object -First 1 -ExpandProperty ProcessId")
echo "root pid=$ROOTPID" | tee -a "$OUT/session.log"
# 측정 곡이 실제로 재생 중(광고 아님, 멈춤 아님)이 될 때까지 최대 6분 기다린다(광고는 끝날 때까지 재생 — 2026-12 현재 건너뛰기 버튼의 스크립트 click()이 듣지 않음). 광고에 걸려 멈춘 채로 측정되는 일을 막는다(3회차 기존판에서 실제로 발생).
ready=0
for i in $(seq 1 72); do
  st=$($CDP $PORT eval "(() => { const v = document.querySelector('video'); if (!v) return 'novideo'; const ad = !!document.querySelector('.ad-showing'); if (ad) { if (v.paused) v.play(); return 'ad' } v.loop = true; v.volume = 0.5; v.muted = false; if (v.paused) { v.play(); return 'paused' } return location.href.includes('$VID') ? 'ok' : 'other' })()" || echo err)
  echo "[$APP/ready $i] $st" | tee -a "$OUT/session.log"
  if [ "$st" = '"ok"' ]; then ready=1; break; fi
  if [ $i = 48 ]; then $CDP $PORT goto "https://www.youtube.com/watch?v=$VID" >/dev/null || true; fi
  sleep 5
done
[ $ready = 1 ] || { echo "[$APP] 재생 상태가 되지 않아 중단" | tee -a "$OUT/session.log"; exit 1; }

state() { echo "[$APP/$1] $($CDP $PORT status)" | tee -a "$OUT/session.log"; }
# PC 전체 부하: 5초 평균 전체 CPU%, 사용 중 메모리, CPU 상위 프로세스(측정 대상 앱 제외는 하지 않음 — 그대로 기록)
sysload() { powershell -NoProfile -Command "\$c=(Get-Counter '\Processor(_Total)\% Processor Time' -SampleInterval 1 -MaxSamples 5).CounterSamples.CookedValue; \$os=Get-CimInstance Win32_OperatingSystem; '[sys] ${1:-before} total CPU% (5s) = {0:N1}, RAM used = {1:N1} GB / {2:N1} GB' -f ((\$c | Measure-Object -Average).Average), ((\$os.TotalVisibleMemorySize-\$os.FreePhysicalMemory)/1MB), (\$os.TotalVisibleMemorySize/1MB)" | tee -a "$OUT/session.log"; }
toprocs() { powershell -NoProfile -Command "\$a=Get-Process | Select-Object Id,ProcessName,CPU; Start-Sleep 5; \$b=Get-Process | Select-Object Id,ProcessName,CPU; \$m=@{}; \$a | ForEach-Object { \$m[\$_.Id]=\$_.CPU }; \$b | Where-Object { \$m.ContainsKey(\$_.Id) -and \$_.CPU } | ForEach-Object { [pscustomobject]@{n=\$_.ProcessName; pct=[Math]::Round((\$_.CPU-\$m[\$_.Id])/5/[Environment]::ProcessorCount*100,2)} } | Group-Object n | ForEach-Object { [pscustomobject]@{n=\$_.Name; pct=(\$_.Group | Measure-Object pct -Sum).Sum} } | Sort-Object pct -Descending | Select-Object -First 6 | ForEach-Object { '[sys] ${1:-top} {0} {1:N2}%' -f \$_.n, \$_.pct }" | tee -a "$OUT/session.log"; }

sysload session-start; toprocs session-start-top

# a) 재생 + 창 표시
$WIN -ProcName $PROC -Title "$TITLE" -Action show -Width $W -Height $H | tee -a "$OUT/session.log"
sleep 3; state a-before; sysload a-before
$MEAS -RootPid $ROOTPID -Label "$APP-a-visible-playing" -Warmup $WARM -Runs $RUNS -Seconds $SECS -OutCsv "$OUTW\\results.csv" | tee -a "$OUT/session.log"
state a-after; sysload a-after

# b) 재생 + 최소화(트레이)
$WIN -ProcName $PROC -Title "$TITLE" -Action minimize | tee -a "$OUT/session.log"
sleep 3; state b-before; sysload b-before
$MEAS -RootPid $ROOTPID -Label "$APP-b-minimized-playing" -Warmup $WARM -Runs $RUNS -Seconds $SECS -OutCsv "$OUTW\\results.csv" | tee -a "$OUT/session.log"
state b-after; sysload b-after
$WIN -ProcName $PROC -Action list | tee -a "$OUT/session.log"

# c) 일시정지 유휴 (숨김 상태 유지)
$CDP $PORT eval "document.querySelector('video').pause()" > /dev/null
sleep 2; state c-before; sysload c-before
$MEAS -RootPid $ROOTPID -Label "$APP-c-paused-hidden" -Warmup $WARM -Runs $RUNS -Seconds $SECS -OutCsv "$OUTW\\results.csv" | tee -a "$OUT/session.log"
state c-after; sysload c-after

taskkill //PID $ROOTPID //T //F > /dev/null 2>&1 || true
sleep 3
sysload session-end; toprocs session-end-top
echo "[$APP] done" | tee -a "$OUT/session.log"
