// 진단: 페이지의 JS CPU 프로필(CDP Profiler)을 N초 받아 self time 상위 함수·URL을 요약한다.
//   node jsprofile.mjs <port> [seconds] [urlMatch]
const [port, secs = '30', match] = process.argv.slice(2)
const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
const page = targets.find(t => t.type === 'page' && (match ? t.url.includes(match) : /youtube\.com\//.test(t.url)))
const ws = new WebSocket(page.webSocketDebuggerUrl)
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej })
let id = 0; const pending = new Map()
ws.onmessage = (m) => { const msg = JSON.parse(m.data); if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id) } }
const send = (method, params = {}) => new Promise(res => { const i = ++id; pending.set(i, res); ws.send(JSON.stringify({ id: i, method, params })) })
await send('Profiler.enable'); await send('Profiler.setSamplingInterval', { interval: 500 })
await send('Profiler.start')
await new Promise(r => setTimeout(r, Number(secs) * 1000))
const { profile } = (await send('Profiler.stop')).result
const dt = (profile.endTime - profile.startTime) / profile.samples.length / 1000 // ms per sample
const cnt = new Map(); for (const s of profile.samples) cnt.set(s, (cnt.get(s) || 0) + 1)
const byFn = new Map(), byUrl = new Map(); let total = 0
for (const n of profile.nodes) {
  const c = cnt.get(n.id) || 0; if (!c) continue
  const f = n.callFrame; const name = f.functionName || '(anon)'
  if (name === '(idle)' || name === '(program)' && false) continue
  const ms = c * dt; total += name === '(idle)' ? 0 : ms
  const k = `${name} ${f.url.split('/').slice(-1)[0]}:${f.lineNumber}`
  byFn.set(k, (byFn.get(k) || 0) + ms)
  const u = name.startsWith('(') ? name : (f.url.replace(/^https?:\/\/[^/]+/, '').split('?')[0] || '(inline)')
  byUrl.set(u, (byUrl.get(u) || 0) + ms)
}
const top = (m, n) => [...m].sort((a, b) => b[1] - a[1]).slice(0, n).map(([k, v]) => `${v.toFixed(1)}ms ${k}`)
console.log(`profile ${secs}s, non-idle ${total.toFixed(1)}ms`)
console.log('-- by url'); console.log(top(byUrl, 12).join('\n'))
console.log('-- by function'); console.log(top(byFn, 25).join('\n'))
ws.close(); process.exit(0)
