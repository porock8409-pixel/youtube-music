// 미니 플레이어·가사 팝업용 electronAPI 대체 — 기존판 preload-ui.js와 같은 이름·같은 인자.
// 기존판 renderer/mini-player.html, renderer/mini-lyrics-popup.html을 고치지 않고 그대로 띄우기 위한 다리.
// 페이지 → 호스트: window.ipc.postMessage(JSON {t:'ui', ch, a:[...], id?})
// 호스트 → 페이지: window.__ui.emit(ch, data) (이벤트), window.__ui.resolve(id, result) (invoke 응답)
(() => {
  if (window.top !== window || window.__ui) return
  const handlers = {}
  const pending = {}
  let seq = 0
  const send = (ch, ...a) => { try { window.ipc.postMessage(JSON.stringify({ t: 'ui', ch, a })) } catch (_) {} }
  const invoke = (ch, ...a) => new Promise((resolve) => {
    const id = ++seq
    pending[id] = resolve
    try { window.ipc.postMessage(JSON.stringify({ t: 'ui', ch, a, id })) } catch (_) { delete pending[id]; resolve(null) }
  })
  const on = (ch) => (cb) => { (handlers[ch] = handlers[ch] || []).push(cb) }
  window.__ui = {
    emit(ch, data) { for (const cb of handlers[ch] || []) { try { cb(data) } catch (e) { console.error(e) } } },
    resolve(id, r) { const f = pending[id]; delete pending[id]; if (f) f(r) },
  }
  window.electronAPI = {
    minimize: () => send('window:minimize'),
    maximize: () => {},
    close: () => send('window:close'),
    toggleMini: () => send('window:toggle-mini'),
    goBack: () => {}, goForward: () => {}, goHome: () => {},
    playPause: () => send('control:play-pause'),
    next: () => send('control:next'),
    prev: () => send('control:prev'),
    closeMini: () => send('mini:close'),
    hideMini: () => send('mini:hide'),
    hideMiniLyrics: () => send('mini:hide-lyrics'),
    toggleLyrics: () => send('lyrics:toggle-mini'),
    toggleMiniLyrics: () => send('lyrics:toggle-mini'),
    seekTo: (time) => send('control:seek', time),
    adjustSync: (delta) => send('lyrics:adjust-sync', delta),
    resetSync: () => send('lyrics:reset-sync'),
    adjustOpacity: (delta) => send('mini:opacity', delta),
    moveWindow: (dx, dy) => send('mini:move', dx, dy),
    toggleMute: () => send('control:mute-toggle'),
    setVolume: (vol) => send('control:volume', vol),
    toggleExpanded: () => send('mini:toggle-expanded'),
    navigateUrl: (url, meta) => send('navigate:url', url, meta || null),
    addFavorite: () => send('favorite:add'),
    toggleFavorite: () => send('favorite:toggle'),
    requestFavorites: () => send('favorite:get'),
    requestHistory: () => send('history:get'),
    requestMedia: () => send('popup:request-media'),
    openPopup: (tab) => send('popup:open', tab),
    snapCheck: () => send('mini:snap-check'),
    resizePopup: (h) => send('popup:resize', h),
    resizePopupEnd: () => send('popup:resize-end'),
    resetPosition: () => send('mini:reset-position'),
    getLyricsCandidates: () => Promise.resolve([]),
    selectLyricsCandidate: () => {},
    showMiniContextMenu: () => send('mini:context-menu'),
    searchYoutube: (query, mode) => invoke('search:youtube', query, mode || 'video'),
    addToQueue: (song) => send('queue:add', song),
    addBulkToQueue: (songs) => send('queue:add-bulk', songs),
    removeFromQueue: (videoId) => send('queue:remove', videoId),
    clearQueue: () => send('queue:clear'),
    playFromQueue: (index) => send('playlist:play', index),
    requestQueue: () => send('playlist:get'),
    toggleQueue: () => send('queue:toggle'),
    createPlaylist: (name) => send('playlist:create', { name }),
    renamePlaylist: (id, name) => send('playlist:rename', { id, name }),
    deletePlaylist: (id) => send('playlist:delete', { id }),
    duplicatePlaylist: (id, newName) => send('playlist:duplicate', { id, newName }),
    selectPlaylist: (id) => send('playlist:select', { id }),
    playFromPlaylist: (index) => send('playlist:play', index),
    addSongToPlaylist: (playlistId, song) => send('playlist:add-song', { playlistId, song }),
    addBulkToPlaylist: (playlistId, songs) => send('playlist:add-bulk', { playlistId, songs }),
    removeSongFromPlaylist: (playlistId, videoId) => send('playlist:remove-song', { playlistId, videoId }),
    reorderSong: (playlistId, fromIdx, toIdx) => send('playlist:reorder', { playlistId, fromIdx, toIdx }),
    clearPlaylist: (playlistId) => send('playlist:clear', { playlistId }),
    exportPlaylist: (id) => send('playlist:export', { id }),
    importPlaylist: () => send('playlist:import'),
    requestPlaylists: () => send('playlist:get'),
    getLibraryPlaylists: () => invoke('library:get-playlists'),
    getLibrarySongs: (browseId) => invoke('library:get-songs', browseId),
    importLibraryPlaylist: (browseId, name) => invoke('library:import', { browseId, name }),
    onMaximized: on('window:maximized'),
    // 0.3.3: 작업 표시줄 색(시스템 테마)·막대 자리(작업 표시줄에 겹침/바로 위)
    onTheme: on('mini:theme'),
    onDock: on('mini:dock'),
    onMediaUpdate: on('media:update'),
    onMediaProgress: on('media:progress'),
    onLyricsUpdate: on('lyrics:update'),
    onLyricsVisibility: on('lyrics:visibility'),
    onMiniLyricsVisibility: on('lyrics:mini-visibility'),
    onOpacityChanged: on('mini:opacity-changed'),
    onPlaylist: on('media:playlist'),
    onMarquee: on('mini:marquee'),
    onFadeout: on('mini:fadeout'),
    onFadein: on('mini:fadein'),
    onMarqueeSpeed: on('mini:marquee-speed'),
    onMiniMode: on('mini:mode'),
    onHistory: on('mini:history'),
    onMuteChanged: on('media:mute-changed'),
    onVolumeChanged: on('media:volume-changed'),
    onPopupTab: on('popup:tab'),
    // 0.3.8: 막대에 붙은 모양(side/radius/overlay)과 높이 끌기
    onPopupAttach: on('popup:attach'),
    onFavoriteState: on('favorite:state'),
    onFavoriteList: on('favorite:list'),
    onSyncOffset: on('lyrics:sync-offset'),
    onQueueUpdate: on('queue:update'),
    onPlaylistUpdate: on('playlist:update'),
  }
  // 문서가 준비되면 호스트에 알린다 (기존판 did-finish-load 때 보내던 초기 상태를 이때 보낸다)
  window.addEventListener('DOMContentLoaded', () => setTimeout(() => send('ui:ready'), 0))
})()
