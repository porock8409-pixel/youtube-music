// 진단: 광고 구간 재생 상태를 짧은 간격으로 기록한다 (광고 표시, 시간, 길이, 멈춤, 버퍼 상태, 음소거, URL).
//   node adwatch.mjs <port> [seconds] [intervalMs]
// 상태가 바뀔 때와 currentTime이 거꾸로/크게 뛸 때만 한 줄씩 찍는다.
const [port, secs = '120', iv = '250'] = process.argv.slice(2)
const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
const page = targets.find(t => t.type === 'page' && /youtube\.com\//.test(t.url))
const ws = new WebSocket(page.webSocketDebuggerUrl)
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej })
let id = 0; const pending = new Map()
ws.onmessage = (m) => { const msg = JSON.parse(m.data); if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id) } }
const send = (method, params = {}) => new Promise(res => { const i = ++id; pending.set(i, res); ws.send(JSON.stringify({ id: i, method, params })) })
// 'ended' 이벤트를 광고 여부와 함께 센다 (광고를 끝으로 보내면 ended가 나는지 — 커스텀 큐는 ended로 다음 곡을 튼다)
const EXPR = `(() => { const v = document.querySelector('video');
  if (v && !v.__aw) { v.__aw = 1; window.__ended = []; v.addEventListener('ended', () => window.__ended.push((document.querySelector('.ad-showing') ? 'AD@' : 'song@') + v.currentTime.toFixed(1))) } const p = document.getElementById('movie_player');
  const d = p && p.getVideoData ? p.getVideoData() : {};
  return v ? { ad: !!document.querySelector('.ad-showing'), adi: !!document.querySelector('.ad-interrupting'), t: +v.currentTime.toFixed(2), dur: +(v.duration||0).toFixed(2),
    paused: v.paused, rs: v.readyState, muted: v.muted, vol: v.volume, ps: p && p.getPlayerState ? p.getPlayerState() : null, vid: d.video_id, src: (v.src||'').slice(0,40),
    skip: !!document.querySelector('.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern'), vis: document.visibilityState, ended: (window.__ended||[]).join(',') } : { novideo: true } })()`
const t0 = Date.now(); let prev = null
while (Date.now() - t0 < Number(secs) * 1000) {
  const r = await send('Runtime.evaluate', { expression: EXPR, returnByValue: true })
  const s = r.result?.result?.value || {}
  const key = JSON.stringify({ ...s, t: undefined })
  const jump = prev && s.t !== undefined && prev.t !== undefined && (s.t < prev.t - 0.5 || s.t > prev.t + 2)
  if (!prev || key !== JSON.stringify({ ...prev, t: undefined }) || jump)
    console.log(((Date.now() - t0) / 1000).toFixed(2).padStart(7), jump ? 'JUMP' : '    ', JSON.stringify(s))
  prev = s
  await new Promise(r => setTimeout(r, Number(iv)))
}
ws.close(); process.exit(0)
