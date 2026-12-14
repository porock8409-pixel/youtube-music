  // ─── 검색·라이브러리 서비스 (기존판 main.js의 InnerTube 검색/라이브러리 파싱 함수를 그대로 옮김) ───
  // 기존판은 Electron 메인 프로세스에서 net.fetch로 불렀다. 여기서는 로그인된 youtube.com 페이지 안에서 same-origin fetch로 부른다.
function collectByKey(node, key, out = []) {
  if (!node || typeof node !== 'object') return out
  if (Array.isArray(node)) {
    for (const item of node) collectByKey(item, key, out)
    return out
  }
  if (node[key]) out.push(node[key])
  for (const k of Object.keys(node)) collectByKey(node[k], key, out)
  return out
}

function runsText(node) {
  if (!node) return ''
  if (typeof node === 'string') return node
  if (node.simpleText) return node.simpleText
  if (Array.isArray(node.runs)) return node.runs.map(r => r.text || '').join('')
  return ''
}

function pickThumbnail(node) {
  const thumbs = collectByKey(node, 'thumbnails')
  for (const t of thumbs) {
    if (Array.isArray(t) && t.length > 0) {
      // 마지막 항목이 보통 가장 큼
      const url = t[t.length - 1].url
      if (url) return url
    }
  }
  return ''
}

// /feed/playlists 페이지 ytInitialData에서 사용자 플레이리스트 카드 추출
function parseLibraryPlaylistsHtml(data) {
  const items = []
  const seen = new Set()

  // 신 UI: lockupViewModel (contentType=PLAYLIST)
  for (const m of collectByKey(data, 'lockupViewModel')) {
    if (m.contentType && m.contentType !== 'LOCKUP_CONTENT_TYPE_PLAYLIST') continue
    const playlistId = m.contentId
    if (!playlistId || seen.has(playlistId)) continue
    const title =
      m.metadata?.lockupMetadataViewModel?.title?.content ||
      m.metadata?.lockupViewModelMetadata?.title?.content || ''
    if (!title) continue
    seen.add(playlistId)
    const subtitle =
      m.metadata?.lockupMetadataViewModel?.metadata?.contentMetadataViewModel
        ?.metadataRows?.[0]?.metadataParts?.[0]?.text?.content || ''
    items.push({
      browseId: playlistId,
      playlistId,
      title,
      subtitle,
      thumbnail: pickThumbnail(m.contentImage || m),
    })
  }

  if (items.length > 0) return items

  // 구 UI fallback: gridPlaylistRenderer / playlistRenderer
  const legacy = [
    ...collectByKey(data, 'gridPlaylistRenderer'),
    ...collectByKey(data, 'playlistRenderer'),
  ]
  for (const r of legacy) {
    const playlistId =
      r.playlistId ||
      r.navigationEndpoint?.browseEndpoint?.browseId?.replace(/^VL/, '')
    if (!playlistId || seen.has(playlistId)) continue
    const title = runsText(r.title)
    if (!title) continue
    seen.add(playlistId)
    const subtitle = r.videoCountShortText
      ? runsText(r.videoCountShortText)
      : r.shortBylineText
        ? runsText(r.shortBylineText)
        : ''
    items.push({
      browseId: playlistId,
      playlistId,
      title,
      subtitle,
      thumbnail: pickThumbnail(r.thumbnail || r.thumbnailRenderer || r),
    })
  }
  return items
}

// /playlist?list=PLxxx 페이지 ytInitialData에서 곡 목록 추출
function parsePlaylistSongsHtml(data) {
  const results = []
  const seen = new Set()

  // 구 UI: playlistVideoRenderer (안정적, 보편적)
  for (const v of collectByKey(data, 'playlistVideoRenderer')) {
    const videoId = v.videoId
    if (!videoId || seen.has(videoId)) continue
    const title = runsText(v.title)
    if (!title) continue
    seen.add(videoId)
    results.push({
      videoId,
      title,
      artist: runsText(v.shortBylineText),
      thumbnail: pickThumbnail(v.thumbnail) || `https://i.ytimg.com/vi/${videoId}/mqdefault.jpg`,
      url: `https://www.youtube.com/watch?v=${videoId}`,
    })
  }

  if (results.length > 0) return results

  // 신 UI fallback: playlistVideoViewModel
  for (const v of collectByKey(data, 'playlistVideoViewModel')) {
    const videoId =
      v.videoId ||
      v.onTap?.innertubeCommand?.watchEndpoint?.videoId ||
      collectByKey(v, 'watchEndpoint').map(w => w.videoId).find(Boolean)
    if (!videoId || seen.has(videoId)) continue
    const title =
      v.title?.content ||
      collectByKey(v.title, 'content').find(c => typeof c === 'string') || ''
    if (!title) continue
    seen.add(videoId)
    const artist =
      v.shortBylineText?.content ||
      v.metadata?.shortBylineText?.content || ''
    results.push({
      videoId,
      title,
      artist,
      thumbnail: pickThumbnail(v) || `https://i.ytimg.com/vi/${videoId}/mqdefault.jpg`,
      url: `https://www.youtube.com/watch?v=${videoId}`,
    })
  }
  return results
}
async function fetchPlaylistDetail(playlistId) {
  try {
    const body = JSON.stringify({
      context: {
        client: { clientName: 'WEB', clientVersion: '2.20240101.00.00', hl: 'ko', gl: 'KR' }
      },
      browseId: `VL${playlistId}`
    })

    const res = await fetch('/youtubei/v1/browse?prettyPrint=false', {
      method: 'POST',
      credentials: 'omit',
      headers: { 'Content-Type': 'application/json' },
      body
    })
    const json = await res.json()
    return parsePlaylistDetail(json, playlistId)
  } catch {
    return { title: '', videos: [] }
  }
}

function parsePlaylistDetail(json, playlistId) {
  const videos = []
  let playlistTitle = ''

  try {
    // 플레이리스트 제목
    playlistTitle = json?.metadata?.playlistMetadataRenderer?.title
      || json?.header?.playlistHeaderRenderer?.title?.simpleText || ''

    // 곡 목록
    const tabs = json?.contents?.twoColumnBrowseResultsRenderer?.tabs || []
    for (const tab of tabs) {
      const sectionContents = tab?.tabRenderer?.content?.sectionListRenderer?.contents || []
      for (const section of sectionContents) {
        const items = section?.itemSectionRenderer?.contents?.[0]?.playlistVideoListRenderer?.contents || []
        for (const item of items) {
          const v = item?.playlistVideoRenderer
          if (!v || !v.videoId) continue

          let title = ''
          if (v.title?.runs) title = v.title.runs.map(r => r.text).join('')
          else if (v.title?.simpleText) title = v.title.simpleText

          let artist = ''
          if (v.shortBylineText?.runs) artist = v.shortBylineText.runs.map(r => r.text).join('')

          let duration = ''
          if (v.lengthText?.simpleText) duration = v.lengthText.simpleText

          let thumbnail = ''
          const thumbs = v.thumbnail?.thumbnails
          if (thumbs?.length) thumbnail = thumbs[thumbs.length - 1].url

          videos.push({
            type: 'video',
            title,
            artist,
            duration,
            videoId: v.videoId,
            thumbnail,
            url: `https://www.youtube.com/watch?v=${v.videoId}&list=${playlistId}`
          })
        }
      }
    }
  } catch {}

  return { title: playlistTitle, videos }
}

async function searchYoutubeVideo(query) {
  try {
    const body = JSON.stringify({
      context: {
        client: { clientName: 'WEB', clientVersion: '2.20240101.00.00', hl: 'ko', gl: 'KR' }
      },
      query,
      params: 'EgWKAQIIAQ%3D%3D'  // 음악 필터
    })

    const res = await fetch('/youtubei/v1/search?prettyPrint=false', {
      method: 'POST',
      credentials: 'omit',
      headers: { 'Content-Type': 'application/json' },
      body
    })
    const json = await res.json()
    return parseInnerTubeResults(json)
  } catch {
    return []
  }
}

async function searchYoutubePlaylist(query) {
  try {
    const body = JSON.stringify({
      context: {
        client: { clientName: 'WEB', clientVersion: '2.20240101.00.00', hl: 'ko', gl: 'KR' }
      },
      query,
      params: 'EgIQAw=='  // 플레이리스트 필터
    })

    const res = await fetch('/youtubei/v1/search?prettyPrint=false', {
      method: 'POST',
      credentials: 'omit',
      headers: { 'Content-Type': 'application/json' },
      body
    })
    const json = await res.json()
    return parsePlaylistResults(json)
  } catch {
    return []
  }
}

function parsePlaylistResults(json) {
  const results = []
  try {
    const primary = json?.contents?.twoColumnSearchResultsRenderer?.primaryContents
    const sections = primary?.sectionListRenderer?.contents
      || json?.contents?.sectionListRenderer?.contents || []
    for (const section of sections) {
      const items = section?.itemSectionRenderer?.contents || []
      for (const item of items) {
        // 새 형식: lockupViewModel (2025~)
        const lvm = item?.lockupViewModel
        if (lvm) {
          const playlistId = lvm.contentId
          if (!playlistId) continue

          // 제목
          const title = lvm.metadata?.lockupMetadataViewModel?.title?.content || ''

          // 채널명 (metadataRows 첫 번째 행)
          let artist = ''
          const rows = lvm.metadata?.lockupMetadataViewModel?.metadata?.contentMetadataViewModel?.metadataRows
          if (rows?.[0]?.metadataParts?.[0]?.text?.content) {
            artist = rows[0].metadataParts[0].text.content
          }

          // 곡 수 (배지 텍스트에서 추출)
          let videoCount = ''
          const overlays = lvm.contentImage?.collectionThumbnailViewModel?.primaryThumbnail?.thumbnailViewModel?.overlays
          if (overlays) {
            for (const ov of overlays) {
              const badges = ov?.thumbnailOverlayBadgeViewModel?.thumbnailBadges
              if (badges?.[0]?.thumbnailBadgeViewModel?.text) {
                videoCount = badges[0].thumbnailBadgeViewModel.text
                // "동영상 54개" → "54" 추출
                const countMatch = videoCount.match(/(\d+)/)
                if (countMatch) videoCount = countMatch[1]
                break
              }
            }
          }

          // 썸네일
          let thumbnail = ''
          const sources = lvm.contentImage?.collectionThumbnailViewModel?.primaryThumbnail?.thumbnailViewModel?.image?.sources
          if (sources?.length) thumbnail = sources[sources.length - 1].url

          // 첫 영상 videoId: 썸네일 URL에서 추출
          let firstVideoId = ''
          if (thumbnail) {
            const vidMatch = thumbnail.match(/\/vi\/([^/]+)\//)
            if (vidMatch) firstVideoId = vidMatch[1]
          }
          // rendererContext에서도 시도
          if (!firstVideoId) {
            const watchEp = lvm.rendererContext?.commandContext?.onTap?.innertubeCommand?.watchEndpoint
            if (watchEp?.videoId) firstVideoId = watchEp.videoId
          }

          if (title) {
            results.push({
              type: 'playlist',
              title,
              artist,
              videoCount,
              thumbnail,
              playlistId,
              url: firstVideoId
                ? `https://www.youtube.com/watch?v=${firstVideoId}&list=${playlistId}`
                : `https://www.youtube.com/playlist?list=${playlistId}`
            })
          }
          if (results.length >= 15) break
          continue
        }

        // 구 형식: playlistRenderer (레거시 호환)
        const pl = item?.playlistRenderer
        if (!pl) continue

        const playlistId = pl.playlistId
        if (!playlistId) continue

        let title = ''
        if (pl.title?.simpleText) title = pl.title.simpleText
        else if (pl.title?.runs) title = pl.title.runs.map(r => r.text).join('')

        let artist = ''
        if (pl.shortBylineText?.runs) artist = pl.shortBylineText.runs.map(r => r.text).join('')
        else if (pl.longBylineText?.runs) artist = pl.longBylineText.runs.map(r => r.text).join('')

        let videoCount = ''
        if (pl.videoCount) videoCount = pl.videoCount
        else if (pl.videoCountText?.simpleText) videoCount = pl.videoCountText.simpleText

        let thumbnail = ''
        const thumbs = pl.thumbnails?.[0]?.thumbnails || pl.thumbnail?.thumbnails
        if (thumbs && thumbs.length) thumbnail = thumbs[thumbs.length - 1].url

        let firstVideoId = ''
        const nav = pl.navigationEndpoint?.watchEndpoint
        if (nav?.videoId) firstVideoId = nav.videoId

        if (title) {
          results.push({
            type: 'playlist',
            title,
            artist,
            videoCount,
            thumbnail,
            playlistId,
            url: firstVideoId
              ? `https://www.youtube.com/watch?v=${firstVideoId}&list=${playlistId}`
              : `https://www.youtube.com/playlist?list=${playlistId}`
          })
        }
        if (results.length >= 15) break
      }
      if (results.length >= 15) break
    }
  } catch {}
  return results
}

function searchYoutubeMusic(query) {
  // 음원 모드: 같은 WEB InnerTube API를 사용하되 "official audio"를 붙여서 검색
  const audioQuery = `${query} official audio`
  return searchYoutubeVideo(audioQuery)
}

function parseInnerTubeResults(json) {
  const results = []
  try {
    // WEB client: twoColumnSearchResultsRenderer → primaryContents → sectionListRenderer
    const primary = json?.contents?.twoColumnSearchResultsRenderer?.primaryContents
    const sections = primary?.sectionListRenderer?.contents
      || json?.contents?.sectionListRenderer?.contents || []
    for (const section of sections) {
      const items = section?.itemSectionRenderer?.contents || []
      for (const item of items) {
        const video = item?.videoRenderer || item?.compactVideoRenderer || item?.videoWithContextRenderer
        if (!video) continue

        const videoId = video.videoId || video.navigationEndpoint?.watchEndpoint?.videoId
        if (!videoId) continue

        // 제목 추출
        let title = ''
        const titleRuns = video.title?.runs || video.headline?.runs
        if (titleRuns) title = titleRuns.map(r => r.text).join('')
        else if (video.title?.text) title = video.title.text

        // 아티스트/채널명 추출
        let artist = ''
        if (video.ownerText?.runs) artist = video.ownerText.runs.map(r => r.text).join('')
        else if (video.shortBylineText?.runs) artist = video.shortBylineText.runs.map(r => r.text).join('')
        else if (video.longBylineText?.runs) artist = video.longBylineText.runs.map(r => r.text).join('')

        // 공식 채널 여부 판별
        const hasBadge = video.ownerBadges?.some(b =>
          b.metadataBadgeRenderer?.style === 'BADGE_STYLE_TYPE_VERIFIED_ARTIST' ||
          b.metadataBadgeRenderer?.style === 'BADGE_STYLE_TYPE_VERIFIED'
        ) || false
        const isOfficial = hasBadge ||
          /VEVO$/i.test(artist) ||
          /Official/i.test(artist) ||
          /- Topic$/i.test(artist) ||
          /official\s*(m\/v|mv|music\s*video|video|audio)/i.test(title)

        // 길이 추출
        let duration = ''
        if (video.lengthText?.simpleText) duration = video.lengthText.simpleText
        else if (video.lengthText?.runs) duration = video.lengthText.runs.map(r => r.text).join('')
        else if (video.lengthText?.text) duration = video.lengthText.text

        // 썸네일
        let thumbnail = ''
        const thumbs = video.thumbnail?.thumbnails
        if (thumbs && thumbs.length) thumbnail = thumbs[thumbs.length - 1].url

        // 조회수 추출 (정렬용)
        let viewCount = 0
        const viewText = video.viewCountText?.simpleText || video.viewCountText?.runs?.map(r => r.text).join('') || ''
        const viewMatch = viewText.replace(/,/g, '').match(/([\d.]+)\s*(억|만|천|[BMKbmk])?/)
        if (viewMatch) {
          viewCount = parseFloat(viewMatch[1])
          const unit = viewMatch[2]
          if (unit === '억' || unit === 'B' || unit === 'b') viewCount *= 100000000
          else if (unit === '만') viewCount *= 10000
          else if (unit === '천') viewCount *= 1000
          else if (unit === 'M' || unit === 'm') viewCount *= 1000000
          else if (unit === 'K' || unit === 'k') viewCount *= 1000
        }

        if (title) {
          results.push({
            title,
            artist,
            duration,
            videoId,
            thumbnail,
            url: `https://www.youtube.com/watch?v=${videoId}`,
            _isOfficial: isOfficial,
            _viewCount: viewCount
          })
        }
        if (results.length >= 20) break
      }
      if (results.length >= 20) break
    }
  } catch {}

  // 오디오 우선 정렬: audio > 일반 > MV
  const audioRe = /official\s*audio|audio|가사|lyrics/i
  const mvRe = /\b(m\/v|mv|music\s*video)\b|official\s*video/i
  function audioScore(item) {
    if (audioRe.test(item.title)) return 2   // audio → 최상위
    if (mvRe.test(item.title)) return 0      // MV → 최하위
    return 1                                  // 일반
  }
  results.sort((a, b) => {
    const as = audioScore(a), bs = audioScore(b)
    if (as !== bs) return bs - as
    if (a._isOfficial !== b._isOfficial) return b._isOfficial ? 1 : -1
    return b._viewCount - a._viewCount
  })

  // 내부 정렬 필드 제거 후 15개만 반환
  return results.slice(0, 15).map(({ _isOfficial, _viewCount, ...rest }) => rest)
}

// ─── 가사 후보 선택 ───────────────────────────────────────

  // 기존판 fetchYoutubePage: 로그인된 세션으로 페이지 HTML을 받아 ytInitialData 추출
  async function fetchYoutubePage(path) {
    try {
      const res = await fetch(path, { credentials: 'include', headers: { 'Accept': 'text/html' } })
      if (!res.ok) return { ok: false, error: 'HTTP ' + res.status }
      const html = await res.text()
      const m = html.match(/var ytInitialData = (\{[\s\S]*?\});<\/script>/)
      if (!m) return { ok: false, error: /\/accounts\/SetSID|signin/i.test(html) ? '로그인이 필요합니다' : 'ytInitialData not found' }
      return { ok: true, data: JSON.parse(m[1]) }
    } catch (e) { return { ok: false, error: String((e && e.message) || e) } }
  }
  async function fetchLibraryPlaylists() {
    const r = await fetchYoutubePage('/feed/playlists')
    if (!r.ok) return { ok: false, error: r.error }
    return { ok: true, items: parseLibraryPlaylistsHtml(r.data) }
  }
  async function fetchPlaylistSongs(playlistId) {
    if (!playlistId || typeof playlistId !== 'string') return { ok: false, error: 'invalid playlistId' }
    const r = await fetchYoutubePage('/playlist?list=' + encodeURIComponent(playlistId))
    if (!r.ok) return { ok: false, error: r.error }
    return { ok: true, songs: parsePlaylistSongsHtml(r.data) }
  }
  // 호스트 요청 {id, kind, args} → post({t:'svc', id, result})
  async function runService(req) {
    let result = null
    try {
      const a = req.args || []
      switch (req.kind) {
        case 'search': {
          const [query, mode] = a
          if (mode === 'audio') result = await searchYoutubeMusic(query)
          else if (mode === 'playlist') result = await searchYoutubePlaylist(query)
          else if (mode === 'playlist-detail') result = await fetchPlaylistDetail(query)
          else result = await searchYoutubeVideo(query)
          break
        }
        case 'library-playlists': result = await fetchLibraryPlaylists(); break
        case 'library-songs': result = await fetchPlaylistSongs(a[0]); break
      }
    } catch (e) { result = { ok: false, error: String((e && e.message) || e) } }
    post({ t: 'svc', id: req.id, result })
  }
