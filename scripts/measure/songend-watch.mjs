// 0.3.4 확인: 숨김+미니 상태에서 곡 끝 → 광고 → 다음 곡이 스스로 이어지는지 기록한다.
//   node songend-watch.mjs <port> <seconds> [pollMs=5000] [seekEnd=1]
// pollMs마다 한 번 상태를 읽고(관찰 부하를 줄이려 짧게 폴링하지 않음), 바뀔 때만 한 줄 찍는다.
// seekEnd=1이면 본곡이 25초 넘게 재생된 곡마다 한 번, 끝 8초 전으로 보낸다(시험용 — 곡 끝을 빨리 만들기 위함, 앱 기능 아님).
// 본곡/광고가 30초 넘게 재생되지 않으면 STALL 줄을 찍는다.
const [port, secs = '600', iv = '5000', seekEnd = '1'] = process.argv.slice(2)
const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
const page = targets.find(t => t.type === 'page' && /youtube\.com\//.test(t.url))
const ws = new WebSocket(page.webSocketDebuggerUrl)
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej })
let id = 0; const pending = new Map()
ws.onmessage = (m) => { const msg = JSON.parse(m.data); if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id) } }
const send = (method, params = {}) => new Promise(res => { const i = ++id; pending.set(i, res); ws.send(JSON.stringify({ id: i, method, params })) })
const ev = async (e) => (await send('Runtime.evaluate', { expression: e, returnByValue: true })).result?.result?.value
const EXPR = `(() => { const v = document.querySelector('video'); const p = document.getElementById('movie_player');
  const d = p && p.getVideoData ? p.getVideoData() : {};
  const sk = document.querySelector('.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern');
  return { ad: !!(p && p.classList.contains('ad-showing')), ps: p && p.getPlayerState ? p.getPlayerState() : null, paused: v ? v.paused : null,
    t: v ? +v.currentTime.toFixed(1) : null, dur: v ? +(v.duration||0).toFixed(1) : null, vid: d.video_id || '',
    skip: !!(sk && sk.getClientRects().length), vis: document.visibilityState,
    warn: !!document.querySelector('ytd-enforcement-message-view-model') || /광고 차단|ad ?blocker/i.test(document.body ? document.body.innerText.slice(0, 20000) : '') } })()`
const t0 = Date.now(); let prev = null; const seeked = new Set(); let lastAdvance = Date.now(); let lastT = -1; let stallLogged = false
let songEnds = 0
const ts = () => ((Date.now() - t0) / 1000).toFixed(1).padStart(7)
while (Date.now() - t0 < Number(secs) * 1000) {
  const s = await ev(EXPR) || {}
  const key = JSON.stringify({ ad: s.ad, ps: s.ps, paused: s.paused, vid: s.vid, skip: s.skip, warn: s.warn })
  if (!prev || key !== prev) console.log(ts(), JSON.stringify(s))
  prev = key
  if (s.t !== lastT && s.paused === false) { lastAdvance = Date.now(); stallLogged = false }
  lastT = s.t
  if (!stallLogged && Date.now() - lastAdvance > 30000) { console.log(ts(), 'STALL', JSON.stringify(s)); stallLogged = true }
  if (seekEnd === '1' && !s.ad && s.ps === 1 && s.t > 25 && s.dur > 60 && s.t < s.dur - 12 && !seeked.has(s.vid)) {
    seeked.add(s.vid); songEnds++
    await ev(`(() => { const v = document.querySelector('video'); v.currentTime = v.duration - 8 })()`)
    console.log(ts(), `SEEK-END #${songEnds} ${s.vid} dur=${s.dur}`)
  }
  await new Promise(r => setTimeout(r, Number(iv)))
}
console.log(ts(), `DONE songEnds=${songEnds}`)
ws.close(); process.exit(0)
