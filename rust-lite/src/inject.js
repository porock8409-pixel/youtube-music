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
  // 0.3.4: 광고 건너뛰기 버튼 자동 누르기(YouTube가 버튼을 보여 줄 때만, 사람처럼 0.5~1.5초 뒤). 트레이 메뉴로 끔
  let autoSkip = __AUTO_SKIP__
  // 0.3.4: 재생 의도 — 사용자가 멈추지 않았는데 플레이어가 멈춰 있으면(광고 전후 멈춤) 다시 재생한다. 아래 '멈춤 복구'
  let wantPlay = /[?&]autoplay=1/.test(location.href)
  let userInputAt = 0
  for (const ev of ['pointerdown', 'keydown']) window.addEventListener(ev, (e) => { if (e.isTrusted) userInputAt = Date.now() }, true)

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
      diag('song', { vid: videoId })
      post({ t: 'meta', title, artist, videoId, thumbnail: `https://i.ytimg.com/vi/${videoId}/mqdefault.jpg` })
    }
  }

  // ─── video 이벤트 ───
  let stuckTimer = null
  function attachVideoListeners() {
    // 0.3.4: 메인 플레이어의 video를 먼저 찾는다(시작 직후 다른 video가 먼저 잡혀 광고 중 timeupdate를 못 받은 일이 있었음)
    const v = document.querySelector('#movie_player video') || document.querySelector('video')
    if (!v || v.__ytl) return
    v.__ytl = true
    v.addEventListener('play', () => { wantPlay = true; post({ t: 'state', playing: true }) })
    v.addEventListener('pause', () => {
      // 페이지 안에서 사용자가 직접 멈춘 것(클릭·키 입력 1.5초 안)은 멈춤 의도로 본다
      if (Date.now() - userInputAt < 1500) { wantPlay = false; diag('user-pause', { vid: getVideoId() }) }
      post({ t: 'state', playing: false })
    })
    v.addEventListener('playing', () => { if (stall.since) diag('stall-end', { vid: getVideoId(), ms: Date.now() - stall.first, tries: stall.tries }); stall.since = 0; stall.tries = 0 })
    // 진단: 재생 끊김(멈춤·버퍼링·되감기)을 남긴다 (1분에 40줄까지)
    let dn = 0, dt0 = 0, lastT = 0
    const dlog = (ev) => {
      const now = Date.now(); if (now - dt0 > 60000) { dt0 = now; dn = 0 }
      if (++dn > 40) return
      diag(ev, { t: +v.currentTime.toFixed(1), dur: +(v.duration || 0).toFixed(1), vid: getVideoId() })
    }
    for (const ev of ['pause', 'playing', 'waiting', 'stalled', 'emptied', 'error']) v.addEventListener(ev, () => dlog(ev))
    v.addEventListener('seeking', () => { if (v.currentTime < lastT - 1) dlog('seek-back') })
    v.addEventListener('timeupdate', () => { lastT = v.currentTime; if (adOn) checkSkip() })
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
    // 0.3.5: 붙기 전에 이미 재생 중이면(시작 광고 등 — play 이벤트를 놓침) 재생 의도로 본다
    if (!v.paused) { wantPlay = true; post({ t: 'state', playing: true }) }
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
    watchPlayer()
    if (adOn) checkSkip()
    checkStall()
    syncRender(true)
  }


  // ─── 0.3.4: 광고·플레이어 상태 기록, 광고 건너뛰기 버튼, 멈춤 복구 ───
  // 광고는 그대로 재생한다: 광고 영상을 끝으로 보내거나(seek) 가리거나 요청을 막거나 재생 속도를 바꾸지 않는다.
  // 하는 일은 ① YouTube가 보여 준 '건너뛰기' 버튼을 누르는 것(켰을 때), ② 사용자가 멈추지 않았는데 멈춰 있으면 재생(playVideo)을 부르는 것뿐.
  // 모두 이벤트(플레이어 class 변경·상태 변경·timeupdate)와 기존 2초 점검(tick)에서만 돈다 — 새 주기 타이머 없음.
  let adOn = false, watchedPlayer = null, lastPs = null
  const isAd = (p) => !!p && (p.classList.contains('ad-showing') || p.classList.contains('ad-interrupting'))
  const psOf = (p) => (p && typeof p.getPlayerState === 'function' ? p.getPlayerState() : null)
  function watchPlayer() {
    const p = player()
    if (!p || watchedPlayer === p) return
    watchedPlayer = p
    // 광고 시작·끝: 플레이어 class('ad-showing')가 바뀔 때만 (MutationObserver, class 속성만)
    new MutationObserver(() => onAdChange(p)).observe(p, { attributes: true, attributeFilter: ['class'] })
    // 플레이어 상태 변경(-1 시작 전, 0 끝, 1 재생, 2 멈춤, 3 버퍼링, 5 대기) — YouTube 플레이어 API 이벤트
    try { p.addEventListener('onStateChange', (st) => onState(st)) } catch (_) {}
    onAdChange(p)
  }
  let stateLog = { t0: 0, n: 0 }
  function onState(st) {
    if (st === lastPs) return
    lastPs = st
    const now = Date.now(); if (now - stateLog.t0 > 60000) { stateLog = { t0: now, n: 0 } }
    if (++stateLog.n <= 30) diag('ps', { ps: st, ad: adOn, vid: getVideoId() })
    syncRender(false)
    if (st === 1 || st === 3) { if (stall.since && st === 1) diag('stall-end', { vid: getVideoId(), ms: now - stall.first, tries: stall.tries }); if (st === 1) { stall.since = 0; stall.tries = 0 } }
  }
  function onAdChange(p) {
    const ad = isAd(p)
    if (ad === adOn) return
    adOn = ad
    skip = { at: 0, clicks: 0, pending: false }
    diag(ad ? 'ad-start' : 'ad-end', { vid: getVideoId(), ps: psOf(p), skippable: ad ? !!skipButton() : undefined })
    syncRender(false)
    if (ad) checkSkip()
  }

  // 건너뛰기 버튼: YouTube 자신의 버튼이 화면에 보이고 누를 수 있을 때만, 광고마다 최대 2번
  let skip = { at: 0, clicks: 0, pending: false }
  const SKIP_SELECTORS = ['.ytp-skip-ad-button', '.ytp-ad-skip-button-modern', '.ytp-ad-skip-button', '.ytp-ad-skip-button-slot button']
  function skipButton() {
    for (const s of SKIP_SELECTORS) {
      const b = document.querySelector('#movie_player ' + s)
      if (!b || b.disabled || !b.getClientRects().length) continue
      const cs = getComputedStyle(b)
      if (cs.visibility === 'hidden' || cs.pointerEvents === 'none' || +cs.opacity === 0) continue
      return b
    }
    return null
  }
  function checkSkip() {
    if (!autoSkip || !adOn || skip.pending || skip.clicks >= 2) return
    const now = Date.now()
    if (now - skip.at < 500) return
    skip.at = now
    if (!skipButton()) return
    skip.pending = true
    const delay = 500 + Math.round(Math.random() * 1000)
    setTimeout(() => {
      skip.pending = false
      const b = adOn && autoSkip ? skipButton() : null
      if (!b) return
      skip.clicks++
      skip.at = Date.now() + 1500 // 누른 뒤 1.5초는 다시 보지 않음(광고가 바뀌면 skip 상태가 새로 시작)
      // 스크립트 click()은 YouTube가 받지 않는다(isTrusted 검사, 2026-12 확인) → 버튼 가운데 근처 좌표를 호스트에 보내
      // 호스트가 WebView2 DevTools 입력(Input.dispatchMouseEvent)으로 한 번 누른다(사용자 클릭과 같은 경로)
      const r = b.getBoundingClientRect()
      const x = Math.round(r.left + r.width * (0.35 + Math.random() * 0.3)), y = Math.round(r.top + r.height * (0.35 + Math.random() * 0.3))
      diag('skip-click', { vid: getVideoId(), delay, n: skip.clicks, x, y })
      post({ t: 'skipClick', x, y })
    }, delay)
  }

  // 멈춤 복구: 재생 의도가 있는데(사용자가 멈추지 않음) 4초 넘게 재생도 버퍼링도 아니면 playVideo().
  // 2번째부터는 숨긴 상태면 호스트가 3초간 화면 그리기를 켠다(숨긴 페이지에서 미뤄진 미디어 로드·그리기 콜백을 풀기 위해).
  // 한 번 멈춤에 3번까지, 10분에 8번까지 — 그 뒤로는 기록만 하고 손대지 않는다. 위치 이동(seek)은 하지 않는다.
  const stall = { first: 0, since: 0, key: '', tries: 0, last: 0, budget: [] }
  function checkStall() {
    const p = player()
    const vid = getVideoId()
    if (!p || !vid || typeof p.getPlayerState !== 'function') return
    const ps = p.getPlayerState()
    const v = document.querySelector('video')
    // 광고 중 플레이어 상태는 -1이라 video 요소(광고 영상)가 실제로 흐르는지도 본다
    const moving = ps === 1 || (v && !v.paused && !v.ended && v.readyState > 2)
    if (moving || !wantPlay) { stall.since = 0; stall.tries = 0; return }
    if (ps === 0 && customQueueActive) return // 커스텀 큐는 곡 끝을 호스트가 넘김(checkQueueEnd)
    const now = Date.now()
    // 상태가 바뀌는 중(곡 끝 → 광고 로드 → 광고 사이 공백 …)이면 기다림을 새로 센다 — 바뀌지 않고 머물러 있을 때만 손댄다
    const key = `${vid}|${ps}|${adOn}|${v ? v.readyState > 0 : ''}`
    if (stall.since && key !== stall.key) stall.since = now
    stall.key = key
    if (!stall.since) {
      stall.since = stall.first = now
      const dlg = document.querySelector('ytd-popup-container yt-confirm-dialog-renderer, ytd-popup-container tp-yt-paper-dialog')
      diag('stall-begin', { vid, ps, ad: adOn, paused: v ? v.paused : null, rs: v ? v.readyState : null, dialog: !!(dlg && dlg.getClientRects().length) })
      return
    }
    // 기다림: 곡 끝(0)은 YouTube 자동재생 카운트다운이 있으니 8초, 버퍼링(3)·미디어 없음(광고 사이 공백은 7초쯤 — 0.3.2 기록)은 10초,
    // 미디어가 있는데 멈춰 있으면 4초
    const wait = ps === 0 ? 8000 : (ps === 3 || !v || v.readyState === 0) ? 10000 : 4000
    if (now - stall.since < wait || now - stall.last < 4000) return
    stall.budget = stall.budget.filter(t => now - t < 600000)
    if (stall.tries >= 3 || stall.budget.length >= 8) {
      if (stall.tries !== 99) { diag('stall-giveup', { vid, ps, ad: adOn, tries: stall.tries }); stall.tries = 99 }
      return
    }
    stall.tries++; stall.last = now; stall.budget.push(now)
    let how = 'play'
    if (ps === 0) {
      // 곡이 끝났는데 다음으로 안 넘어감: 1번째 그리기 켬, 2번째부터 다음 영상(플레이어 API — 다음 버튼과 같음)
      if (stall.tries === 1) how = 'render'
      else { how = 'next'; try { p.nextVideo() } catch (_) {} }
    } else {
      try { p.playVideo() } catch (_) {}
      if (v && v.paused) v.play().catch(() => {})
      if (stall.tries >= 2) how = 'play+render'
    }
    if (how.includes('render')) post({ t: 'stuck', why: 'stall' })
    diag('stall-recover', { vid, ps, ad: adOn, try: stall.tries, how })
  }

  // 0.3.5 그리기 유지: 창을 숨기면 WebView가 그리기를 멈춰 requestAnimationFrame·IntersectionObserver·video 프레임 콜백이 안 돈다.
  // 로그인 계정 광고는 숨긴 동안 시작도, 끝난 뒤 본곡·다음 곡으로 넘어가기도 못 했고 창을 잠깐 열면 바로 흘렀다(주인 제보).
  // 그래서 광고 중이거나, 재생하려는데 본곡이 흐르지 않는 동안(곡 끝·광고 로드·광고 끝·곡 넘김)은 호스트에 그리기 유지를 요청한다
  // (호스트는 창은 숨긴 채 WebView만 그리게 함 — 사용자에게 안 보임). 본곡이 2번 연속 점검(약 2~4초)에서 흐르면 끈다.
  // 끄기는 2초 점검에서만, 켜기는 광고·플레이어 상태가 바뀌는 즉시. 사용자가 멈췄거나(wantPlay=false) 멈춤 복구를 포기했으면 켜지 않는다.
  let renderOn = null, renderOffSeen = 0, renderLastT = -1
  function syncRender(fromTick) {
    const p = player()
    const ps = psOf(p)
    const v = document.querySelector('#movie_player video') || document.querySelector('video')
    const t = v ? v.currentTime : -1
    const flowing = !adOn && ps === 1 && !!v && !v.paused && (!fromTick || t !== renderLastT)
    if (fromTick) renderLastT = t
    const want = wantPlay && stall.tries !== 99 && !flowing
    if (want) {
      renderOffSeen = 0
      if (renderOn !== true) { renderOn = true; post({ t: 'render', on: true, why: adOn ? 'ad' : `ps${ps}` }) }
      return
    }
    if (renderOn === false || !fromTick) return
    if (renderOn === null || ++renderOffSeen >= 2) { renderOn = false; post({ t: 'render', on: false, why: wantPlay ? 'playing' : 'paused' }) }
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
    // 0.3.8: 로그인 여부(YouTube 페이지 설정 ytcfg의 LOGGED_IN) — 호스트가 미니 모드로 시작했을 때 로그인 창이 필요한지 본다
    try { const c = window.ytcfg; post({ t: 'login', in: !!(c && c.get && c.get('LOGGED_IN')) }) } catch (_) {}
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
        case 'playPause': if (v) { wantPlay = v.paused; v.paused ? v.play() : v.pause() } break
        case 'play': wantPlay = true; if (v && v.paused) v.play().catch(() => {}); break
        case 'pause': wantPlay = false; if (v && !v.paused) v.pause(); break
        case 'autoSkip': autoSkip = !!arg; if (autoSkip) checkSkip(); break
        case 'next':
          wantPlay = true; renderOn = null // 호스트가 그리기를 켜 둠 → 다음 점검에서 다시 알림
          if (!clickFirst(['.ytp-next-button', 'button[aria-label="Next"]', 'button[aria-label="다음"]']) && v && v.duration) v.currentTime = v.duration
          break
        case 'prev':
          wantPlay = true; renderOn = null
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
          wantPlay = true
          [1500, 3000].forEach(ms => setTimeout(() => { const x = document.querySelector('video'); if (x && x.paused) x.play().catch(() => {}) }, ms))
          break
      }
    }
  }
})()
