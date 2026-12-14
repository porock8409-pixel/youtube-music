// 측정 보조: 로컬에서 띄운 앱(Electron --remote-debugging-port / WebView2 YTLITE_DEBUG_PORT)의
// YouTube 페이지에 Chrome DevTools Protocol로 붙어 식을 평가한다. 127.0.0.1 전용.
//   node cdp.mjs <port> status                → 재생 상태 JSON (URL, paused, currentTime, volume, 화질, visibility)
//   node cdp.mjs <port> eval "<js expression>"
//   node cdp.mjs <port> goto <url>
//   node cdp.mjs <port> targets              → 페이지 목록
// 측정 구간 중에는 연결하지 않는다(연결 자체의 부하를 빼기 위해) — 구간 앞뒤에만 쓴다.
const [port, action = 'status', ...rest] = process.argv.slice(2)
if (!port) { console.error('usage: node cdp.mjs <port> status|eval|goto ...'); process.exit(2) }

const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
if (action === 'targets') { console.log(JSON.stringify(targets.filter(t => t.type === 'page').map(t => t.url))); process.exit(0) }
// CDP_URL_MATCH=mini.html 처럼 주면 그 URL을 가진 페이지(미니 플레이어·가사 팝업)에 붙는다
const match = process.env.CDP_URL_MATCH
const page = targets.find(t => t.type === 'page' && (match ? t.url.includes(match) : /^https:\/\/(www\.)?youtube\.com\//.test(t.url)))
if (!page) { console.error('youtube page target not found:', targets.map(t => t.url)); process.exit(1) }

const ws = new WebSocket(page.webSocketDebuggerUrl)
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej })
let id = 0
const pending = new Map()
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data)
  if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id) }
}
const send = (method, params = {}) => new Promise(res => { const i = ++id; pending.set(i, res); ws.send(JSON.stringify({ id: i, method, params })) })
const evaluate = async (expression) => {
  const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })
  return r.result?.result?.value ?? r.result?.exceptionDetails?.text ?? null
}

const STATUS = `(() => { const v = document.querySelector('video'); const p = document.getElementById('movie_player');
  return { url: location.href, hasVideo: !!v, paused: v ? v.paused : null, t: v ? +v.currentTime.toFixed(2) : null,
    volume: v ? v.volume : null, muted: v ? v.muted : null,
    quality: p && p.getPlaybackQuality ? p.getPlaybackQuality() : null,
    ad: !!document.querySelector('.ad-showing'), visibility: document.visibilityState,
    w: innerWidth, h: innerHeight } })()`

let out
if (action === 'status') out = await evaluate(STATUS)
else if (action === 'eval') out = await evaluate(rest.join(' '))
else if (action === 'goto') out = await send('Page.navigate', { url: rest[0] })
console.log(JSON.stringify(out))
ws.close()
process.exit(0)
