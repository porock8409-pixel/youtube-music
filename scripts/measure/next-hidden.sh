# usage: nexttest.sh <exe> <profile> <log> <startVid>
cd C:/Users/FURSYS/orca/workspaces/youtube-music/rust-webview2-prototype
EXE=$1; PROFILE=$2; LOG=$3; VID=$4
powershell -NoProfile -Command "Stop-Process -Name ytmusic-lite -ErrorAction SilentlyContinue"; sleep 3
mkdir -p $PROFILE
(YTLITE_DATA_DIR=$(cygpath -w "$PROFILE/data") YTLITE_PROFILE_DIR=$(cygpath -w "$PROFILE/wv2") YTLITE_LEGACY_DIR='C:\nonexistent' YTLITE_DEBUG_PORT=29431 YTLITE_START_URL="https://www.youtube.com/watch?v=$VID" $EXE > $LOG.app.log 2>&1 &)
for i in $(seq 1 30); do curl -s http://127.0.0.1:29431/json/list | grep -q youtube && break; sleep 1; done
sleep 4; powershell -NoProfile -ExecutionPolicy Bypass -File scripts/measure/win.ps1 -ProcName ytmusic-lite -Title "YouTube Music Lite" -Action minimize
S="node scripts/measure/cdp.mjs 29431 eval"
for i in $(seq 1 120); do
  r=$($S "(() => { const p=document.getElementById('movie_player'); const v=document.querySelector('video'); return (p && !p.classList.contains('ad-showing') && v && !v.paused && v.currentTime > 3) ? 'ok' : 'wait' })()")
  [ "$r" = '"ok"' ] && break; sleep 5
done
echo "ready after $i polls" > $LOG.next.log
for k in 1 2 3; do
  before=$($S "location.href.split('v=')[1]")
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/measure/mediakey.ps1 -Key next
  moved=no
  for j in $(seq 1 30); do sleep 1; now=$($S "location.href.split('v=')[1]"); [ "$now" != "$before" ] && { moved="yes@${j}s"; break; }; done
  echo "next#$k before=$before after=$now moved=$moved status=$(node scripts/measure/cdp.mjs 29431 status | cut -c1-160)" >> $LOG.next.log
  # 광고가 끝나고 본곡이 재생될 때까지 대기
  for i in $(seq 1 120); do
    r=$($S "(() => { const p=document.getElementById('movie_player'); const v=document.querySelector('video'); return (p && !p.classList.contains('ad-showing') && v && !v.paused && v.currentTime > 3) ? 'ok' : 'wait' })()")
    [ "$r" = '"ok"' ] && break; sleep 5
  done
done
cat $LOG.next.log
