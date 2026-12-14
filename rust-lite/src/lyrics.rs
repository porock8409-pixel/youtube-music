//! 가사 검색 — 기존판 main.js의 fetchLyrics(LRCLIB 8단계 폴백) + Netease 폴백 + parseLRC를 그대로 옮김.
//! 결과 형식도 같다: { plain, synced: [{time, text}] | null, source }.
//! 네트워크는 백그라운드 스레드에서 부른다 (호출 쪽이 스레드를 만든다).

use regex_lite::Regex;
use serde_json::{Value, json};
use std::sync::OnceLock;
use std::time::Duration;

const UA: &str = "YouTubeMusic Desktop App/1.0";

fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            // Windows 인증서 저장소(SChannel)를 쓴다 — 사내 프록시 인증서도 OS 설정을 따른다
            .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
            .build()
            .into()
    })
}

fn get_json(url: &str, query: &[(&str, &str)], headers: &[(&str, &str)]) -> Option<Value> {
    let mut req = agent().get(url);
    for (k, v) in query {
        req = req.query(*k, *v);
    }
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let mut res = req.call().ok()?;
    let text = res.body_mut().read_to_string().ok()?;
    serde_json::from_str(&text).ok()
}

macro_rules! re {
    ($s:expr) => {{
        static R: OnceLock<Regex> = OnceLock::new();
        R.get_or_init(|| Regex::new($s).unwrap())
    }};
}

pub fn clean_track_title(title: &str) -> String {
    let s = re!(r"(?i)\s*[(\[].*?(?:MV|M/V|Official|Music Video|Lyrics?|Lyric|Live|Audio|HD|4K|Ver\.|Version|Remix|Remaster|from\s|Soundtrack|OST|Visualizer|Performance|Teaser|Preview|Short|Clip|Full|Extended).*?[)\]]").replace_all(title, "");
    let s = re!(r"(?i)\s*[-|]?\s*(?:Official|Music)\s*(?:Video|MV|M/V|Audio)").replace_all(&s, "");
    let s = re!(r"(?i)\s+(?:M/V|MV)$").replace_all(&s, "");
    let s = re!(r"(?i)\s*[(\[]?\s*(?:feat\.?|ft\.?|prod\.?|with)\s+[^)\]]*[)\]]?").replace_all(&s, "");
    let s = re!(r"^\s*[-–—|:]+\s*").replace_all(&s, "");
    let s = re!(r"\s*[-–—|:]+\s*$").replace_all(&s, "");
    s.trim().to_string()
}

pub fn clean_artist_name(artist: &str) -> String {
    let s = re!(r"(?i)^OFFICIAL[_\s-]+").replace_all(artist, "");
    let s = re!(r"(?i)\s*[-–]\s*Topic$").replace_all(&s, "");
    let s = re!(r"(?i)VEVO$").replace_all(&s, "");
    let s = re!(r"(?i)\s*Official$").replace_all(&s, "");
    let s = re!(r"(?i)\s*[(\[]Official[)\]]").replace_all(&s, "");
    let s = re!(r"_+").replace_all(&s, " ");
    s.trim().to_string()
}

fn strip_parens(s: &str) -> String {
    re!(r"\s*[(\[][^)\]]*[)\]]").replace_all(s, "").trim().to_string()
}

fn is_hangul(c: char) -> bool {
    ('\u{AC00}'..='\u{D7AF}').contains(&c) || ('\u{1100}'..='\u{11FF}').contains(&c)
}
fn has_korean(s: &str) -> bool {
    s.chars().any(is_hangul)
}
fn has_japanese(s: &str) -> bool {
    s.chars().any(|c| ('\u{3040}'..='\u{30FF}').contains(&c))
}

/// 단어 단위 포함 비율 (기존판 titleMatch)
fn title_match(a: &str, b: &str) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let norm = |s: &str| -> String {
        s.to_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || c.is_whitespace() || ('\u{AC00}'..='\u{D7AF}').contains(c))
            .collect::<String>()
            .trim()
            .to_string()
    };
    let (na, nb) = (norm(a), norm(b));
    if na == nb {
        return 1.0;
    }
    let words: Vec<&str> = nb.split_whitespace().filter(|w| w.chars().count() > 1).collect();
    if words.is_empty() {
        return 0.0;
    }
    words.iter().filter(|w| na.contains(*w)).count() as f64 / words.len() as f64
}

pub fn parse_lrc(text: &str) -> Option<Vec<Value>> {
    let r = re!(r"^\[(\d{2}):(\d{2})\.(\d{2,3})\]\s*(.*)$");
    let mut lines = Vec::new();
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r');
        if let Some(c) = r.captures(line) {
            let min: f64 = c[1].parse().unwrap_or(0.0);
            let sec: f64 = c[2].parse().unwrap_or(0.0);
            let ms: f64 = format!("{:0<3}", &c[3]).parse().unwrap_or(0.0);
            let t = c[4].trim();
            if !t.is_empty() {
                lines.push(json!({ "time": min * 60.0 + sec + ms / 1000.0, "text": t }));
            }
        }
    }
    if lines.is_empty() { None } else { Some(lines) }
}

fn lyrics_from_lrclib(r: &Value) -> Value {
    let plain = r["plainLyrics"].as_str().unwrap_or("");
    let synced = r["syncedLyrics"].as_str().and_then(parse_lrc);
    json!({ "plain": plain, "synced": synced, "source": "lrclib" })
}

fn lrclib_search(params: &[(&str, &str)], expected_track: Option<&str>, expected_artist: Option<&str>) -> Option<Value> {
    let Value::Array(mut results) = get_json("https://lrclib.net/api/search", params, &[("User-Agent", UA)])? else { return None };
    if results.is_empty() {
        return None;
    }
    let s = |r: &Value, k: &str| r[k].as_str().unwrap_or("").to_string();
    if let Some(et) = expected_track.filter(|t| !t.is_empty()) {
        let filtered: Vec<Value> = results.iter().filter(|r| title_match(&s(r, "trackName"), et) >= 0.5 || title_match(et, &s(r, "trackName")) >= 0.5).cloned().collect();
        if !filtered.is_empty() {
            results = filtered;
        } else if let Some(ea) = expected_artist.filter(|a| !a.is_empty()) {
            let loose: Vec<Value> = results.iter().filter(|r| title_match(&s(r, "artistName"), ea) >= 0.5 || title_match(ea, &s(r, "artistName")) >= 0.5).cloned().collect();
            if loose.is_empty() {
                return None;
            }
            results = loose;
        }
    }
    let text = |r: &Value| -> String {
        r["syncedLyrics"].as_str().filter(|x| !x.is_empty()).or(r["plainLyrics"].as_str()).unwrap_or("").to_string()
    };
    let has_synced = |r: &&Value| r["syncedLyrics"].as_str().is_some_and(|x| !x.is_empty());
    let synced: Vec<&Value> = results.iter().filter(has_synced).collect();
    // 우선순위: 한글싱크 > 한글일반 > 비일본어싱크 > 아무싱크 > 아무거나
    let best = synced.iter().find(|r| has_korean(&text(r))).copied()
        .or_else(|| results.iter().find(|r| has_korean(&text(r))))
        .or_else(|| synced.iter().find(|r| !has_japanese(&text(r))).copied())
        .or_else(|| synced.first().copied())
        .unwrap_or(&results[0]);
    Some(lyrics_from_lrclib(best))
}

/// "아티스트 - 제목" / "제목 - 아티스트" 두 가지 해석
fn extract_artist_from_title(title: &str) -> Option<[(String, String); 2]> {
    let sep = re!(r"\s+[-–—|]\s+");
    if !sep.is_match(title) {
        return None;
    }
    let parts: Vec<String> = sep.split(title).take(2).map(|s| s.trim().to_string()).collect();
    if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
        return None;
    }
    // (artist, track)
    Some([(parts[0].clone(), parts[1].clone()), (parts[1].clone(), parts[0].clone())])
}

fn korean_in_parens(title: &str) -> Option<String> {
    re!(r"[(\[]([\x{AC00}-\x{D7AF}\s]+)[)\]]").captures(title).map(|c| c[1].trim().to_string())
}

fn fetch_lrclib(title: &str, artist: &str) -> Option<Value> {
    let cleaned_artist = clean_artist_name(artist);
    let light = re!(r"\s*\[.*?\]").replace_all(title, "");
    let light = re!(r"\s*[-–—|:]+\s*$").replace_all(&light, "").trim().to_string();
    let title_parts = extract_artist_from_title(&light);
    let cleaned_title = clean_track_title(title);

    // 1단계: 제목에서 분리한 아티스트-제목
    if let Some(parts) = &title_parts {
        for (ta, tt) in parts {
            let ct = clean_track_title(tt);
            let ca = clean_artist_name(ta);
            if ct.chars().count() > 1 && !ca.is_empty() {
                if let Some(r) = lrclib_search(&[("track_name", &ct), ("artist_name", &ca)], Some(&ct), Some(&ca)) {
                    return Some(r);
                }
                let bare = strip_parens(&ca);
                if !bare.is_empty() && bare != ca {
                    if let Some(r) = lrclib_search(&[("track_name", &ct), ("artist_name", &bare)], Some(&ct), Some(&bare)) {
                        return Some(r);
                    }
                }
            }
        }
    }
    // 2단계: 정리한 제목 + 채널명
    if let Some(r) = lrclib_search(&[("track_name", &cleaned_title), ("artist_name", &cleaned_artist)], Some(&cleaned_title), Some(&cleaned_artist)) {
        return Some(r);
    }
    // 3단계: 제목만
    let expect = title_parts.as_ref().map(|p| p[0].1.clone()).unwrap_or_else(|| cleaned_title.clone());
    if let Some(r) = lrclib_search(&[("track_name", &cleaned_title)], Some(&expect), None) {
        return Some(r);
    }
    // 4단계: 괄호 내용 제거
    let bare_title = strip_parens(&cleaned_title);
    if bare_title != cleaned_title && bare_title.chars().count() > 1 {
        if let Some(r) = lrclib_search(&[("track_name", &bare_title), ("artist_name", &cleaned_artist)], Some(&bare_title), Some(&cleaned_artist)) {
            return Some(r);
        }
        if let Some(parts) = extract_artist_from_title(&bare_title) {
            for (ta, tt) in &parts {
                if tt.chars().count() > 1 && !ta.is_empty() {
                    if let Some(r) = lrclib_search(&[("track_name", tt), ("artist_name", ta)], Some(tt), Some(ta)) {
                        return Some(r);
                    }
                }
            }
        }
    }
    // 5단계: q 통합 검색
    let q = format!("{cleaned_title} {cleaned_artist}");
    if let Some(r) = lrclib_search(&[("q", &q)], Some(&expect), None) {
        return Some(r);
    }
    // 6단계: 원본 제목
    if cleaned_title != title {
        if let Some(r) = lrclib_search(&[("track_name", title)], Some(&expect), None) {
            return Some(r);
        }
    }
    // 7단계: 괄호 안 한글 제목
    if let Some(ko) = korean_in_parens(title) {
        if let Some(r) = lrclib_search(&[("track_name", &ko), ("artist_name", &cleaned_artist)], Some(&ko), Some(&cleaned_artist)) {
            return Some(r);
        }
        if let Some(parts) = extract_artist_from_title(&ko) {
            for (ta, tt) in &parts {
                if tt.chars().count() > 1 && !ta.is_empty() {
                    if let Some(r) = lrclib_search(&[("track_name", tt), ("artist_name", ta)], Some(tt), Some(ta)) {
                        return Some(r);
                    }
                }
            }
        }
    }
    // 7-2: 정리한 제목에서 하이픈 분리
    if title_parts.is_none() {
        if let Some(parts) = extract_artist_from_title(&cleaned_title) {
            for (ta, tt) in &parts {
                if tt.chars().count() > 1 && !ta.is_empty() {
                    if let Some(r) = lrclib_search(&[("track_name", tt), ("artist_name", ta)], Some(tt), Some(ta)) {
                        return Some(r);
                    }
                }
            }
        }
    }
    // 8단계: 아티스트 괄호 변형
    if let Some(c) = re!(r"[(\[](.*?)[)\]]").captures(artist) {
        let inner = c[1].trim().to_string();
        let outer = strip_parens(artist);
        for a in [inner, outer] {
            if !a.is_empty() {
                if let Some(r) = lrclib_search(&[("track_name", &cleaned_title), ("artist_name", &a)], Some(&cleaned_title), Some(&a)) {
                    return Some(r);
                }
            }
        }
    }
    None
}

const NETEASE_HEADERS: &[(&str, &str)] = &[("User-Agent", "Mozilla/5.0"), ("Referer", "https://music.163.com")];

fn netease_search(title: &str, artist: &str) -> Vec<u64> {
    let q = if artist.is_empty() { title.to_string() } else { format!("{artist} {title}") };
    let Some(v) = get_json("https://music.163.com/api/search/get/web", &[("s", &q), ("type", "1"), ("limit", "10")], NETEASE_HEADERS) else { return vec![] };
    v["result"]["songs"].as_array().map(|a| a.iter().filter_map(|s| s["id"].as_u64()).collect()).unwrap_or_default()
}

fn netease_lyrics(id: u64) -> Option<Value> {
    let v = get_json("https://music.163.com/api/song/lyric", &[("id", &id.to_string()), ("lv", "1"), ("kv", "1"), ("tv", "-1")], NETEASE_HEADERS)?;
    let lrc = v["lrc"]["lyric"].as_str().filter(|s| !s.is_empty())?;
    let chinese = lrc.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
    let plain = re!(r"\[\d{2}:\d{2}\.\d{2,3}\]").replace_all(lrc, "").trim().to_string();
    Some(json!({ "plain": plain, "synced": parse_lrc(lrc), "source": "netease", "isChineseOnly": chinese && !has_korean(lrc) }))
}

fn fetch_netease(title: &str, artist: &str) -> Option<Value> {
    let mut queries = vec![(title.to_string(), artist.to_string())];
    if let Some(ko) = korean_in_parens(title) {
        queries.push((ko, artist.to_string()));
    }
    let bare = strip_parens(artist);
    if !bare.is_empty() && bare != artist {
        queries.push((title.to_string(), bare));
    }
    for (t, a) in queries {
        for id in netease_search(&t, &a) {
            if let Some(l) = netease_lyrics(id) {
                if l["isChineseOnly"] != Value::Bool(true) {
                    return Some(l);
                }
            }
        }
    }
    None
}

/// 저장된 후보(lyrics-selection.json)로 가져오기 — 기존판 fetchLyricsById
pub fn fetch_by_id(source: &str, id: &Value) -> Option<Value> {
    match source {
        "lrclib" => {
            let id = id.as_u64().map(|n| n.to_string()).or_else(|| id.as_str().map(String::from))?;
            let r = get_json(&format!("https://lrclib.net/api/get/{id}"), &[], &[("User-Agent", UA)])?;
            Some(lyrics_from_lrclib(&r))
        }
        "netease" => netease_lyrics(id.as_u64().or_else(|| id.as_str()?.parse().ok())?),
        _ => None,
    }
}

/// 기존판 searchAndSendLyrics의 검색 부분: 저장된 선택 → LRCLIB → Netease
pub fn search(title: &str, artist: &str, saved: Option<(String, Value)>) -> Option<Value> {
    if let Some((src, id)) = saved {
        if let Some(l) = fetch_by_id(&src, &id) {
            return Some(l);
        }
    }
    fetch_lrclib(title, artist).or_else(|| fetch_netease(title, artist))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleans_titles_like_legacy() {
        assert_eq!(clean_track_title("IU - Love wins all (Official MV)"), "IU - Love wins all");
        assert_eq!(clean_track_title("NewJeans 'Ditto' Official MV"), "NewJeans 'Ditto'");
        assert_eq!(clean_track_title("Song Title (feat. Someone)"), "Song Title");
        assert_eq!(clean_artist_name("OFFICIAL_NELL"), "NELL");
        assert_eq!(clean_artist_name("Artist - Topic"), "Artist");
        assert_eq!(clean_artist_name("ArtistVEVO"), "Artist");
    }
    #[test]
    fn parses_lrc() {
        let l = parse_lrc("[00:01.50] 첫 줄\r\n[01:02.123]second\n[00:03.00]\nplain").unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0]["time"], 1.5);
        assert_eq!(l[1]["text"], "second");
        assert!((l[1]["time"].as_f64().unwrap() - 62.123).abs() < 1e-9);
    }
    #[test]
    fn splits_artist_title() {
        let p = extract_artist_from_title("IU - Love wins all").unwrap();
        assert_eq!(p[0], ("IU".to_string(), "Love wins all".to_string()));
        assert!(extract_artist_from_title("No separator").is_none());
        assert!(title_match("Love wins all", "love wins") >= 0.99);
    }
}

#[cfg(test)]
mod net_tests {
    /// 실제 네트워크 — `cargo test --release -- --ignored net_`
    #[test]
    #[ignore]
    fn net_lrclib_and_netease() {
        let r = super::get_json("https://lrclib.net/api/search", &[("track_name", "Love wins all"), ("artist_name", "IU")], &[("User-Agent", super::UA)]);
        eprintln!("lrclib: {}", r.as_ref().map(|v| v.to_string().chars().take(200).collect::<String>()).unwrap_or("NONE".into()));
        for (t, a) in [("IU 'Love wins all' MV", "이지금 [IU Official]"), ("NewJeans (뉴진스) 'Ditto' Official MV", "HYBE LABELS"), ("Rick Astley - Never Gonna Give You Up (Official Music Video)", "Rick Astley")] {
            let l = super::search(t, a, None);
            eprintln!("search {t}: {}", l.as_ref().map(|v| format!("{} synced={} {}", v["source"], v["synced"].is_array(), v["synced"][0]["text"])).unwrap_or("NONE".into()));
        }
        assert!(r.is_some());
    }
}
