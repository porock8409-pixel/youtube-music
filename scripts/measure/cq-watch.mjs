// 0.3.5 확인: 커스텀 큐(앱 재생목록)로 숨긴 채 곡을 여러 번 넘긴다. 본곡이 4초 넘게 흐르면 끝 3초 전으로 보내(시험용) 곡 끝을 만들고,
// 앱이 다음 곡을 열어 그 곡이 흐르기까지 걸린 시간을 적는다. 45초 넘게 아무것도 안 흐르면 STALL.
//   node cq-watch.mjs <port> <seconds> [maxSongs=10]
const [port, secs = '600', maxSongs = '10'] = process.argv.slice(2)
const t0 = Date.now(); const ts = () => ((Date.now() - t0) / 1000).toFixed(1).padStart(7)
let ws, id = 0; const pending = new Map()
async function connect() {
  const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
  const page = targets.find(t => t.type === 'page' && /youtube\.com\//.test(t.url))
  ws = new WebSocket(page.webSocketDebuggerUrl)
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej })
  ws.onmessage = (m) => { const msg = JSON.parse(m.data); if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id) } }
  ws.onclose = () => { ws = null }
}
const ev = async (e) => {
  if (!ws) await connect()
  return new Promise(res => { const i = ++id; pending.set(i, (r) => res(r.result?.result?.value)); ws.send(JSON.stringify({ id: i, method: 'Runtime.evaluate', params: { expression: e, returnByValue: true } })); setTimeout(() => { if (pending.has(i)) { pending.delete(i); res(null) } }, 5000) })
}
const EXPR = `(() => { const v = document.querySelector('#movie_player video') || document.querySelector('video'); const p = document.getElementById('movie_player');
  const m = location.href.match(/[?&]v=([^&#]+)/);
  return { vid: m ? m[1] : '', ad: !!(p && p.classList.contains('ad-showing')), ps: p && p.getPlayerState ? p.getPlayerState() : null,
    paused: v ? v.paused : null, t: v ? +v.currentTime.toFixed(1) : null, dur: v ? +(v.duration||0).toFixed(1) : null, rs: v ? v.readyState : null,
    warn: !!document.querySelector('ytd-enforcement-message-view-model') } })()`
let prevKey = '', lastT = -1, lastAdv = Date.now(), stall = false, songs = 0
const seeked = new Map(); let curVid = ''
while (Date.now() - t0 < Number(secs) * 1000 && songs < Number(maxSongs)) {
  let s
  try { s = await ev(EXPR) } catch (_) { ws = null }
  s = s || {}
  const key = JSON.stringify({ vid: s.vid, ad: s.ad, ps: s.ps, paused: s.paused, warn: s.warn })
  if (key !== prevKey) console.log(ts(), JSON.stringify(s)); prevKey = key
  if (s.vid && s.vid !== curVid) { if (curVid && seeked.has(curVid)) console.log(ts(), `NEXT ${curVid} -> ${s.vid} url-change ${((Date.now() - seeked.get(curVid)) / 1000).toFixed(1)}s after seek`); curVid = s.vid }
  if (s.t !== lastT && s.paused === false) { if (stall) console.log(ts(), `STALL-END after ${((Date.now() - lastAdv) / 1000).toFixed(0)}s`); lastAdv = Date.now(); stall = false }
  lastT = s.t
  if (!stall && Date.now() - lastAdv > 45000) { console.log(ts(), 'STALL', JSON.stringify(s)); stall = true }
  if (!s.ad && s.ps === 1 && s.t > 4 && s.dur > 30 && s.t < s.dur - 10 && !seeked.has(s.vid)) {
    if (seeked.size) console.log(ts(), `PLAYING ${s.vid} t=${s.t}`)
    seeked.set(s.vid, Date.now()); songs++
    await ev(`(() => { const v = document.querySelector('#movie_player video') || document.querySelector('video'); v.currentTime = v.duration - 3; return 1 })()`)
    console.log(ts(), `SEEK-END #${songs} ${s.vid}`)
  }
  await new Promise(r => setTimeout(r, 2000))
}
console.log(ts(), `DONE songs=${songs}`)
process.exit(0)
