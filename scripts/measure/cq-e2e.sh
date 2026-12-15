cd C:/Users/FURSYS/orca/workspaces/youtube-music/rust-webview2-prototype
OUT=docs/rust-port/measure-results/no-adskip; PROFILE=$OUT/profile-cq2; rm -rf $PROFILE; mkdir -p $PROFILE/data
cat > $PROFILE/data/playlists.json <<'J'
{"version":1,"activePlaylistId":"t1","playlists":[{"id":"t1","name":"test","createdAt":"2026-12-15T00:00:00Z","updatedAt":"2026-12-15T00:00:00Z","songs":[
{"videoId":"kJQP7kiw5Fk","title":"Despacito","artist":"Luis Fonsi","url":"https://www.youtube.com/watch?v=kJQP7kiw5Fk"},
{"videoId":"JGwWNGJdvx8","title":"Shape of You","artist":"Ed Sheeran","url":"https://www.youtube.com/watch?v=JGwWNGJdvx8"}]}]}
J
powershell -NoProfile -Command "Stop-Process -Name ytmusic-lite -ErrorAction SilentlyContinue"; sleep 3
(YTLITE_DATA_DIR=$(cygpath -w "$PROFILE/data") YTLITE_PROFILE_DIR=$(cygpath -w "$PROFILE/wv2") YTLITE_LEGACY_DIR='C:\nonexistent' YTLITE_DEBUG_PORT=29431 YTLITE_START_URL="https://www.youtube.com/watch?v=kJQP7kiw5Fk" rust-lite/target/release/ytmusic-lite.exe > $OUT/cq2.app.log 2>&1 &)
for i in $(seq 1 30); do curl -s http://127.0.0.1:29431/json/list | grep -q youtube && break; sleep 1; done
sleep 4; powershell -NoProfile -ExecutionPolicy Bypass -File scripts/measure/win.ps1 -ProcName ytmusic-lite -Title "YouTube Music Lite" -Action minimize
for i in $(seq 1 20); do node scripts/measure/cdp.mjs 29431 targets | grep -q mini && break; sleep 2; done; echo "mini wait $i"; node scripts/measure/cdp.mjs 29431 targets | tr , "\n" | grep -v googlesyndication
echo "play: $(CDP_URL_MATCH=mini node scripts/measure/cdp.mjs 29431 eval "(window.electronAPI.playFromQueue(0), 1)")"; sleep 5; echo "customQueue? $(node scripts/measure/cdp.mjs 29431 eval "document.querySelector('.ytp-autonav-toggle-button')?.getAttribute('aria-checked')")"
S="node scripts/measure/cdp.mjs 29431 eval"
sleep 8
for i in $(seq 1 150); do
  r=$($S "(() => { const p=document.getElementById('movie_player'); const v=document.querySelector('video'); return (p && !p.classList.contains('ad-showing') && v && !v.paused && v.currentTime > 3) ? 'ok' : 'wait' })()")
  [ "$r" = '"ok"' ] && break; sleep 4
done
echo "content after $i polls url=$($S 'location.href')"
$S "(() => { const v=document.querySelector('video'); v.currentTime = v.duration - 3; return 1 })()"
for i in $(seq 1 150); do sleep 4; u=$($S 'location.href'); case "$u" in *JGwWNGJdvx8*) break;; esac; done
echo "after end: $((i*4))s url=$u"
grep -E "queue-end" $PROFILE/data/diag.log
