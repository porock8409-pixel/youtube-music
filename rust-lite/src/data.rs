//! 사용자 데이터: 경로, 기존 Electron 판 데이터 이관(복사), JSON 읽기/쓰기.
//!
//! - 시제품 데이터:   %LOCALAPPDATA%\YouTubeMusicLite\data\  (config.json, history.json, playlists.json, ...)
//! - WebView2 프로필: %LOCALAPPDATA%\YouTubeMusicLite\WebView2\  (쿠키·로그인. 기존판과 분리)
//! - 기존판 데이터:   %APPDATA%\youtube-music\  — 읽기만 한다. 첫 실행 때 시제품 폴더로 *복사*한다.
//!
//! 시험용 환경 변수: YTLITE_DATA_DIR(시제품 데이터 폴더), YTLITE_PROFILE_DIR(WebView2 폴더),
//! YTLITE_LEGACY_DIR(기존판 폴더 대신 읽을 복사본)

use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// 기존판(Electron)에서 이관하는 파일. 모두 같은 JSON 형식을 그대로 쓴다.
pub const LEGACY_FILES: &[&str] = &[
    "config.json",
    "history.json",
    "playlists.json",
    "queue.json",
    "lyrics-sync.json",
    "lyrics-selection.json",
];

fn env_dir(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn known(key: &str) -> PathBuf {
    env_dir(key).unwrap_or_else(|| PathBuf::from("."))
}

/// 시제품의 모든 데이터는 %LOCALAPPDATA%\YouTubeMusicLite\ 한 곳에 둔다 (폴더째 지우면 초기화)
pub fn app_root() -> PathBuf {
    known("LOCALAPPDATA").join("YouTubeMusicLite")
}

pub fn data_dir() -> PathBuf {
    env_dir("YTLITE_DATA_DIR").unwrap_or_else(|| app_root().join("data"))
}

pub fn profile_dir() -> PathBuf {
    env_dir("YTLITE_PROFILE_DIR")
        .unwrap_or_else(|| app_root().join("WebView2"))
}

pub fn legacy_dir() -> PathBuf {
    env_dir("YTLITE_LEGACY_DIR").unwrap_or_else(|| known("APPDATA").join("youtube-music"))
}

/// 첫 실행(시제품 config.json 없음)이면 기존판 JSON을 복사한다. 원본은 열어서 읽기만 한다.
/// 반환: 복사한 파일 이름 목록
pub fn migrate_legacy(dst: &Path, src: &Path) -> Vec<String> {
    let mut copied = Vec::new();
    if dst.join("config.json").exists() || !src.is_dir() {
        return copied;
    }
    let _ = fs::create_dir_all(dst);
    for name in LEGACY_FILES {
        let from = src.join(name);
        if let Ok(bytes) = fs::read(&from) {
            // 깨진 JSON은 옮기지 않는다
            if serde_json::from_slice::<Value>(&bytes).is_ok() && fs::write(dst.join(name), &bytes).is_ok() {
                copied.push(name.to_string());
            }
        }
    }
    // 아주 옛 버전: playlists.json 없이 queue.json(곡 배열)만 있으면 기존판과 같은 방식으로 변환
    if !dst.join("playlists.json").exists() {
        if let Some(Value::Array(q)) = read_json(&dst.join("queue.json")) {
            if !q.is_empty() {
                let id = format!("legacy-queue-{}", now_ms());
                let pl = json!({ "version": 1, "activePlaylistId": id, "playlists": [
                    { "id": id, "name": "내 재생목록", "songs": q }
                ]});
                write_json(&dst.join("playlists.json"), &pl);
            }
        }
    }
    copied
}

pub fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

pub fn write_json(path: &Path, v: &Value) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    // 임시 파일에 쓰고 바꿔치기 — 쓰는 도중 종료돼도 원래 파일이 남는다
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, serde_json::to_vec_pretty(v).unwrap_or_default()).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
}

/// 진단 로그용 현지 시각 "2026-12-15 12:34:56.789"
pub fn local_time() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
}

/// 진단 로그 한 줄 추가: data\diag.log, 256 KB 넘으면 diag.old.log로 돌림(파일 2개, 최대 약 512 KB)
pub fn diag_append(dir: &Path, line: &str) {
    let path = dir.join("diag.log");
    if fs::metadata(&path).map(|m| m.len() > 256 * 1024).unwrap_or(false) {
        let _ = fs::rename(&path, dir.join("diag.old.log"));
    }
    let open = || fs::OpenOptions::new().create(true).append(true).open(&path);
    // 첫 실행 직후엔 data 폴더가 아직 없을 수 있다
    if let Ok(mut f) = open().or_else(|_| fs::create_dir_all(dir).and_then(|_| open())) {
        use std::io::Write;
        let _ = writeln!(f, "{} {}", local_time(), line);
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone, Debug, Default)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub video_id: String,
    pub url: String,
}

impl Song {
    pub fn from_value(v: &Value) -> Option<Song> {
        let video_id = v.get("videoId")?.as_str()?.to_string();
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let url = match s("url") {
            u if u.is_empty() => format!("https://www.youtube.com/watch?v={video_id}"),
            u => u,
        };
        Some(Song { title: s("title"), artist: s("artist"), video_id, url })
    }
}

pub struct Playlist {
    pub id: String,
    pub name: String,
    pub songs: Vec<Song>,
}

/// 기존판과 같은 형식의 데이터 저장소
pub struct Store {
    dir: PathBuf,
    pub config: Value,
    pub history: Vec<Value>,
    /// playlists.json 전체 {version, activePlaylistId, playlists:[{id,name,createdAt,updatedAt,songs}]}
    pub pl: Value,
    /// 활성 재생목록에서 재생 중인 곡 위치 (-1 = 없음). 기존판 activePlaylistIndex
    pub pl_index: i64,
    /// 커스텀 큐 재생 중 (YouTube 자동재생 대신 우리 재생목록 순서). 기존판 playlistQueueActive — 저장하지 않음
    pub queue_active: bool,
    /// lyrics-sync.json {videoId: offsetSec}
    pub lyrics_sync: Value,
    /// lyrics-selection.json {videoId: {source,id}}
    pub lyrics_sel: Value,
}

fn iso_now() -> String {
    // 기존판은 new Date().toISOString(). 표시에는 안 쓰므로 UTC 초 단위로 충분
    let secs = now_ms() / 1000;
    let (days, rem) = (secs / 86400, secs % 86400);
    // 1970-01-01 기준 일수 → 날짜 (civil_from_days)
    let z = days as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let t = now_ms();
    let r = (t.wrapping_mul(6364136223846793005) ^ (std::process::id() as u64) << 17) .wrapping_add(n.wrapping_mul(1442695040888963407));
    format!("{:08x}-{:04x}-4{:03x}-a{:03x}-{:012x}", (t >> 8) as u32, (r >> 48) as u16, (r >> 36) & 0xfff, (r >> 24) & 0xfff, (r ^ n) & 0xffff_ffff_ffff)
}

fn song_value(s: &Value) -> Option<Value> {
    let vid = s.get("videoId")?.as_str().filter(|v| !v.is_empty())?;
    let title = s.get("title")?.as_str().filter(|v| !v.is_empty())?;
    let g = |k: &str| s.get(k).and_then(|x| x.as_str()).filter(|x| !x.is_empty());
    Some(json!({
        "videoId": vid, "title": title, "artist": g("artist").unwrap_or(""),
        "thumbnail": g("thumbnail").map(String::from).unwrap_or_else(|| format!("https://i.ytimg.com/vi/{vid}/mqdefault.jpg")),
        "url": g("url").map(String::from).unwrap_or_else(|| format!("https://www.youtube.com/watch?v={vid}")),
    }))
}

fn clip_name(name: &str, fallback: String) -> String {
    let n: String = name.trim().chars().take(50).collect();
    if n.is_empty() { fallback } else { n }
}

impl Store {
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn load(dir: PathBuf) -> Store {
        let config = read_json(&dir.join("config.json")).filter(|v| v.is_object()).unwrap_or_else(|| json!({}));
        let history = match read_json(&dir.join("history.json")) {
            Some(Value::Array(a)) => a,
            _ => vec![],
        };
        let pl = read_json(&dir.join("playlists.json"))
            .filter(|v| v.get("playlists").is_some_and(|p| p.is_array()))
            .unwrap_or_else(|| json!({ "version": 1, "activePlaylistId": null, "playlists": [] }));
        let lyrics_sync = read_json(&dir.join("lyrics-sync.json")).filter(|v| v.is_object()).unwrap_or_else(|| json!({}));
        let lyrics_sel = read_json(&dir.join("lyrics-selection.json")).filter(|v| v.is_object()).unwrap_or_else(|| json!({}));
        Store { dir, config, history, pl, pl_index: -1, queue_active: false, lyrics_sync, lyrics_sel }
    }

    // ─── 가사 싱크·선택 (기존판 lyrics-sync.json / lyrics-selection.json) ───
    pub fn sync_offset(&self, video_id: &str) -> f64 {
        self.lyrics_sync.get(video_id).and_then(|v| v.as_f64()).unwrap_or(0.0)
    }

    pub fn set_sync_offset(&mut self, video_id: &str, offset: f64) {
        let o = (offset * 10.0).round() / 10.0;
        if let Some(m) = self.lyrics_sync.as_object_mut() {
            if o == 0.0 { m.remove(video_id); } else { m.insert(video_id.to_string(), json!(o)); }
        }
        let _ = fs::write(self.dir.join("lyrics-sync.json"), self.lyrics_sync.to_string());
    }

    pub fn saved_lyrics_selection(&self, video_id: &str) -> Option<(String, Value)> {
        let s = self.lyrics_sel.get(video_id)?;
        Some((s.get("source")?.as_str()?.to_string(), s.get("id")?.clone()))
    }

    // ─── 재생목록 (기존판 playlists.json, 같은 규칙: 이름 50자, 곡 500개, 중복 videoId 무시) ───
    fn save_playlists(&self) {
        write_json(&self.dir.join("playlists.json"), &self.pl);
    }

    fn lists(&mut self) -> &mut Vec<Value> {
        if !self.pl["playlists"].is_array() {
            self.pl["playlists"] = json!([]);
        }
        self.pl["playlists"].as_array_mut().unwrap()
    }

    fn find(&mut self, id: &str) -> Option<&mut Value> {
        self.lists().iter_mut().find(|p| p["id"].as_str() == Some(id))
    }

    pub fn active_id(&self) -> Option<String> {
        self.pl["activePlaylistId"].as_str().map(String::from)
    }

    pub fn active_songs(&self) -> Vec<Value> {
        let Some(id) = self.active_id() else { return vec![] };
        self.pl["playlists"].as_array().and_then(|a| a.iter().find(|p| p["id"].as_str() == Some(&id)))
            .and_then(|p| p["songs"].as_array().cloned()).unwrap_or_default()
    }

    pub fn create_playlist(&mut self, name: &str) -> String {
        let n = self.lists().len();
        let id = new_id();
        let now = iso_now();
        let pl = json!({ "id": id, "name": clip_name(name, format!("새 재생목록 {}", n + 1)), "createdAt": now, "updatedAt": now, "songs": [] });
        self.lists().push(pl);
        if self.active_id().is_none() {
            self.pl["activePlaylistId"] = json!(id);
        }
        self.save_playlists();
        id
    }

    pub fn rename_playlist(&mut self, id: &str, name: &str) {
        if let Some(p) = self.find(id) {
            let old = p["name"].as_str().unwrap_or("").to_string();
            p["name"] = json!(clip_name(name, old));
            p["updatedAt"] = json!(iso_now());
            self.save_playlists();
        }
    }

    pub fn delete_playlist(&mut self, id: &str) {
        let lists = self.lists();
        let Some(i) = lists.iter().position(|p| p["id"].as_str() == Some(id)) else { return };
        lists.remove(i);
        let first = lists.first().and_then(|p| p["id"].as_str()).map(String::from);
        if self.active_id().as_deref() == Some(id) {
            self.pl["activePlaylistId"] = first.map(Value::from).unwrap_or(Value::Null);
            self.pl_index = -1;
            self.queue_active = false;
        }
        self.save_playlists();
    }

    pub fn duplicate_playlist(&mut self, id: &str, name: &str) {
        let Some(src) = self.find(id).cloned() else { return };
        let now = iso_now();
        let fallback = format!("{} (복사)", src["name"].as_str().unwrap_or(""));
        self.lists().push(json!({ "id": new_id(), "name": clip_name(name, fallback), "createdAt": now, "updatedAt": now, "songs": src["songs"].clone() }));
        self.save_playlists();
    }

    /// 곡 추가. 반환: 추가한 곡 수. 활성 재생목록에 추가하면 큐 재생을 켠다(기존판과 같음)
    pub fn add_songs(&mut self, id: &str, songs: &[Value]) -> usize {
        let Some(p) = self.find(id) else { return 0 };
        if !p["songs"].is_array() { p["songs"] = json!([]); }
        let list = p["songs"].as_array_mut().unwrap();
        let mut added = 0;
        for s in songs.iter().filter_map(song_value) {
            if list.len() >= 500 { break; }
            if list.iter().any(|x| x["videoId"] == s["videoId"]) { continue; }
            list.push(s);
            added += 1;
        }
        if added > 0 {
            p["updatedAt"] = json!(iso_now());
            self.save_playlists();
            if self.active_id().as_deref() == Some(id) {
                self.queue_active = true;
            }
        }
        added
    }

    pub fn remove_song(&mut self, id: &str, video_id: &str) {
        let active = self.active_id().as_deref() == Some(id);
        let Some(p) = self.find(id) else { return };
        let Some(list) = p["songs"].as_array_mut() else { return };
        let Some(i) = list.iter().position(|s| s["videoId"].as_str() == Some(video_id)) else { return };
        list.remove(i);
        let len = list.len() as i64;
        p["updatedAt"] = json!(iso_now());
        if active {
            let i = i as i64;
            if i < self.pl_index { self.pl_index -= 1 } else if i == self.pl_index { self.pl_index = self.pl_index.min(len - 1) }
            if len == 0 { self.queue_active = false; self.pl_index = -1; }
        }
        self.save_playlists();
    }

    pub fn reorder_song(&mut self, id: &str, from: i64, to: i64) {
        let active = self.active_id().as_deref() == Some(id);
        let Some(p) = self.find(id) else { return };
        let Some(list) = p["songs"].as_array_mut() else { return };
        let n = list.len() as i64;
        if from < 0 || from >= n || to < 0 || to >= n { return; }
        let s = list.remove(from as usize);
        list.insert(to as usize, s);
        p["updatedAt"] = json!(iso_now());
        if active && self.pl_index >= 0 {
            let ai = self.pl_index;
            if ai == from { self.pl_index = to } else if from < ai && to >= ai { self.pl_index -= 1 } else if from > ai && to <= ai { self.pl_index += 1 }
        }
        self.save_playlists();
    }

    pub fn clear_playlist(&mut self, id: &str) {
        let active = self.active_id().as_deref() == Some(id);
        let Some(p) = self.find(id) else { return };
        p["songs"] = json!([]);
        p["updatedAt"] = json!(iso_now());
        if active { self.pl_index = -1; self.queue_active = false; }
        self.save_playlists();
    }

    pub fn select_playlist(&mut self, id: &str) -> bool {
        if self.find(id).is_none() { return false; }
        self.pl["activePlaylistId"] = json!(id);
        self.pl_index = -1;
        self.save_playlists();
        true
    }

    /// 기존판 broadcastPlaylistUpdate 형식
    pub fn playlist_update(&self) -> Value {
        let lists = self.pl["playlists"].as_array().cloned().unwrap_or_default();
        let aid = self.active_id();
        let active = lists.iter().find(|p| p["id"].as_str() == aid.as_deref()).cloned();
        json!({
            "playlists": lists.iter().map(|p| json!({ "id": p["id"], "name": p["name"], "songCount": p["songs"].as_array().map(|a| a.len()).unwrap_or(0) })).collect::<Vec<_>>(),
            "activePlaylistId": aid,
            "activePlaylist": active,
            "currentIndex": self.pl_index,
            "active": self.queue_active,
        })
    }

    /// 현재 곡이 활성 재생목록에 있으면 위치를 따라간다. 바뀌면 true
    pub fn sync_queue_index(&mut self, video_id: &str) -> bool {
        if !self.queue_active { return false; }
        match self.active_songs().iter().position(|s| s["videoId"].as_str() == Some(video_id)) {
            Some(i) if i as i64 != self.pl_index => { self.pl_index = i as i64; true }
            _ => false,
        }
    }

    /// 내보내기 형식 (.ytpl.json, 기존판과 같음)
    pub fn export_playlist(&self, id: &str) -> Option<(String, Value)> {
        let p = self.pl["playlists"].as_array()?.iter().find(|p| p["id"].as_str() == Some(id))?;
        let songs: Vec<Value> = p["songs"].as_array().map(|a| a.iter().map(|s| json!({ "videoId": s["videoId"], "title": s["title"], "artist": s["artist"], "url": s["url"] })).collect()).unwrap_or_default();
        let name = p["name"].as_str().unwrap_or("playlist").to_string();
        Some((name.clone(), json!({ "format": "ytm-playlist", "version": 1, "exportedAt": iso_now(), "playlist": { "name": name, "songs": songs } })))
    }

    /// 가져오기. 형식이 맞으면 새 재생목록 id
    pub fn import_playlist(&mut self, data: &Value) -> Option<String> {
        if data["format"].as_str() != Some("ytm-playlist") { return None; }
        let imp = &data["playlist"];
        if !imp.is_object() { return None; }
        let songs: Vec<Value> = imp["songs"].as_array().map(|a| a.iter().filter_map(|s| {
            let mut s = s.clone();
            if let Some(v) = s["videoId"].as_str().map(String::from) { s["thumbnail"] = json!(format!("https://i.ytimg.com/vi/{v}/mqdefault.jpg")); }
            song_value(&s)
        }).collect()).unwrap_or_default();
        let now = iso_now();
        let id = new_id();
        let name = clip_name(imp["name"].as_str().unwrap_or(""), "가져온 재생목록".into());
        self.lists().push(json!({ "id": id, "name": name, "createdAt": now, "updatedAt": now, "songs": songs }));
        if self.active_id().is_none() { self.pl["activePlaylistId"] = json!(id); }
        self.save_playlists();
        Some(id)
    }

    pub fn save_config(&self) {
        write_json(&self.dir.join("config.json"), &self.config);
    }

    pub fn audio_only(&self) -> bool {
        self.config.get("audioOnlyMode").and_then(|v| v.as_bool()) != Some(false)
    }

    pub fn set_audio_only(&mut self, on: bool) {
        self.config["audioOnlyMode"] = json!(on);
        self.save_config();
    }

    /// 0.3.4: 광고 건너뛰기 버튼 자동 누르기 (기본 ON)
    pub fn auto_skip(&self) -> bool {
        self.config.get("autoSkipAdButton").and_then(|v| v.as_bool()) != Some(false)
    }

    pub fn set_auto_skip(&mut self, on: bool) {
        self.config["autoSkipAdButton"] = json!(on);
        self.save_config();
    }

    /// 즐겨찾기: 기존판은 config.json의 favorites 배열에 둔다 (매뉴얼의 favorites.json은 실제와 다름)
    pub fn favorites(&self) -> Vec<Song> {
        self.config.get("favorites").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(Song::from_value).collect())
            .unwrap_or_default()
    }

    pub fn is_favorite(&self, video_id: &str) -> bool {
        self.favorites().iter().any(|s| s.video_id == video_id)
    }

    pub fn toggle_favorite(&mut self, song: &Song, thumbnail: &str) {
        let mut favs: Vec<Value> = self.config.get("favorites").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        if favs.iter().any(|f| f.get("videoId").and_then(|x| x.as_str()) == Some(&song.video_id)) {
            favs.retain(|f| f.get("videoId").and_then(|x| x.as_str()) != Some(&song.video_id));
        } else {
            favs.insert(0, json!({
                "title": song.title, "artist": song.artist, "thumbnail": thumbnail,
                "videoId": song.video_id,
                "url": format!("https://www.youtube.com/watch?v={}", song.video_id),
                "addedAt": now_ms(),
            }));
        }
        self.config["favorites"] = Value::Array(favs);
        self.save_config();
    }

    pub fn history_songs(&self) -> Vec<Song> {
        self.history.iter().filter_map(Song::from_value).collect()
    }

    pub fn add_history(&mut self, song: &Song, thumbnail: &str) {
        if song.video_id.is_empty() || song.title.is_empty() {
            return;
        }
        self.history.retain(|h| h.get("videoId").and_then(|x| x.as_str()) != Some(&song.video_id));
        self.history.insert(0, json!({
            "title": song.title, "artist": song.artist, "thumbnail": thumbnail,
            "videoId": song.video_id,
            "url": format!("https://www.youtube.com/watch?v={}", song.video_id),
            "playedAt": now_ms(),
        }));
        self.history.truncate(50);
        write_json(&self.dir.join("history.json"), &Value::Array(self.history.clone()));
    }

    /// playlists.json (기존판 커스텀 큐/재생목록) 요약 — 트레이 메뉴용
    pub fn playlists(&self) -> Vec<Playlist> {
        let v = &self.pl;
        v.get("playlists").and_then(|p| p.as_array()).map(|arr| {
            arr.iter().filter_map(|p| Some(Playlist {
                id: p.get("id")?.as_str()?.to_string(),
                name: p.get("name").and_then(|x| x.as_str()).unwrap_or("재생목록").to_string(),
                songs: p.get("songs").and_then(|s| s.as_array())
                    .map(|a| a.iter().filter_map(Song::from_value).collect()).unwrap_or_default(),
            })).collect()
        }).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ytlite-test-{name}-{}", now_ms()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn migrates_copy_and_reads_favorites_and_playlists() {
        let src = tmp("src");
        let dst = tmp("dst").join("app");
        fs::write(src.join("config.json"), r#"{"favorites":[{"title":"A","artist":"B","videoId":"vid1","url":"https://www.youtube.com/watch?v=vid1"}],"audioOnlyMode":false}"#).unwrap();
        fs::write(src.join("playlists.json"), r#"{"version":1,"activePlaylistId":"p1","playlists":[{"id":"p1","name":"내 재생목록","songs":[{"videoId":"x1","title":"T1"},{"videoId":"x2","title":"T2"}]}]}"#).unwrap();
        fs::write(src.join("history.json"), "not json").unwrap();
        let before = fs::read(src.join("config.json")).unwrap();

        let copied = migrate_legacy(&dst, &src);
        assert_eq!(copied, vec!["config.json", "playlists.json"]);
        assert_eq!(fs::read(src.join("config.json")).unwrap(), before, "원본은 바뀌면 안 된다");

        let store = Store::load(dst.clone());
        assert!(!store.audio_only());
        assert_eq!(store.favorites()[0].video_id, "vid1");
        let pls = store.playlists();
        assert_eq!(pls.len(), 1);
        assert_eq!(pls[0].songs[1].url, "https://www.youtube.com/watch?v=x2");

        // 두 번째 실행은 다시 복사하지 않는다
        assert!(migrate_legacy(&dst, &src).is_empty());
    }

    #[test]
    fn playlist_crud_like_legacy() {
        let dir = tmp("pl");
        let mut st = Store::load(dir.clone());
        let a = st.create_playlist("  ");
        assert_eq!(st.active_id().as_deref(), Some(a.as_str()));
        assert_eq!(st.playlists()[0].name, "새 재생목록 1");
        let songs = vec![json!({"videoId":"v1","title":"T1"}), json!({"videoId":"v2","title":"T2"}), json!({"videoId":"v1","title":"dup"}), json!({"videoId":"v3"})];
        assert_eq!(st.add_songs(&a, &songs), 2);
        assert!(st.queue_active, "활성 재생목록에 추가하면 큐 재생 ON");
        assert_eq!(st.active_songs()[0]["thumbnail"], "https://i.ytimg.com/vi/v1/mqdefault.jpg");
        st.pl_index = 1;
        st.reorder_song(&a, 1, 0);
        assert_eq!(st.pl_index, 0);
        assert_eq!(st.active_songs()[0]["videoId"], "v2");
        st.remove_song(&a, "v2");
        assert_eq!(st.active_songs().len(), 1);
        let (_, exp) = st.export_playlist(&a).unwrap();
        let b = st.import_playlist(&exp).unwrap();
        assert_ne!(a, b);
        st.duplicate_playlist(&a, "");
        assert_eq!(st.playlists()[2].name, "새 재생목록 1 (복사)");
        st.delete_playlist(&a);
        assert_eq!(st.active_id().as_deref(), Some(b.as_str()));
        assert!(!st.queue_active);
        // 파일로 저장되고 다시 읽힌다
        let st2 = Store::load(dir);
        assert_eq!(st2.playlists().len(), 2);
        assert_eq!(st2.playlist_update()["activePlaylist"]["songs"][0]["videoId"], "v1");
        assert!(iso_now().ends_with('Z') && iso_now().len() == 24);
    }

    #[test]
    fn lyrics_sync_offsets() {
        let dir = tmp("ls");
        let mut st = Store::load(dir.clone());
        st.set_sync_offset("a", 0.5 + 0.5 + 0.04);
        assert_eq!(st.sync_offset("a"), 1.0);
        st.set_sync_offset("a", 0.0);
        assert_eq!(Store::load(dir).sync_offset("a"), 0.0);
    }

    #[test]
    fn converts_old_queue_json() {
        let src = tmp("q");
        let dst = tmp("qd").join("app");
        fs::write(src.join("config.json"), "{}").unwrap();
        fs::write(src.join("queue.json"), r#"[{"videoId":"q1","title":"Q"}]"#).unwrap();
        migrate_legacy(&dst, &src);
        let pls = Store::load(dst).playlists();
        assert_eq!(pls[0].songs[0].video_id, "q1");
    }
}
