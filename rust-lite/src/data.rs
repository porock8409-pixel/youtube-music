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
}

impl Store {
    pub fn load(dir: PathBuf) -> Store {
        let config = read_json(&dir.join("config.json")).filter(|v| v.is_object()).unwrap_or_else(|| json!({}));
        let history = match read_json(&dir.join("history.json")) {
            Some(Value::Array(a)) => a,
            _ => vec![],
        };
        Store { dir, config, history }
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

    /// playlists.json (기존판 커스텀 큐/재생목록). 시제품은 읽기만 한다.
    pub fn playlists(&self) -> Vec<Playlist> {
        let Some(v) = read_json(&self.dir.join("playlists.json")) else { return vec![] };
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
