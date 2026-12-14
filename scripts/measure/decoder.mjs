// 진단: CDP Media 도메인으로 현재 영상 디코더 이름(kVideoDecoderName, kIsPlatformVideoDecoder)을 읽는다.
//   node decoder.mjs <port>
const [port] = process.argv.slice(2)
const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
const page = targets.find(t => t.type === 'page' && /youtube\.com\//.test(t.url))
const ws = new WebSocket(page.webSocketDebuggerUrl)
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej })
const props = {}
ws.onmessage = (m) => { const msg = JSON.parse(m.data); if (msg.method === 'Media.playerPropertiesChanged') for (const p of msg.params.properties) if (/Decoder|Codec/i.test(p.name)) props[p.name] = p.value }
ws.send(JSON.stringify({ id: 1, method: 'Media.enable' }))
await new Promise(r => setTimeout(r, 3000))
console.log(JSON.stringify(props)); ws.close(); process.exit(0)
