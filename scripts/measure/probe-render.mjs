// 0.3.5 조사: 페이지가 지금 실제로 그려지는지(requestAnimationFrame·IntersectionObserver·video frame callback·타이머) 잰다.
//   node probe-render.mjs <port> [ms=3000] [stuck=0]
// stuck=1이면 재기 직전에 페이지에서 호스트로 'stuck'(3초 그리기 요청)을 보낸다 → 0.3.4의 render-3s 상태를 잰다.
const [port, ms = '3000', stuck = '0'] = process.argv.slice(2)
const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
const page = targets.find(t => t.type === 'page' && /youtube\.com\//.test(t.url))
const ws = new WebSocket(page.webSocketDebuggerUrl)
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej })
let id = 0; const pending = new Map()
ws.onmessage = (m) => { const msg = JSON.parse(m.data); if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id) } }
const send = (method, params = {}) => new Promise(res => { const i = ++id; pending.set(i, res); ws.send(JSON.stringify({ id: i, method, params })) })
const ev = async (e) => { const r = await send('Runtime.evaluate', { expression: e, returnByValue: true, awaitPromise: true }); return r.result?.result?.value ?? r.result?.exceptionDetails }
const EXPR = `new Promise(res => {
  ${stuck === '1' ? "try { window.ipc.postMessage(JSON.stringify({ t: 'stuck', why: 'probe' })) } catch (_) {}" : ''}
  const D = ${Number(ms)}; const t0 = performance.now(); let raf = 0, io = 0, vfc = 0, tmo = 0
  const loop = () => { raf++; if (performance.now() - t0 < D) requestAnimationFrame(loop) }; requestAnimationFrame(loop)
  const el = document.createElement('div'); el.style.cssText = 'position:fixed;left:0;top:0;width:10px;height:10px'; document.body.appendChild(el)
  const ob = new IntersectionObserver(() => { io++ }); ob.observe(el)
  const v = document.querySelector('#movie_player video') || document.querySelector('video')
  const vf = () => { vfc++; if (performance.now() - t0 < D) v.requestVideoFrameCallback(vf) }
  if (v && v.requestVideoFrameCallback) v.requestVideoFrameCallback(vf)
  const tl = () => { tmo++; if (performance.now() - t0 < D) setTimeout(tl, 100) }; setTimeout(tl, 100)
  const vt0 = v ? v.currentTime : 0
  setTimeout(() => { ob.disconnect(); el.remove()
    res({ ms: D, raf, io, vfc, timers100: tmo, vAdv: v ? +(v.currentTime - vt0).toFixed(2) : null, paused: v ? v.paused : null,
      realHidden: Object.getOwnPropertyDescriptor(Document.prototype, 'hidden').get.call(document),
      realVis: Object.getOwnPropertyDescriptor(Document.prototype, 'visibilityState').get.call(document),
      ad: !!document.querySelector('.ad-showing') }) }, D + 200)
})`
console.log(JSON.stringify(await ev(EXPR)))
ws.close(); process.exit(0)
