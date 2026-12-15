// ytmusic-lite 주입 스크립트 — Electron 판 preload.js의 YouTube 페이지 로직을 WebView2 initialization script로 옮김.
// AddScriptToExecuteOnDocumentCreated로 최상위 프레임 문서가 만들어질 때마다(페이지 이동 포함) 메인 월드에서 실행된다.
// Electron 판과 달리 격리 월드가 없으므로 플레이어 API(#movie_player)를 직접 부른다.
// 호스트(Rust)와의 통신: 페이지 → 호스트 window.ipc.postMessage(JSON), 호스트 → 페이지 window.__ytl.cmd(name, arg)
(() => {
  if (window.top !== window || window.__ytl) return
  const post = (o) => { try { window.ipc.postMessage(JSON.stringify(o)) } catch (_) {} }

  // 호스트가 문자열 치환으로 채운다 (음악 전용 모드 기본 ON)
  let audioOnly = __AUDIO_ONLY__
  let customQueueActive = __CUSTOM_QUEUE__
  // 미니 플레이어·가사 팝업이 보일 때만 진행률을 보낸다 (호스트가 cmd('progress', bool)로 켬)
  let progressOn = false

  // 0.3.2: 페이지 API 덮어쓰기 최소화 — AV1 차단(MediaSource.isTypeSupported·canPlayType 덮어쓰기)과 광고 건너뛰기를 없앴다.
  // 남긴 페이지 조작은 document.hidden/visibilityState 위장 하나뿐(아래, 백그라운드 재생에 필요). docs/rust-port/11-no-adskip.md

  const player = () => document.getElementById('movie_player')
  const getVideoId = () => {
    const m = location.href.match(/[?&]v=([^&#]+)/)
    return m ? m[1] : ''
  }

  // ─── 음악 전용 모드: 최저 화질 고정 (곡마다 최대 3회) ───
  let qualityTries = { videoId: '', count: 0 }
  function applyVideoQuality() {
    if (!audioOnly) return
    const videoId = getVideoId()
    if (qualityTries.videoId !== videoId) qualityTries = { videoId, count: 0 }
    if (qualityTries.count >= 3) return
    const p = player()
    if (!p || typeof p.getAvailableQualityLevels !== 'function') return
    const lowest = p.getAvailableQualityLevels().filter(q => q !== 'auto').pop()
    if (!lowest || p.getPlaybackQuality() === lowest) return
    p.setPlaybackQualityRange(lowest, lowest)
    qualityTries.count++
  }

  // ─── 메타데이터 ───
  let last = { title: '', artist: '', videoId: '' }
  let autoplayChecked = false
  function extractMetadata() {
    const videoId = getVideoId()
    if (!videoId) return
    let title = '', artist = ''
    const p = player()
    const d = p && typeof p.getVideoData === 'function' ? p.getVideoData() : null
    if (d && d.video_id && d.video_id !== videoId) return // 곡 전환 중
    if (d && d.title) { title = d.title.trim(); artist = (d.author || '').trim() }
    else {
      title = document.querySelector('h1.ytd-watch-metadata yt-formatted-string, ytd-watch-metadata h1')?.textContent?.trim() || ''
      artist = document.querySelector('ytd-channel-name#channel-name yt-formatted-string a, #channel-name a')?.textContent?.trim() || ''
    }
    if (title && (title !== last.title || artist !== last.artist || videoId !== last.videoId)) {
      last = { title, artist, videoId }
      autoplayChecked = false
      post({ t: 'meta', title, artist, videoId, thumbnail: `https://i.ytimg.com/vi/${videoId}/mqdefault.jpg` })
    }
  }

  // ─── video 이벤트 ───
  let stuckTimer = null
  function attachVideoListeners() {
    const v = document.querySelector('video')
    if (!v || v.__ytl) return
    v.__ytl = true
    v.addEventListener('play', () => post({ t: 'state', playing: true }))
    v.addEventListener('pause', () => post({ t: 'state', playing: false }))
    // 진단: 재생 끊김(멈춤·버퍼링·되감기)을 남긴다 (1분에 40줄까지)
    let dn = 0, dt0 = 0, lastT = 0
    const dlog = (ev) => {
      const now = Date.now(); if (now - dt0 > 60000) { dt0 = now; dn = 0 }
      if (++dn > 40) return
      diag(ev, { t: +v.currentTime.toFixed(1), dur: +(v.duration || 0).toFixed(1), vid: getVideoId() })
    }
    for (const ev of ['pause', 'playing', 'waiting', 'stalled', 'emptied', 'error']) v.addEventListener(ev, () => dlog(ev))
    v.addEventListener('seeking', () => { if (v.currentTime < lastT - 1) dlog('seek-back') })
    v.addEventListener('timeupdate', () => { lastT = v.currentTime })
    // 새 미디어(광고 영상 → 본곡 등)마다 화질 고정 시도 횟수를 새로 센다
    v.addEventListener('loadedmetadata', () => { qualityTries = { videoId: '', count: 0 }; applyVideoQuality(); sendProgress(v, true) })
    v.addEventListener('volumechange', () => emitVolume(v))
    let lastProg = 0
    v.addEventListener('timeupdate', () => {
      if (!progressOn) return
      const now = Date.now()
      if (now - lastProg < 500) return
      lastProg = now
      sendProgress(v)
    })
    emitVolume(v)
    v.addEventListener('ended', () => {
      if (customQueueActive) { setTimeout(checkQueueEnd, 1500); return }
      // 숨긴 상태에서 다음 곡으로 못 넘어가는 경우 대비 — 3초 후에도 멈춰 있으면 호스트가 잠깐 그리게 한다
      const url = location.href
      clearTimeout(stuckTimer)
      stuckTimer = setTimeout(() => {
        if (!customQueueActive && location.href === url && v.paused) post({ t: 'stuck' })
      }, 3000)
    })
    if (!v.paused) post({ t: 'state', playing: true })
  }

  // ─── 커스텀 큐: 곡 끝 판정 ───
  // 곡 사이에 끼는 영상(광고 등)이 끝나도 video의 ended가 날 수 있고, 곡 끝에 붙는 영상이 있으면 본곡의 ended가 안 날 수도 있다.
  // 그래서 video 이벤트 대신 플레이어 상태로 본다: 플레이어가 '끝남'(0)이면 그 곡(videoId)마다 한 번 다음 곡으로 넘긴다.
  // video ended 1.5초 뒤와 2초 주기 점검(tick)에서 부른다.
  let queueEndSent = ''
  function checkQueueEnd() {
    if (!customQueueActive) return
    const p = player()
    const vid = getVideoId()
    if (!p || typeof p.getPlayerState !== 'function' || !vid) return
    if (p.getPlayerState() !== 0) { queueEndSent = ''; return }
    if (queueEndSent === vid) return
    queueEndSent = vid
    diag('queue-end', { vid })
    post({ t: 'ended' })
  }

  // ─── 볼륨·무음, 진행률 (기존판 media:volume-changed / media:mute-changed / media:progress) ───
  let lastVol = null, lastMuted = null
  function emitVolume(v) {
    const muted = v.muted || v.volume === 0
    const volume = Math.round(v.volume * 100)
    if (muted !== lastMuted || volume !== lastVol) {
      lastMuted = muted; lastVol = volume
      post({ t: 'vol', volume, muted })
    }
  }
  function sendProgress(v, force) {
    if (!progressOn && !force) return
    if (!v || !v.duration || isNaN(v.duration)) return
    post({ t: 'prog', currentTime: v.currentTime, duration: v.duration, percent: (v.currentTime / v.duration) * 100 })
  }

  // ─── YouTube 재생목록 위치 (기존판 extractPlaylistInfo → media:playlist) ───
  let lastPl = ''
  function extractPlaylistInfo() {
    const url = location.href
    if (!url.includes('list=')) {
      if (lastPl !== '') { lastPl = ''; post({ t: 'plinfo', info: null }) }
      return
    }
    let current = 0, total = 0
    for (const sel of ['#publisher-container .index-message', 'ytd-playlist-panel-renderer .index-message', '#playlist .index-message-wrapper', 'yt-formatted-string.index-message']) {
      const el = document.querySelector(sel)
      const m = el && el.textContent.trim().match(/(\d+)\s*[\/of]\s*(\d+)/)
      if (m) { current = parseInt(m[1]); total = parseInt(m[2]); break }
    }
    if (!current) { const im = url.match(/[?&]index=(\d+)/); if (im) current = parseInt(im[1]) }
    const lm = url.match(/[?&]list=([^&]+)/)
    const info = { current, total, playlistId: lm ? lm[1] : '' }
    const k = JSON.stringify(info)
    if (k !== lastPl) { lastPl = k; post({ t: 'plinfo', info }) }
  }

  // ─── 진단 로그 (재생 멈춤·버퍼링 기록 → 호스트가 data\diag.log에 남김) ───
  const diag = (ev, o) => post({ t: 'diag', line: `${ev} ${JSON.stringify(o || {})}` })

  // ─── YouTube 자동재생 토글 (커스텀 큐면 OFF, 아니면 ON) ───
  let autonavOffClicked = false
  function ensureAutoplay() {
    const b = document.querySelector('.ytp-autonav-toggle-button')
    if (!b) return
    const on = b.getAttribute('aria-checked') === 'true'
    if (customQueueActive) {
      if (on && !autonavOffClicked) { b.click(); autonavOffClicked = true }
      return
    }
    if (autoplayChecked) return
    if (!on) b.click()
    autoplayChecked = true
  }

  // 재생 복원용 위치 (10초마다, 재생 중일 때만)
  let lastPosSent = 0
  function reportPosition() {
    const v = document.querySelector('video')
    if (!v || v.paused) return
    const now = Date.now()
    if (now - lastPosSent < 10000) return
    lastPosSent = now
    // 플레이어 API의 현재 위치(본곡 기준)를 우선 쓴다
    const p = player()
    const t = p && typeof p.getCurrentTime === 'function' ? p.getCurrentTime() : v.currentTime
    post({ t: 'pos', videoId: getVideoId(), time: Math.floor(t || 0) })
  }

  function tick() {
    reportPosition()
    attachVideoListeners()
    extractMetadata()
    extractPlaylistInfo()
    ensureAutoplay()
    applyVideoQuality()
    checkQueueEnd()
  }

  // Visibility 위장: Electron 판과 같이 load 이후에만 (document-start에서 하면 숨긴 상태로 다음 곡에 못 넘어감 — 기존판 실측)
  function spoofVisible() {
    try {
      Object.defineProperty(document, 'hidden', { get: () => false, configurable: true })
      Object.defineProperty(document, 'visibilityState', { get: () => 'visible', configurable: true })
    } catch (_) {}
  }
  window.addEventListener('load', spoofVisible)

  function start() {
    setInterval(tick, 2000)
    const onLoc = () => { autoplayChecked = false; setTimeout(tick, 300) }
    // 0.3.2: history.pushState/replaceState 덮어쓰기 대신 YouTube가 내는 이동 완료 이벤트를 듣는다(페이지 API를 건드리지 않음)
    document.addEventListener('yt-navigate-finish', onLoc)
    window.addEventListener('popstate', onLoc)
    tick()
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', () => setTimeout(start, 2000))
  else setTimeout(start, 2000)

/*__SERVICES__*/

  // ─── 호스트 → 페이지 명령 ───
  const clickFirst = (sels) => {
    for (const s of sels) { const b = document.querySelector(s); if (b && b.offsetParent !== null) { b.click(); return true } }
    return false
  }
  window.__ytl = {
    cmd(name, arg) {
      const v = document.querySelector('video')
      switch (name) {
        case 'playPause': if (v) v.paused ? v.play() : v.pause(); break
        case 'play': if (v && v.paused) v.play().catch(() => {}); break
        case 'pause': if (v && !v.paused) v.pause(); break
        case 'next':
          if (!clickFirst(['.ytp-next-button', 'button[aria-label="Next"]', 'button[aria-label="다음"]']) && v && v.duration) v.currentTime = v.duration
          break
        case 'prev':
          if (!clickFirst(['.ytp-prev-button', 'button[aria-label="Previous"]', 'button[aria-label="이전"]']) && v) v.currentTime = 0
          break
        case 'volume': if (v) { v.volume = arg / 100; if (arg > 0) v.muted = false } break
        case 'muteToggle': if (v) v.muted = !v.muted; break
        case 'audioOnly':
          audioOnly = !!arg; qualityTries = { videoId: '', count: 0 }
          if (audioOnly) applyVideoQuality()
          else { const p = player(); if (p && p.setPlaybackQualityRange) p.setPlaybackQualityRange('auto', 'auto') }
          break
        case 'customQueue':
          if (!!arg !== customQueueActive) autonavOffClicked = false
          customQueueActive = !!arg
          break
        case 'progress':
          progressOn = !!arg
          if (progressOn && v) sendProgress(v, true)
          break
        case 'seek': if (v) v.currentTime = Number(arg) || 0; break
        case 'svc': runService(arg); break
        case 'forcePlay':
          [1500, 3000].forEach(ms => setTimeout(() => { const x = document.querySelector('video'); if (x && x.paused) x.play().catch(() => {}) }, ms))
          break
      }
    }
  }
})()
