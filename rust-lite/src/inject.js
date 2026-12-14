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

  // ─── AV1 차단 (음악 전용 모드가 꺼져 있을 때, 또는 호스트가 __BLOCK_AV1__로 켤 때. document-start) ───
  if (!audioOnly || __BLOCK_AV1__) {
    const isAv1 = (t) => typeof t === 'string' && /av01/i.test(t)
    if (window.MediaSource && MediaSource.isTypeSupported) {
      const orig = MediaSource.isTypeSupported.bind(MediaSource)
      MediaSource.isTypeSupported = (t) => (isAv1(t) ? false : orig(t))
    }
    const canPlayType = HTMLMediaElement.prototype.canPlayType
    HTMLMediaElement.prototype.canPlayType = function (t) { return isAv1(t) ? '' : canPlayType.call(this, t) }
  }

  const player = () => document.getElementById('movie_player')
  const getVideoId = () => {
    const m = location.href.match(/[?&]v=([^&#]+)/)
    return m ? m[1] : ''
  }

  // ─── 음악 전용 모드: 최저 화질 고정 (곡마다 최대 3회) ───
  let qualityTries = { videoId: '', count: 0 }
  function applyVideoQuality() {
    if (!audioOnly) return
    if (document.querySelector('.ad-showing, .ad-interrupting')) return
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
    // 진단: 재생 끊김(멈춤·버퍼링·되감기)을 광고 여부와 함께 남긴다 (1분에 40줄까지)
    let dn = 0, dt0 = 0, lastT = 0
    const dlog = (ev) => {
      const now = Date.now(); if (now - dt0 > 60000) { dt0 = now; dn = 0 }
      if (++dn > 40) return
      const p = player()
      diag(ev, { t: +v.currentTime.toFixed(1), dur: +(v.duration || 0).toFixed(1), ad: !!(p && p.classList.contains('ad-showing')), vid: getVideoId() })
    }
    for (const ev of ['pause', 'playing', 'waiting', 'stalled', 'emptied', 'error']) v.addEventListener(ev, () => dlog(ev))
    v.addEventListener('seeking', () => { if (v.currentTime < lastT - 1) dlog('seek-back') })
    v.addEventListener('timeupdate', () => { lastT = v.currentTime })
    v.addEventListener('loadedmetadata', () => { applyVideoQuality(); sendProgress(v, true) })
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
      // 광고 영상이 끝난 것(끝으로 보낸 것 포함)은 곡 끝이 아니다 — 커스텀 큐가 다음 곡으로 넘어가지 않게
      const p = player()
      if (p && (p.classList.contains('ad-showing') || p.classList.contains('ad-interrupting'))) { diag('ended-during-ad', {}); return }
      if (customQueueActive) { post({ t: 'ended' }); return }
      // 숨긴 상태에서 다음 곡으로 못 넘어가는 경우 대비 — 3초 후에도 멈춰 있으면 호스트가 잠깐 그리게 한다
      const url = location.href
      clearTimeout(stuckTimer)
      stuckTimer = setTimeout(() => {
        if (!customQueueActive && location.href === url && v.paused) post({ t: 'stuck' })
      }, 3000)
    })
    if (!v.paused) post({ t: 'state', playing: true })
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

  // ─── 진단 로그 (광고 처리 기록 → 호스트가 data\diag.log에 남김) ───
  const diag = (ev, o) => post({ t: 'diag', line: `${ev} ${JSON.stringify(o || {})}` })

  // ─── 광고 자동 스킵 ───
  // 0.3.1: 페이지 전체가 아닌 메인 플레이어(#movie_player)의 광고 표시·video만 본다(다른 플레이어·미리보기의 .ad-showing에
  // 본곡이 끝으로 보내지는 일 방지). 끝으로 보내기는 광고 영상 하나(src+길이)마다 한 번만 하고, 본곡 src와 같거나(광고가 본곡에
  // 이어 붙은 스트림) 길이가 10분을 넘으면 하지 않는다. 1분에 3번 넘게 보내게 되면 5분 동안 멈추고 광고를 그대로 둔다(되감기와 줄다리기 방지).
  let lastAd = false
  let contentSrc = ''
  let adKey = '', adSeeked = false, adClicked = false
  let seekTimes = [], seekPauseUntil = 0
  function skipAds() {
    const p = player()
    const v = (p && p.querySelector('video')) || null
    const ad = !!(p && (p.classList.contains('ad-showing') || p.classList.contains('ad-interrupting')))
    if (ad !== lastAd) {
      lastAd = ad
      post({ t: 'ad', on: ad })
      diag(ad ? 'ad-start' : 'ad-end', v ? { t: +v.currentTime.toFixed(1), dur: +(v.duration || 0).toFixed(1), vid: getVideoId() } : {})
    }
    if (!ad) {
      if (v && v.src && v.duration && isFinite(v.duration)) contentSrc = v.src
      adKey = ''; adSeeked = false; adClicked = false
      return
    }
    if (!v) return
    const key = `${v.src}|${Math.round(v.duration || 0)}`
    if (key !== adKey) { adKey = key; adSeeked = false; adClicked = false }
    const btn = p.querySelector('.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-skip-ad button, [id^="skip-button"]')
    if (btn && btn.offsetParent !== null && !adClicked) { adClicked = true; btn.click(); diag('ad-click', {}); return }
    if (adSeeked || !v.src || !v.duration || !isFinite(v.duration)) return
    const now = Date.now()
    if (now < seekPauseUntil) return
    if (v.src === contentSrc || v.duration > 600) { adSeeked = true; diag('ad-noseek', { dur: +v.duration.toFixed(1), same: v.src === contentSrc }); return }
    seekTimes = seekTimes.filter(x => now - x < 60000)
    if (seekTimes.length >= 3) { seekPauseUntil = now + 300000; diag('ad-seek-paused', { n: seekTimes.length }); return }
    seekTimes.push(now)
    adSeeked = true
    diag('ad-seek', { t: +v.currentTime.toFixed(1), dur: +v.duration.toFixed(1) })
    v.currentTime = v.duration
  }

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
    if (!v || v.paused || document.querySelector('.ad-showing')) return
    const now = Date.now()
    if (now - lastPosSent < 10000) return
    lastPosSent = now
    post({ t: 'pos', videoId: getVideoId(), time: Math.floor(v.currentTime) })
  }

  function tick() {
    reportPosition()
    attachVideoListeners()
    extractMetadata()
    extractPlaylistInfo()
    skipAds()
    ensureAutoplay()
    applyVideoQuality()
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
    for (const k of ['pushState', 'replaceState']) {
      const o = history[k]
      history[k] = function (...a) { const r = o.apply(this, a); onLoc(); return r }
    }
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
