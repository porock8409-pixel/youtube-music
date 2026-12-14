// 진단: 페이지 렌더러의 작업 시간 분해 (CDP Performance.getMetrics 차이, N초)
//   node perfmetrics.mjs <port> [seconds] [urlMatch]
const [port, secs = '30', match] = process.argv.slice(2)
const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
const page = targets.find(t => t.type === 'page' && (match ? t.url.includes(match) : /youtube\.com\//.test(t.url)))
const ws = new WebSocket(page.webSocketDebuggerUrl)
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej })
let id = 0; const pending = new Map()
ws.onmessage = (m) => { const msg = JSON.parse(m.data); if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id) } }
const send = (method, params = {}) => new Promise(res => { const i = ++id; pending.set(i, res); ws.send(JSON.stringify({ id: i, method, params })) })
await send('Performance.enable', { timeDomain: 'timeTicks' })
const get = async () => Object.fromEntries((await send('Performance.getMetrics')).result.metrics.map(m => [m.name, m.value]))
const a = await get()
await new Promise(r => setTimeout(r, Number(secs) * 1000))
const b = await get()
const keys = ['TaskDuration', 'ScriptDuration', 'LayoutDuration', 'RecalcStyleDuration', 'TaskOtherDuration', 'LayoutCount', 'RecalcStyleCount', 'Frames', 'DevToolsCommandDuration']
const out = {}
for (const k of keys) if (k in b) out[k] = +(b[k] - (a[k] || 0)).toFixed(3)
out.seconds = +secs
console.log(JSON.stringify(out))
ws.close(); process.exit(0)
