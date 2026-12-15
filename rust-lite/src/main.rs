//! YouTube Music Lite — Electron 판(v3.7.0)의 Windows 경량 시제품. tao(창) + wry(WebView2) + tray-icon.
//!
//! 범위: 로그인 유지(별도 WebView2 프로필), 재생, 최소화·트레이 상태 백그라운드 재생, 트레이 메뉴,
//! 기존판 데이터(즐겨찾기·최근 재생·재생목록) 복사 이관, 음악 전용 모드·커스텀 큐 재생(광고 건너뛰기는 0.3.2에서 제거 — 광고는 그대로 재생),
//! 미니 플레이어·가사 팝업(6탭: 가사/재생목록/즐겨찾기/히스토리/검색/라이브러리) — 기존판 HTML 그대로(ui.rs).
//! 나머지는 docs/rust-port/ 우선순위 표 참고.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod data;
mod lyrics;
mod overlay;
mod smtc;
mod thumbbar;
mod ui;

use data::{Song, Store};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Duration;
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::platform::windows::WindowBuilderExtWindows as _;
use tao::window::{Icon as WindowIcon, Window, WindowBuilder};
use tray_icon::menu::{CheckMenuItem, ContextMenu, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use ui::{Kind, UiWin};
use wry::{MemoryUsageLevel, PageLoadEvent, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

const TITLE: &str = "YouTube Music Lite";
const HOME_URL: &str = "https://www.youtube.com";
const ICON_PNG: &[u8] = include_bytes!("../assets/png/app-256.png");
const INJECT_JS: &str = include_str!("inject.js");
const SERVICES_JS: &str = include_str!("services.js");

enum UserEvent {
    Ipc(String),
    UiIpc(Kind, String),
    Tray(TrayIconEvent),
    Menu(MenuEvent),
    PageLoaded,
    Later(Later),
    Media(smtc::MediaButton),
    /// 작업 표시줄 미리보기 버튼 (thumbbar::PREV|PLAY|NEXT)
    Thumb(u32),
    Lyrics(String, Option<Value>),
}

#[derive(Clone, Copy)]
enum Later {
    Unstick,
    /// 그리기 유지가 이 번호로 시작된 채 10분 넘으면 끈다 (render_hold_seq)
    RenderCap(u64),
    HideAfterStart,
    HideMini,
    ClosePopup,
    /// 막대 창이 우리 모르게 없어진 뒤(작업 표시줄 안에 있을 때 explorer 재시작) 다시 만들기
    RecreateMini,
    /// 0.3.8: 미니 모드로 시작한 뒤 페이지가 로그인 여부를 알려 오지 않으면(네트워크 오류 등) 창을 띄운다
    LoginTimeout,
}

#[derive(Clone, Debug)]
enum Action {
    PlayPause,
    Next,
    Prev,
    ToggleFavorite,
    Open(String),
    PlayPlaylist(String),
    StopQueue,
    AudioOnly,
    AutoSkip,
    OpenDiagFolder,
    ShowWindow,
    Quit,
    // 미니 플레이어·가사
    ToggleMini,
    AutoShowMini,
    MiniExpanded,
    MiniCorner(&'static str),
    MiniDock,
    MiniOpacity(f64),
    Marquee,
    StartMini,
    OpenPopup,
    CopyLink,
    CopyTitle,
    CloseMini,
}

/// 검색·라이브러리 요청을 YouTube 페이지에 맡기고 기다리는 중인 것
enum Pending {
    Reply(Kind, u64),
    Import(Kind, u64, String),
}

struct App {
    window: Window,
    webview: WebView,
    ctx: WebContext,
    browser_args: String,
    tray: TrayIcon,
    store: Store,
    proxy: EventLoopProxy<UserEvent>,
    actions: HashMap<MenuId, Action>,
    /// 미니 플레이어 우클릭 메뉴 (트레이 메뉴를 다시 만들어도 남게 따로 둔다)
    ctx_actions: HashMap<MenuId, Action>,
    current: Song,
    thumbnail: String,
    playing: bool,
    muted: bool,
    volume: i64,
    yt_playlist: Value,
    hidden: bool,
    minimized: bool,
    force_play_on_load: bool,
    start_in_tray: bool,
    /// 0.3.8: 창 없이(막대 + 트레이만) 시작했고 페이지의 로그인 여부 보고를 기다리는 중
    login_wait: bool,
    low_memory_when_hidden: bool,
    /// 0.3.5: 창을 숨긴 채 페이지 그리기를 켜 둔 이유 — 페이지가 광고·곡 넘김 중이라고 알린 때(render_hold, 시작 시각)와
    /// 0.2.x부터 있는 3초 그리기(burst_until). 둘 중 하나라도 있으면 숨긴 창에서도 컨트롤러 IsVisible=true
    render_hold: Option<std::time::Instant>,
    render_hold_seq: u64,
    burst_until: std::time::Instant,
    /// 숨긴 창에서 지금 IsVisible=true로 그리는 중인가
    rendering_hidden: bool,
    /// 시험용 YTLITE_NO_RENDER_HOLD: 숨긴 상태 그리기(유지·3초)를 모두 끔 — 0.3.4 이전 멈춤을 재현해 보기 위함
    no_render: bool,
    smtc: Option<smtc::Smtc>,
    /// 재생 복원용 마지막 위치 (videoId, 초)
    last_pos: (String, f64),
    last_pos_saved: std::time::Instant,
    // 미니 플레이어·가사 팝업
    mini: Option<UiWin>,
    /// 미니 플레이어 막대가 지금 작업 표시줄에 겹쳐 있는가
    mini_overlay: bool,
    popup: Option<UiWin>,
    popup_tab: String,
    lyrics: Option<Value>,
    lyrics_vid: String,
    lyrics_loading: String,
    svc_seq: u64,
    pending: HashMap<u64, Pending>,
}

/// 앱 아이콘(0.3.7부터 YouTube Music 로고)을 exe 리소스(번호 1, assets/app.ico)에서 크기에 맞게 읽는다. small = 창 제목·트레이(16 DIP), big = 작업 표시줄 단추(32 DIP).
/// 시스템 배율(125%면 20·40 px)에 맞는 항목을 Windows가 고르므로 흐리지 않다. 리소스가 없으면 None → PNG(256)로
pub(crate) fn icon_px(big: bool) -> u32 {
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() }.max(96);
    ((if big { 32 } else { 16 }) * dpi + 48) / 96
}

pub(crate) fn window_icon(big: bool) -> Option<WindowIcon> {
    use tao::platform::windows::IconExtWindows;
    let n = icon_px(big);
    WindowIcon::from_resource(1, Some(tao::dpi::PhysicalSize::new(n, n))).ok().or_else(|| {
        let (rgba, w, h) = load_icon();
        WindowIcon::from_rgba(rgba, w, h).ok()
    })
}

pub(crate) fn load_icon() -> (Vec<u8>, u32, u32) {
    let img = image::load_from_memory(ICON_PNG).expect("icon").into_rgba8();
    let (w, h) = img.dimensions();
    (img.into_raw(), w, h)
}

/// 같은 프로필 폴더를 쓰는 WebView는 브라우저 인자가 같아야 한 환경(브라우저·GPU 프로세스)을 공유한다
pub(crate) fn common_webview<'a>(b: WebViewBuilder<'a>, browser_args: &str) -> WebViewBuilder<'a> {
    b.with_additional_browser_args(browser_args)
        .with_autoplay(true)
        .with_devtools(cfg!(debug_assertions))
        .with_new_window_req_handler(|_url, _features| wry::NewWindowResponse::Deny)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() > max { s.chars().take(max - 1).collect::<String>() + "…" } else { s.to_string() }
}

fn later(p: &EventLoopProxy<UserEvent>, ms: u64, l: Later) {
    let p = p.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        let _ = p.send_event(UserEvent::Later(l));
    });
}

impl App {
    fn eval(&self, js: &str) {
        let _ = self.webview.evaluate_script(js);
    }

    /// 진단 로그 한 줄 (현지 시각, 숨김 여부, 미니 표시 여부를 앞에 붙임)
    fn diag(&self, line: &str) {
        let flags = format!("hidden={} mini={}", u8::from(self.hidden || self.minimized), u8::from(self.mini.is_some()));
        data::diag_append(self.store.dir(), &format!("{flags} {}", truncate(line, 400)));
    }

    /// 페이지 좌표(CSS px)에 왼쪽 클릭 한 번 — WebView2 DevTools 프로토콜 Input.dispatchMouseEvent(브라우저 입력 경로, isTrusted=true)
    fn trusted_click(&self, x: f64, y: f64) {
        use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
        use windows::core::HSTRING;
        let wv = self.webview.webview();
        let method = HSTRING::from("Input.dispatchMouseEvent");
        for (ty, buttons) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 0)] {
            let params = HSTRING::from(format!(r#"{{"type":"{ty}","x":{x},"y":{y},"button":"{}","buttons":{buttons},"clickCount":{}}}"#, if ty == "mouseMoved" { "none" } else { "left" }, if ty == "mouseMoved" { 0 } else { 1 }));
            let h = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|r, _| {
                if let Err(e) = r {
                    eprintln!("[ytlite] 클릭 실패: {e}");
                }
                Ok(())
            }));
            unsafe {
                let _ = wv.CallDevToolsProtocolMethod(&method, &params, &h);
            }
        }
    }

    fn cmd(&self, name: &str, arg: Value) {
        self.eval(&format!("window.__ytl && window.__ytl.cmd({}, {})", Value::from(name), arg));
    }

    // ─── 설정 (config.json miniPlayer.* — 기존판과 같은 키. autoShow만 새 키) ───
    fn mini_cfg(&self, key: &str) -> &Value {
        &self.store.config["miniPlayer"][key]
    }
    fn set_mini_cfg(&mut self, key: &str, v: Value) {
        if !self.store.config["miniPlayer"].is_object() {
            self.store.config["miniPlayer"] = json!({});
        }
        self.store.config["miniPlayer"][key] = v;
        self.store.save_config();
    }
    fn auto_show_mini(&self) -> bool {
        self.mini_cfg("autoShow").as_bool() != Some(false)
    }
    /// 0.3.8: 시작할 때 미니 모드(창 없이 막대 + 트레이) — `miniPlayer.startMini`, 기본 켬
    fn start_mini_on(&self) -> bool {
        self.mini_cfg("startMini").as_bool() != Some(false)
    }
    /// 0.3.3: 기본은 얇은 막대(slim). 기존판 `mode` 키(기존판에서 복사돼 와 대개 "expanded")는 보지 않고
    /// 새 키 `liteMode`("slim" | "expanded")에 마지막 선택을 기억한다
    fn mini_expanded(&self) -> bool {
        self.mini_cfg("liteMode").as_str() == Some("expanded")
    }
    fn mini_opacity(&self) -> f64 {
        self.mini_cfg("opacity").as_f64().unwrap_or(1.0)
    }
    fn mini_corner(&self) -> String {
        self.mini_cfg("position").as_str().unwrap_or("bottom-left").to_string()
    }

    fn emit_ui(&self, ch: &str, data: &Value) {
        for w in [&self.mini, &self.popup].into_iter().flatten() {
            w.emit(ch, data);
        }
    }

    fn media(&self) -> Value {
        json!({
            "title": self.current.title, "artist": self.current.artist, "thumbnail": self.thumbnail,
            "videoId": self.current.video_id, "isPlaying": self.playing, "isMuted": self.muted,
        })
    }

    fn send_media(&self) {
        self.emit_ui("media:update", &self.media());
    }

    fn send_favorite_state(&self) {
        let fav = !self.current.video_id.is_empty() && self.store.is_favorite(&self.current.video_id);
        self.emit_ui("favorite:state", &json!(fav));
    }

    fn broadcast_playlists(&self) {
        let d = self.store.playlist_update();
        self.emit_ui("playlist:update", &d);
        self.emit_ui("queue:update", &json!({ "queue": d["activePlaylist"]["songs"].as_array().cloned().unwrap_or_default(), "index": d["currentIndex"], "active": d["active"] }));
    }

    /// 미니 플레이어나 가사 팝업이 보일 때만 페이지가 진행률(0.5초)을 보낸다
    fn update_progress_flag(&self) {
        self.cmd("progress", Value::Bool(self.mini.is_some() || self.popup.is_some()));
    }

    // ─── 메인 창 ───
    fn save_position(&mut self) {
        if !self.last_pos.0.is_empty() {
            self.store.config["lastPosition"] = json!({ "videoId": self.last_pos.0, "time": self.last_pos.1 });
            self.store.save_config();
        }
    }

    /// 창을 숨기고 WebView를 백그라운드로 보낸다 (렌더링 중단, 오디오는 계속).
    /// 기존판처럼 곡이 있으면 미니 플레이어를 띄운다(설정 '최소화하면 미니 플레이어'가 켜져 있을 때)
    fn hide_to_tray(&mut self, target: &EventLoopWindowTarget<UserEvent>) {
        self.save_position();
        self.window.set_visible(false);
        let _ = self.webview.set_visible(false);
        if self.low_memory_when_hidden {
            let _ = self.webview.set_memory_usage_level(MemoryUsageLevel::Low);
        }
        self.hidden = true;
        self.rendering_hidden = false;
        self.diag("host hide");
        self.sync_render();
        if self.auto_show_mini() && !self.current.title.is_empty() {
            self.show_mini(target);
        }
    }

    /// 0.3.8: 창을 한 번도 띄우지 않고 미니 모드로 시작 — 숨긴 상태(hide_to_tray와 같은 상태값) + 막대.
    /// 한 번도 보인 적 없는 페이지는 Chromium이 미디어 로드·그리기를 미루므로(0.3.5 navigate와 같은 이유) 호스트가 먼저 그리기를 켜 두고,
    /// 페이지가 첫 점검에서 on/off를 보내면 넘겨받는다. 로그인하지 않은 페이지면(`t:"login"`) 창을 띄운다
    fn start_hidden_mini(&mut self, target: &EventLoopWindowTarget<UserEvent>) {
        let _ = self.webview.set_visible(false);
        if self.low_memory_when_hidden {
            let _ = self.webview.set_memory_usage_level(MemoryUsageLevel::Low);
        }
        self.hidden = true;
        self.rendering_hidden = false;
        self.login_wait = true;
        self.diag("host start-mini (hidden)");
        self.set_render_hold(true, "start");
        self.show_mini(target);
        self.rebuild_menu();
        later(&self.proxy, 30_000, Later::LoginTimeout);
    }

    /// 숨긴 창의 WebView 그리기를 켜고 끈다(컨트롤러 IsVisible). 창(HWND)은 숨긴 채 그대로라 사용자에게는 아무것도 안 보인다.
    /// 켜는 때: 페이지의 그리기 유지 요청(광고·곡 넘김 중) 또는 3초 그리기. 창이 보이는 동안은 손대지 않는다
    fn sync_render(&mut self) {
        if !(self.hidden || self.minimized) {
            return;
        }
        let on = !self.no_render && (self.render_hold.is_some() || std::time::Instant::now() < self.burst_until);
        if on != self.rendering_hidden {
            self.rendering_hidden = on;
            unsafe {
                let _ = self.webview.controller().SetIsVisible(on);
            }
        }
    }

    fn set_render_hold(&mut self, on: bool, why: &str) {
        if on && self.render_hold.is_none() {
            self.render_hold = Some(std::time::Instant::now());
            self.render_hold_seq += 1;
            later(&self.proxy, 600_000, Later::RenderCap(self.render_hold_seq));
            self.diag(&format!("host render-hold on why={why}"));
        } else if !on {
            if let Some(t0) = self.render_hold.take() {
                self.diag(&format!("host render-hold off why={why} ms={}", t0.elapsed().as_millis()));
            }
        }
        self.sync_render();
    }

    fn show_window(&mut self) {
        let _ = self.webview.set_memory_usage_level(MemoryUsageLevel::Normal);
        self.window.set_visible(true);
        self.window.set_minimized(false);
        let _ = self.webview.set_visible(true);
        self.window.set_focus();
        self.hidden = false;
        self.minimized = false;
        self.rendering_hidden = false;
        self.diag("host show");
        // 기존판: 메인 창을 다시 열면 미니 플레이어를 숨긴다
        if self.auto_show_mini() && self.mini.is_some() {
            self.close_mini(false);
        }
    }

    fn navigate(&mut self, url: &str) {
        let mut u = url.to_string();
        if self.store.queue_active {
            // 커스텀 큐 재생 중엔 YouTube 재생목록 자동재생을 막는다 (기존판 navigateToUrl과 같음)
            u = strip_param(&strip_param(&u, "list"), "index");
        }
        u.push_str(if u.contains('?') { "&autoplay=1" } else { "?autoplay=1" });
        self.force_play_on_load = true;
        // 0.3.5: 숨긴 채 새 페이지를 열면(커스텀 큐 다음 곡 등) 한 번도 보인 적 없는 페이지라 Chromium이 미디어 로드·그리기를 미룬다
        // → 새 페이지가 스스로 그리기 유지를 넘겨받을 때까지(첫 점검에서 on/off를 보냄) 호스트가 먼저 그리기를 켠다
        self.set_render_hold(true, "nav");
        let _ = self.webview.load_url(&u);
    }

    /// 화면 갱신을 먼저 하고(기존판 navigate:url의 meta 처리) 이동
    fn play_song(&mut self, song: &Value, target: Option<&EventLoopWindowTarget<UserEvent>>) {
        let s = |k: &str| song[k].as_str().unwrap_or("").to_string();
        let url = s("url");
        if url.is_empty() {
            return;
        }
        if !s("title").is_empty() {
            let vid = match s("videoId") {
                v if v.is_empty() => url.split("v=").nth(1).unwrap_or("").split('&').next().unwrap_or("").to_string(),
                v => v,
            };
            self.current = Song { title: s("title"), artist: s("artist"), video_id: vid, url: url.clone() };
            self.thumbnail = s("thumbnail");
            self.playing = true;
            self.store.add_history(&self.current, &self.thumbnail);
            self.send_media();
            self.send_favorite_state();
            self.fetch_lyrics_if_needed();
            self.rebuild_menu();
        }
        let _ = target;
        self.navigate(&url);
    }

    fn set_queue_active(&mut self, on: bool) {
        self.store.queue_active = on;
        self.cmd("customQueue", Value::Bool(on));
    }

    fn play_from_playlist(&mut self, index: i64) {
        let songs = self.store.active_songs();
        if index < 0 || index as usize >= songs.len() {
            return;
        }
        self.store.pl_index = index;
        if !self.store.queue_active {
            self.set_queue_active(true);
        }
        self.play_song(&songs[index as usize], None);
        self.broadcast_playlists();
    }

    fn queue_step(&mut self, d: i64) -> bool {
        let n = self.store.active_songs().len() as i64;
        if !self.store.queue_active || n == 0 {
            return false;
        }
        let i = self.store.pl_index + d;
        self.play_from_playlist(if i >= n { 0 } else if i < 0 { n - 1 } else { i });
        true
    }

    /// 기존판 playPrevFromHistory: 큐가 아니면 최근 재생의 바로 전 곡
    fn prev_from_history(&mut self) {
        let hs = &self.store.history;
        if !self.current.video_id.is_empty() && hs.len() > 1 {
            let idx = hs.iter().position(|h| h["videoId"].as_str() == Some(&self.current.video_id));
            let prev = match idx {
                Some(i) => hs.get(i + 1),
                None => hs.get(1),
            };
            if let Some(p) = prev.cloned() {
                self.play_song(&p, None);
                return;
            }
        }
        self.cmd("prev", Value::Null);
    }

    // ─── 가사 (팝업이 있을 때만 검색 — 기존판은 곡마다 항상 검색) ───
    fn fetch_lyrics_if_needed(&mut self) {
        let vid = self.current.video_id.clone();
        if self.popup.is_none() || vid.is_empty() || self.current.title.is_empty() || vid == self.lyrics_vid || vid == self.lyrics_loading {
            return;
        }
        self.lyrics_loading = vid.clone();
        let (title, artist) = (self.current.title.clone(), self.current.artist.clone());
        let saved = self.store.saved_lyrics_selection(&vid);
        let p = self.proxy.clone();
        std::thread::spawn(move || {
            let r = lyrics::search(&title, &artist, saved);
            let _ = p.send_event(UserEvent::Lyrics(vid, r));
        });
    }

    fn send_lyrics(&self) {
        if let Some(p) = &self.popup {
            p.emit("lyrics:update", self.lyrics.as_ref().unwrap_or(&Value::Null));
            p.emit("lyrics:sync-offset", &json!(self.store.sync_offset(&self.current.video_id)));
        }
    }

    // ─── 미니 플레이어 ───
    fn mini_size(&self) -> (f64, f64) {
        if self.mini_expanded() { ui::MINI_EXPANDED } else { ui::MINI_COMPACT }
    }

    /// 0.3.3: 미니 플레이어는 작업 표시줄 위에 붙는다. 기준 끝(`dockAnchor` "right"|"left", 기본 오른쪽 —
    /// 왼쪽 세로 작업 표시줄이면 왼쪽)과 거리(`dockOffset`, DIP)를 기억한다. 확장 모드도 같은 자리에서 위로 커진다
    fn dock_anchor_left(&self, tb: &ui::Taskbar) -> bool {
        match self.mini_cfg("dockAnchor").as_str() {
            Some("left") => true,
            Some("right") => false,
            _ => tb.edge == 0,
        }
    }
    /// 막대를 작업 표시줄에 겹친다(`dock` "taskbar", 기본) / 바로 위에 띄운다("float")
    fn dock_on_taskbar(&self) -> bool {
        self.mini_cfg("dock").as_str() != Some("float")
    }
    /// 미니 플레이어 자리(물리 x, y, w, h)와 작업 표시줄에 겹쳤는지.
    /// 막대: 작업 표시줄 안(빈 곳이 있으면) → 아니면 바로 위. 확장: 늘 작업 영역 안, 막대 자리에서 위로(오른쪽 변을 맞춤)
    fn mini_rect(&self, fallback_scale: f64) -> ((i32, i32, i32, i32), bool) {
        let size = self.mini_size();
        let Some(tb) = ui::taskbar() else {
            let sz = ((size.0 * fallback_scale).round() as i32, (size.1 * fallback_scale).round() as i32);
            let (x, y) = ui::corner_pos(ui::work_area(None), sz, "bottom-right", fallback_scale);
            return ((x, y, sz.0, sz.1), false);
        };
        let bar = if self.dock_on_taskbar() { ui::overlay_rect(&tb, ui::MINI_COMPACT.0, self.mini_cfg("overlayLeft").as_f64()) } else { None };
        if let Some(b) = bar {
            if !self.mini_expanded() {
                return (b, true);
            }
            let (ax, ay, aw, ah) = tb.work;
            let w = ((size.0 * tb.scale).round() as i32).min(aw);
            let h = ((size.1 * tb.scale).round() as i32).min(ah);
            let x = (b.0 + b.2 - w).clamp(ax, ax + aw - w);
            let y = if tb.edge == 1 { ay } else { ay + ah - h };
            return ((x, y, w, h), false);
        }
        let off = self.mini_cfg("dockOffset").as_f64().unwrap_or(0.0);
        (ui::dock_rect(&tb, size, !self.mini_expanded(), self.dock_anchor_left(&tb), off), false)
    }

    /// 자리 계산 → 창 옮기기 → 작업 표시줄 감시(전경 창 바뀜·자동 숨김) 다시 걸기
    fn place_mini(&mut self) {
        let Some(m) = &self.mini else { return };
        // 0.3.6: 작업 표시줄 안에 넣어 둔 상태면 먼저 빼고(소유자 없는 창으로) 자리·크기를 바꾼다
        overlay::stop();
        let (r, overlay) = self.mini_rect(m.scale());
        m.set_rect(r);
        self.mini_overlay = overlay;
        let auto_hide = ui::taskbar().is_some_and(|t| t.auto_hide);
        overlay::watch(m.hwnd(), overlay, auto_hide);
        m.emit("mini:dock", &json!(if overlay { "taskbar" } else { "float" }));
        self.reposition_popup();
    }

    fn show_mini(&mut self, target: &EventLoopWindowTarget<UserEvent>) {
        if let Some(m) = &self.mini {
            m.show_no_activate();
            m.emit("mini:fadein", &Value::Null);
            return;
        }
        let size = self.mini_size();
        let Some(m) = ui::build(target, &mut self.ctx, Kind::Mini, size, &self.browser_args, self.proxy.clone(), UserEvent::UiIpc) else { return };
        overlay::set_tool_style(m.hwnd());
        self.mini = Some(m);
        self.place_mini();
        if let Some(m) = &self.mini {
            m.show_no_activate();
        }
        self.set_mini_cfg("visible", json!(true));
        self.update_progress_flag();
    }

    /// 미니 플레이어를 없앤다 (가사 팝업도 함께 — 기존판 mini:close와 같음)
    fn close_mini(&mut self, remember: bool) {
        overlay::stop();
        self.mini = None;
        self.popup = None;
        if remember {
            self.set_mini_cfg("visible", json!(false));
        }
        self.update_progress_flag();
    }

    fn toggle_mini_mode(&mut self) {
        let mode = if self.mini_expanded() { "compact" } else { "expanded" };
        self.set_mini_cfg("liteMode", json!(if mode == "compact" { "slim" } else { "expanded" }));
        if let Some(m) = &self.mini {
            m.emit("mini:mode", &json!(mode));
        }
        // 작업 표시줄 쪽 변을 고정한 채 커지고 줄어든다
        self.place_mini();
        self.rebuild_menu();
    }

    fn set_opacity(&mut self, v: f64) {
        let v = v.clamp(0.15, 1.0);
        self.set_mini_cfg("opacity", json!(v));
        self.emit_ui("mini:opacity-changed", &json!(v));
    }

    // ─── 가사 팝업 ───
    /// 가사 팝업 높이(DIP) — 사용자가 가장자리를 끌어 바꾼 값(`miniPlayer.popupHeight`), 없으면 360
    fn popup_height_dip(&self) -> f64 {
        self.mini_cfg("popupHeight").as_f64().unwrap_or(ui::POPUP_H).max(ui::POPUP_MIN_H)
    }

    /// 0.3.8: 가사 팝업 자리(물리 x, y, w, h)와 붙는 모양. 막대(미니)가 있으면 막대와 같은 너비·같은 왼쪽 변으로 바로 위(자리가 없으면 아래)에 붙인다.
    /// 작업 표시줄에 겹친 막대면 팝업 아래 변 = 작업 표시줄 위 변. 띄운 막대·확장 모드면 막대 변에 바로 붙인다.
    /// 반환 json: { side: "bottom"|"top"(막대에 닿는 팝업 쪽 변), radius: 막대 모서리(CSS px), overlay }
    fn popup_layout(&self, scale_hint: f64) -> ((i32, i32, i32, i32), Value) {
        let h_dip = self.popup_height_dip();
        let Some(m) = &self.mini else {
            let sz = ((ui::POPUP.0 * scale_hint).round() as i32, (h_dip * scale_hint).round() as i32);
            let (x, y) = ui::corner_pos(ui::work_area(None), sz, &self.mini_corner(), scale_hint);
            return ((x, y, sz.0, sz.1), json!({ "side": "none" }));
        };
        let (mx, my) = m.pos();
        let (mw, mh) = m.size_px();
        let bar = (mx, my, mw, mh);
        let tb = ui::taskbar();
        let (area, above_y, below_y, scale) = match tb {
            Some(t) if self.mini_overlay => (t.work, t.rect.1, t.rect.3, t.scale),
            _ => (ui::work_area(Some(m.hwnd())), my, my + mh, m.scale()),
        };
        let (r, above) = ui::popup_rect(bar, area, above_y, below_y, (h_dip * scale).round() as i32);
        let radius = if self.mini_overlay { 6 } else if self.mini_expanded() { 16 } else { 8 };
        (r, json!({ "side": if above { "bottom" } else { "top" }, "radius": radius, "overlay": self.mini_overlay }))
    }

    fn reposition_popup(&self) {
        if let Some(p) = &self.popup {
            let (r, attach) = self.popup_layout(p.scale());
            p.set_rect(r);
            p.emit("popup:attach", &attach);
        }
    }

    fn open_popup(&mut self, tab: &str, target: &EventLoopWindowTarget<UserEvent>) {
        self.popup_tab = tab.to_string();
        if let Some(p) = &self.popup {
            p.window.set_visible(true);
            self.reposition_popup();
            let Some(p) = &self.popup else { return };
            p.emit("popup:tab", &json!(tab));
            if tab == "history" {
                p.emit("mini:history", &json!(self.store.history.iter().take(20).collect::<Vec<_>>()));
            }
            if tab == "queue" {
                p.emit("media:update", &self.media());
                self.broadcast_playlists();
            }
            return;
        }
        let Some(p) = ui::build(target, &mut self.ctx, Kind::Popup, ui::POPUP, &self.browser_args, self.proxy.clone(), UserEvent::UiIpc) else { return };
        let (r, attach) = self.popup_layout(p.scale());
        p.set_rect(r);
        p.emit("popup:attach", &attach);
        p.window.set_visible(true);
        self.popup = Some(p);
        if let Some(m) = &self.mini {
            m.emit("lyrics:mini-visibility", &json!(true));
        }
        self.update_progress_flag();
        self.fetch_lyrics_if_needed();
    }

    fn close_popup(&mut self) {
        if self.popup.take().is_some() {
            if let Some(m) = &self.mini {
                m.emit("lyrics:mini-visibility", &json!(false));
            }
            self.update_progress_flag();
        }
    }

    fn toggle_popup(&mut self, target: &EventLoopWindowTarget<UserEvent>) {
        if self.popup.is_some() { self.close_popup() } else { self.open_popup("lyrics", target) }
    }

    fn ui_ready(&self, kind: Kind) {
        let w = match kind {
            Kind::Mini => self.mini.as_ref(),
            Kind::Popup => self.popup.as_ref(),
        };
        let Some(w) = w else { return };
        let op = self.mini_opacity();
        match kind {
            Kind::Mini => {
                w.emit("media:update", &self.media());
                if !self.yt_playlist.is_null() {
                    w.emit("media:playlist", &self.yt_playlist);
                }
                w.emit("mini:marquee", &json!(self.mini_cfg("marquee").as_bool() != Some(false)));
                w.emit("mini:marquee-speed", &json!(self.mini_cfg("marqueeSpeed").as_f64().unwrap_or(20.0)));
                if op < 1.0 {
                    w.emit("mini:opacity-changed", &json!(op));
                }
                w.emit("favorite:state", &json!(self.store.is_favorite(&self.current.video_id)));
                w.emit("mini:mode", &json!(if self.mini_expanded() { "expanded" } else { "compact" }));
                w.emit("mini:theme", &json!(if ui::system_light_theme() { "light" } else { "dark" }));
                w.emit("mini:dock", &json!(if self.mini_overlay { "taskbar" } else { "float" }));
                w.emit("media:volume-changed", &json!(self.volume));
                w.emit("media:mute-changed", &json!(self.muted));
                w.emit("lyrics:mini-visibility", &json!(self.popup.is_some()));
            }
            Kind::Popup => {
                w.emit("popup:attach", &self.popup_layout(w.scale()).1);
                if op < 1.0 {
                    w.emit("mini:opacity-changed", &json!(op));
                }
                w.emit("popup:tab", &json!(self.popup_tab));
                if self.popup_tab == "history" {
                    w.emit("mini:history", &json!(self.store.history.iter().take(20).collect::<Vec<_>>()));
                }
                w.emit("media:update", &self.media());
                if self.lyrics_vid == self.current.video_id {
                    self.send_lyrics();
                }
                self.broadcast_playlists();
            }
        }
        self.cmd("progress", Value::Bool(true));
    }

    fn mini_context_menu(&mut self) {
        let Some(m) = &self.mini else { return };
        let has = !self.current.video_id.is_empty();
        let menu = Menu::new();
        let mut acts = Vec::new();
        let _ = menu.append(&MenuItem::new(if has { truncate(&self.current.title, 24) } else { "재생 중인 곡 없음".into() }, false, None));
        let _ = menu.append(&PredefinedMenuItem::separator());
        let a = MenuItem::new("곡 링크 복사", has, None);
        acts.push((a.id().clone(), Action::CopyLink));
        let _ = menu.append(&a);
        let a = MenuItem::new("곡 제목 복사", has, None);
        acts.push((a.id().clone(), Action::CopyTitle));
        let _ = menu.append(&a);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let is_fav = has && self.store.is_favorite(&self.current.video_id);
        let a = CheckMenuItem::new("즐겨찾기", has, is_fav, None);
        acts.push((a.id().clone(), Action::ToggleFavorite));
        let _ = menu.append(&a);
        let a = CheckMenuItem::new("가사 팝업", true, self.popup.is_some(), None);
        acts.push((a.id().clone(), Action::OpenPopup));
        let _ = menu.append(&a);
        let a = CheckMenuItem::new("확장 모드", true, self.mini_expanded(), None);
        acts.push((a.id().clone(), Action::MiniExpanded));
        let _ = menu.append(&a);
        let a = MenuItem::new("위치 처음으로", true, None);
        acts.push((a.id().clone(), Action::MiniCorner("right")));
        let _ = menu.append(&a);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let a = MenuItem::new("미니플레이어 닫기", true, None);
        acts.push((a.id().clone(), Action::CloseMini));
        let _ = menu.append(&a);
        let hwnd = m.hwnd();
        self.ctx_actions = acts.into_iter().collect();
        unsafe {
            menu.show_context_menu_for_hwnd(hwnd, None);
        }
    }

    fn snap_check(&mut self, kind: Kind) {
        if kind == Kind::Mini {
            // 막대를 작업 표시줄을 따라 옆으로 끌어 놓은 자리를 기억한다 (가까운 쪽 끝 기준 거리)
            let (Some(m), Some(tb)) = (&self.mini, ui::taskbar()) else { return };
            if self.mini_overlay {
                // 작업 표시줄 왼쪽 끝에서 떨어진 거리(DIP)
                let left = (m.pos().0 - tb.rect.0) as f64 / tb.scale;
                self.set_mini_cfg("overlayLeft", json!((left * 10.0).round() / 10.0));
            } else if !self.mini_expanded() {
                let (left, off) = ui::dock_offset(&tb, m.pos().0, m.size_px().0);
                self.set_mini_cfg("dockAnchor", json!(if left { "left" } else { "right" }));
                self.set_mini_cfg("dockOffset", json!((off * 10.0).round() / 10.0));
            }
            self.reset_mini_position();
            self.rebuild_menu();
            return;
        }
        let Some(w) = (if kind == Kind::Mini { &self.mini } else { &self.popup }) else { return };
        let (x, y) = w.pos();
        let size = w.size_px();
        let area = ui::work_area(Some(w.hwnd()));
        let sc = w.scale();
        let mut best: Option<(&str, (i32, i32), f64)> = None;
        for c in ["top-left", "top-right", "bottom-left", "bottom-right"] {
            let p = ui::corner_pos(area, size, c, sc);
            let d = (((x - p.0) as f64).powi(2) + ((y - p.1) as f64).powi(2)).sqrt();
            if best.is_none_or(|b| d < b.2) {
                best = Some((c, p, d));
            }
        }
        // 60px 안이면 붙인다 (기존판)
        if let Some((c, p, d)) = best {
            if d <= 60.0 * sc {
                w.set_pos(p.0, p.1);
                if kind == Kind::Mini {
                    self.set_mini_cfg("position", json!(c));
                    self.reposition_popup();
                    self.rebuild_menu();
                }
            }
        }
    }

    fn reset_mini_position(&mut self) {
        self.place_mini();
    }

    fn svc(&mut self, kind: &str, args: Value, pending: Pending) {
        self.svc_seq += 1;
        let id = self.svc_seq;
        self.pending.insert(id, pending);
        self.cmd("svc", json!({ "id": id, "kind": kind, "args": args }));
    }

    fn reply(&self, kind: Kind, id: u64, v: &Value) {
        let w = if kind == Kind::Mini { &self.mini } else { &self.popup };
        if let Some(w) = w {
            w.resolve(id, v);
        }
    }

    // ─── 미니 플레이어·팝업 → 호스트 (기존판 ipcMain 채널) ───
    fn on_ui_ipc(&mut self, kind: Kind, raw: &str, target: &EventLoopWindowTarget<UserEvent>) {
        let Ok(msg) = serde_json::from_str::<Value>(raw) else { return };
        let ch = msg["ch"].as_str().unwrap_or("");
        let a = msg["a"].as_array().cloned().unwrap_or_default();
        let arg = |i: usize| a.get(i).cloned().unwrap_or(Value::Null);
        let req_id = msg["id"].as_u64();
        let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
        match ch {
            "ui:ready" => self.ui_ready(kind),
            "control:play-pause" => self.cmd("playPause", Value::Null),
            "control:next" => {
                self.run_action(Action::Next, target);
            }
            "control:prev" => {
                self.run_action(Action::Prev, target);
            }
            "control:seek" => self.cmd("seek", arg(0)),
            "control:mute-toggle" => self.cmd("muteToggle", Value::Null),
            "control:volume" => self.cmd("volume", arg(0)),
            "mini:close" => self.close_mini(true),
            "mini:hide" => {
                self.emit_ui("mini:fadeout", &Value::Null);
                later(&self.proxy, 300, Later::HideMini);
            }
            "mini:hide-lyrics" => {
                if let Some(p) = &self.popup {
                    p.emit("mini:fadeout", &Value::Null);
                }
                if let Some(m) = &self.mini {
                    m.emit("lyrics:mini-visibility", &json!(false));
                }
                later(&self.proxy, 300, Later::ClosePopup);
            }
            "lyrics:toggle-mini" => self.toggle_popup(target),
            "popup:open" => {
                let tab = arg(0).as_str().unwrap_or("lyrics").to_string();
                self.open_popup(&tab, target);
            }
            "lyrics:adjust-sync" => {
                let vid = self.current.video_id.clone();
                if !vid.is_empty() {
                    let o = self.store.sync_offset(&vid) + arg(0).as_f64().unwrap_or(0.0);
                    self.store.set_sync_offset(&vid, o);
                    if let Some(p) = &self.popup {
                        p.emit("lyrics:sync-offset", &json!(self.store.sync_offset(&vid)));
                    }
                }
            }
            "lyrics:reset-sync" => {
                let vid = self.current.video_id.clone();
                if !vid.is_empty() {
                    self.store.set_sync_offset(&vid, 0.0);
                    if let Some(p) = &self.popup {
                        p.emit("lyrics:sync-offset", &json!(0.0));
                    }
                }
            }
            "mini:opacity" => {
                let v = self.mini_opacity() + arg(0).as_f64().unwrap_or(0.0);
                self.set_opacity(v);
            }
            "mini:move" => {
                let (dx, dy) = (arg(0).as_f64().unwrap_or(0.0), arg(1).as_f64().unwrap_or(0.0));
                let w = if kind == Kind::Mini { &self.mini } else { &self.popup };
                if let Some(w) = w {
                    let sc = w.scale();
                    let (mut ddx, mut ddy) = ((dx * sc).round() as i32, (dy * sc).round() as i32);
                    let (x, y) = w.pos();
                    if kind == Kind::Mini {
                        // 0.3.3: 미니 플레이어는 작업 표시줄을 따라 옆으로만 움직인다 (작업 영역 안)
                        ddy = 0;
                        if let Some(tb) = ui::taskbar() {
                            let (lo, hi) = if self.mini_overlay { ui::overlay_track(&tb) } else { (tb.work.0, tb.work.0 + tb.work.2) };
                            ddx = (x + ddx).clamp(lo, (hi - w.size_px().0).max(lo)) - x;
                        }
                    }
                    w.set_pos(x + ddx, y + ddy);
                    // 미니 플레이어를 끌면 가사 팝업도 함께 (0.3.8: 막대 자리에서 다시 계산 — 화면 끝에서는 작업 영역 안으로 자름)
                    if kind == Kind::Mini {
                        if let Some(p) = &self.popup {
                            p.set_rect(self.popup_layout(p.scale()).0);
                        }
                    }
                }
            }
            "popup:resize" => {
                // 0.3.8: 팝업의 막대 반대쪽 가장자리를 끌어 높이를 바꾼다(CSS px = DIP). 막대 쪽 변은 그대로
                if let Some(h) = arg(0).as_f64() {
                    let h = (h.max(ui::POPUP_MIN_H) * 10.0).round() / 10.0;
                    self.store.config["miniPlayer"]["popupHeight"] = json!(h);
                    if let Some(p) = &self.popup {
                        p.set_rect(self.popup_layout(p.scale()).0);
                    }
                }
            }
            "popup:resize-end" => {
                // 끄는 동안은 메모리에만 두고 놓을 때 한 번 저장 (화면에 맞춰 줄어든 높이가 아니라 사용자가 고른 높이)
                self.store.save_config();
            }
            "mini:toggle-expanded" => self.toggle_mini_mode(),
            "mini:snap-check" => self.snap_check(kind),
            "mini:reset-position" => {
                if kind == Kind::Mini { self.reset_mini_position() } else { self.reposition_popup() }
            }
            "mini:context-menu" => self.mini_context_menu(),
            "navigate:url" => {
                let url = arg(0).as_str().unwrap_or("").to_string();
                let mut meta = arg(1);
                if meta.is_object() {
                    meta["url"] = json!(url);
                    self.play_song(&meta, Some(target));
                } else if !url.is_empty() {
                    self.navigate(&url);
                }
            }
            "favorite:add" => {
                if !self.store.is_favorite(&self.current.video_id) {
                    self.run_action(Action::ToggleFavorite, target);
                }
            }
            "favorite:toggle" => {
                self.run_action(Action::ToggleFavorite, target);
            }
            "favorite:get" => {
                let favs = self.store.config["favorites"].clone();
                if let Some(w) = if kind == Kind::Mini { &self.mini } else { &self.popup } {
                    w.emit("favorite:list", &if favs.is_array() { favs } else { json!([]) });
                }
            }
            "history:get" => {
                if let Some(w) = if kind == Kind::Mini { &self.mini } else { &self.popup } {
                    w.emit("mini:history", &json!(self.store.history.iter().take(20).collect::<Vec<_>>()));
                }
            }
            "popup:request-media" => {
                self.send_media();
                if !self.yt_playlist.is_null() {
                    self.emit_ui("media:playlist", &self.yt_playlist);
                }
            }
            // 검색·라이브러리: 로그인된 YouTube 페이지 안에서 처리 (services.js)
            "search:youtube" => {
                if let Some(id) = req_id {
                    self.svc("search", json!([arg(0), arg(1)]), Pending::Reply(kind, id));
                }
            }
            "library:get-playlists" => {
                if let Some(id) = req_id {
                    self.svc("library-playlists", json!([]), Pending::Reply(kind, id));
                }
            }
            "library:get-songs" => {
                if let Some(id) = req_id {
                    self.svc("library-songs", json!([arg(0)]), Pending::Reply(kind, id));
                }
            }
            "library:import" => {
                if let Some(id) = req_id {
                    let o = arg(0);
                    let name = match s(&o, "name").trim() {
                        "" => "내 YouTube 플레이리스트".to_string(),
                        n => n.to_string(),
                    };
                    self.svc("library-songs", json!([o["browseId"]]), Pending::Import(kind, id, name));
                }
            }
            // 재생목록 (기존판 playlist:* / queue:* 하위 호환)
            "playlist:create" => {
                self.store.create_playlist(&s(&arg(0), "name"));
                self.after_playlist_change();
            }
            "playlist:rename" => {
                let o = arg(0);
                self.store.rename_playlist(&s(&o, "id"), &s(&o, "name"));
                self.after_playlist_change();
            }
            "playlist:delete" => {
                let was = self.store.queue_active;
                self.store.delete_playlist(&s(&arg(0), "id"));
                if was && !self.store.queue_active {
                    self.set_queue_active(false);
                }
                self.after_playlist_change();
            }
            "playlist:duplicate" => {
                let o = arg(0);
                self.store.duplicate_playlist(&s(&o, "id"), &s(&o, "newName"));
                self.after_playlist_change();
            }
            "playlist:select" => {
                if self.store.select_playlist(&s(&arg(0), "id")) {
                    self.after_playlist_change();
                }
            }
            "playlist:play" | "queue:play" => self.play_from_playlist(arg(0).as_i64().unwrap_or(-1)),
            "playlist:add-song" => {
                let o = arg(0);
                self.add_songs(&s(&o, "playlistId"), &[o["song"].clone()]);
            }
            "playlist:add-bulk" => {
                let o = arg(0);
                self.add_songs(&s(&o, "playlistId"), &o["songs"].as_array().cloned().unwrap_or_default());
            }
            "playlist:remove-song" => {
                let o = arg(0);
                self.remove_song(&s(&o, "playlistId"), &s(&o, "videoId"));
            }
            "playlist:reorder" => {
                let o = arg(0);
                self.store.reorder_song(&s(&o, "playlistId"), o["fromIdx"].as_i64().unwrap_or(-1), o["toIdx"].as_i64().unwrap_or(-1));
                self.broadcast_playlists();
            }
            "playlist:clear" => {
                let was = self.store.queue_active;
                self.store.clear_playlist(&s(&arg(0), "playlistId"));
                if was && !self.store.queue_active {
                    self.set_queue_active(false);
                }
                self.broadcast_playlists();
            }
            "playlist:export" => self.export_playlist(&s(&arg(0), "id")),
            "playlist:import" => self.import_playlist(),
            "playlist:get" => self.broadcast_playlists(),
            "queue:add" | "queue:add-bulk" => {
                let songs = if ch == "queue:add" { vec![arg(0)] } else { arg(0).as_array().cloned().unwrap_or_default() };
                if self.store.active_id().is_none() && self.store.playlists().is_empty() {
                    self.store.create_playlist("내 재생목록");
                }
                let id = self.store.active_id().or_else(|| self.store.playlists().first().map(|p| p.id.clone())).unwrap_or_default();
                self.add_songs(&id, &songs);
            }
            "queue:remove" => {
                if let Some(id) = self.store.active_id() {
                    self.remove_song(&id, arg(0).as_str().unwrap_or(""));
                }
            }
            "queue:clear" => {
                if let Some(id) = self.store.active_id() {
                    self.store.clear_playlist(&id);
                    self.set_queue_active(false);
                    self.broadcast_playlists();
                }
            }
            "queue:toggle" => {
                if !self.store.active_songs().is_empty() {
                    let on = !self.store.queue_active;
                    self.set_queue_active(on);
                    self.broadcast_playlists();
                    self.rebuild_menu();
                }
            }
            _ => {}
        }
    }

    fn after_playlist_change(&mut self) {
        self.broadcast_playlists();
        self.rebuild_menu();
    }

    fn add_songs(&mut self, id: &str, songs: &[Value]) -> usize {
        let was = self.store.queue_active;
        let n = self.store.add_songs(id, songs);
        if !was && self.store.queue_active {
            self.cmd("customQueue", Value::Bool(true));
        }
        self.broadcast_playlists();
        n
    }

    fn remove_song(&mut self, id: &str, vid: &str) {
        let was = self.store.queue_active;
        self.store.remove_song(id, vid);
        if was && !self.store.queue_active {
            self.set_queue_active(false);
        }
        self.broadcast_playlists();
    }

    fn export_playlist(&self, id: &str) {
        let Some((name, data)) = self.store.export_playlist(id) else { return };
        let safe: String = name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
        if let Some(path) = rfd::FileDialog::new().set_file_name(format!("{safe}.ytpl.json")).add_filter("Playlist", &["json"]).save_file() {
            let _ = std::fs::write(path, serde_json::to_vec_pretty(&data).unwrap_or_default());
        }
    }

    fn import_playlist(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("Playlist", &["json"]).pick_file() else { return };
        if let Some(v) = data::read_json(&path) {
            if self.store.import_playlist(&v).is_some() {
                self.after_playlist_change();
            }
        }
    }

    fn on_svc(&mut self, id: u64, result: Value) {
        match self.pending.remove(&id) {
            Some(Pending::Reply(k, rid)) => self.reply(k, rid, &result),
            Some(Pending::Import(k, rid, name)) => {
                let r = if result["ok"] != Value::Bool(true) {
                    json!({ "ok": false, "error": result["error"] })
                } else {
                    let songs = result["songs"].as_array().cloned().unwrap_or_default();
                    if songs.is_empty() {
                        json!({ "ok": false, "error": "곡을 찾을 수 없습니다" })
                    } else {
                        let pid = self.store.create_playlist(&name);
                        self.add_songs(&pid, &songs);
                        self.rebuild_menu();
                        json!({ "ok": true, "playlistId": pid, "count": songs.len() })
                    }
                };
                self.reply(k, rid, &r);
            }
            None => {}
        }
    }

    // ─── YouTube 페이지 → 호스트 ───
    fn on_ipc(&mut self, raw: &str, target: &EventLoopWindowTarget<UserEvent>) {
        let Ok(msg) = serde_json::from_str::<Value>(raw) else { return };
        let s = |k: &str| msg.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        match msg.get("t").and_then(|v| v.as_str()) {
            Some("meta") => {
                let changed = s("videoId") != self.current.video_id || s("title") != self.current.title;
                self.current = Song { title: s("title"), artist: s("artist"), video_id: s("videoId"), url: String::new() };
                self.thumbnail = s("thumbnail");
                if changed {
                    self.store.add_history(&self.current, &self.thumbnail);
                }
                if let Some(m) = &self.smtc {
                    let _ = m.set_metadata(&self.current.title, &self.current.artist, &self.thumbnail);
                }
                if self.store.sync_queue_index(&self.current.video_id) {
                    self.broadcast_playlists();
                }
                self.send_media();
                self.send_favorite_state();
                self.fetch_lyrics_if_needed();
                self.rebuild_menu();
            }
            Some("state") => {
                self.playing = msg.get("playing").and_then(|v| v.as_bool()).unwrap_or(false);
                thumbbar::set_playing(self.playing);
                if let Some(m) = &self.smtc {
                    let _ = m.set_playing(self.playing);
                }
                if !self.playing {
                    self.save_position();
                }
                if self.playing && self.start_in_tray {
                    // 첫 재생이 시작되고 2초 뒤 트레이로 (페이지를 한 번은 그려야 YouTube 플레이어가 제대로 선다)
                    self.start_in_tray = false;
                    later(&self.proxy, 2000, Later::HideAfterStart);
                }
                self.send_media();
                self.rebuild_menu();
            }
            Some("pos") => {
                let t = msg.get("time").and_then(|v| v.as_f64()).unwrap_or(0.0);
                self.last_pos = (s("videoId"), t);
                // 강제 종료·로그오프 대비 1분마다도 저장
                if self.last_pos_saved.elapsed() > Duration::from_secs(60) {
                    self.last_pos_saved = std::time::Instant::now();
                    self.save_position();
                }
            }
            Some("prog") => {
                let mut d = msg.clone();
                if let Some(o) = d.as_object_mut() {
                    o.remove("t");
                }
                self.emit_ui("media:progress", &d);
            }
            Some("vol") => {
                self.volume = msg["volume"].as_i64().unwrap_or(100);
                self.muted = msg["muted"].as_bool().unwrap_or(false);
                self.emit_ui("media:volume-changed", &json!(self.volume));
                self.emit_ui("media:mute-changed", &json!(self.muted));
            }
            Some("plinfo") => {
                self.yt_playlist = msg["info"].clone();
                self.emit_ui("media:playlist", &self.yt_playlist);
            }
            Some("login") => {
                // 0.3.8: 페이지(ytcfg LOGGED_IN)가 알린 로그인 여부 — 미니 모드로 시작한 직후 한 번만 본다
                // YTLITE_TEST_LOGIN=1: 시험용 — 비로그인 스크래치 프로필에서 '로그인됨' 경로(창 없이 계속)를 보기 위함
                let signed_in = msg["in"].as_bool().unwrap_or(false) || std::env::var_os("YTLITE_TEST_LOGIN").is_some();
                if self.login_wait {
                    self.login_wait = false;
                    self.diag(&format!("host start-mini login={signed_in}"));
                    if !signed_in {
                        self.show_window();
                        self.rebuild_menu();
                    }
                }
            }
            Some("svc") => self.on_svc(msg["id"].as_u64().unwrap_or(0), msg["result"].clone()),
            Some("ended") => {
                self.diag("host queue-next");
                self.queue_step(1);
            }
            Some("diag") => {
                // 재생 진단 로그 — 광고 시작·끝, 건너뛰기 누름, 곡 바뀜, 플레이어 상태, 멈춤·복구 (data\diag.log, data::diag_append)
                let line = msg["line"].as_str().unwrap_or("");
                eprintln!("[ytlite] {line}");
                self.diag(line);
            }
            Some("skipClick") => {
                // 광고 '건너뛰기' 버튼 누르기 — YouTube가 버튼을 보여 줄 때만 페이지가 요청한다(inject.js checkSkip)
                if self.store.auto_skip() {
                    let (x, y) = (msg["x"].as_f64().unwrap_or(-1.0), msg["y"].as_f64().unwrap_or(-1.0));
                    if x >= 0.0 && y >= 0.0 {
                        self.trusted_click(x, y);
                    }
                }
            }
            Some("stuck") if self.hidden || self.minimized => {
                self.diag(&format!("host render-3s why={}", msg["why"].as_str().unwrap_or("ended")));
                // 숨긴 페이지가 곡 끝에서 다음 곡으로 못 넘어감 → 3초만 렌더링을 켠다 (기존판 holdYoutubeRendering)
                self.burst_until = std::time::Instant::now() + Duration::from_millis(3000);
                self.sync_render();
                later(&self.proxy, 3050, Later::Unstick);
            }
            Some("render") => {
                // 0.3.5: 페이지가 광고 중이거나 재생하려는데 안 흐르는 중(곡 끝·광고 끝·곡 넘김)이라고 알림 → 끝날 때까지 그리기 유지.
                // 숨긴 WebView는 requestAnimationFrame·IntersectionObserver·video 프레임 콜백이 멈추는데(측정: docs/rust-port/14),
                // 로그인 계정 광고는 이것들이 돌아야 시작·끝난다(창을 열면 바로 흐름 — 주인 제보)
                self.set_render_hold(msg["on"].as_bool().unwrap_or(false), msg["why"].as_str().unwrap_or(""));
            }
            _ => {}
        }
        let _ = target;
    }

    fn on_page_loaded(&mut self) {
        self.cmd("audioOnly", Value::from(self.store.audio_only()));
        self.cmd("customQueue", Value::from(self.store.queue_active));
        self.cmd("autoSkip", Value::from(self.store.auto_skip()));
        self.update_progress_flag();
        if self.force_play_on_load {
            self.force_play_on_load = false;
            self.cmd("forcePlay", Value::Null);
        }
    }

    fn run_action(&mut self, a: Action, target: &EventLoopWindowTarget<UserEvent>) -> bool {
        if matches!(a, Action::PlayPause | Action::Next | Action::Prev) {
            self.diag(&format!("host action={a:?}"));
        }
        match a {
            Action::PlayPause => self.cmd("playPause", Value::Null),
            Action::Next => {
                // 0.3.5: 곡을 바꾸는 모든 길(트레이·미니·미디어 키·미리보기 단추)에서 먼저 그리기를 켠다 — 광고 여부와 무관.
                // 페이지는 다음/이전 명령을 받으면 자기 상태를 비우고 다음 점검에서 on/off를 다시 보낸다(inject.js renderOn=null)
                self.set_render_hold(true, "next");
                if !self.queue_step(1) {
                    self.cmd("next", Value::Null)
                }
            }
            Action::Prev => {
                self.set_render_hold(true, "prev");
                if !self.queue_step(-1) {
                    self.prev_from_history()
                }
            }
            Action::ToggleFavorite => {
                if !self.current.video_id.is_empty() {
                    self.store.toggle_favorite(&self.current, &self.thumbnail);
                    self.send_favorite_state();
                    self.rebuild_menu();
                }
            }
            Action::Open(url) => self.navigate(&url),
            Action::PlayPlaylist(id) => {
                if self.store.select_playlist(&id) {
                    self.play_from_playlist(0);
                    self.rebuild_menu();
                }
            }
            Action::StopQueue => {
                self.set_queue_active(false);
                self.broadcast_playlists();
                self.rebuild_menu();
            }
            Action::AudioOnly => {
                let on = !self.store.audio_only();
                self.store.set_audio_only(on);
                self.cmd("audioOnly", Value::Bool(on));
                self.rebuild_menu();
            }
            Action::AutoSkip => {
                let on = !self.store.auto_skip();
                self.store.set_auto_skip(on);
                self.cmd("autoSkip", Value::Bool(on));
                self.diag(&format!("host auto-skip={on}"));
                self.rebuild_menu();
            }
            Action::OpenDiagFolder => {
                // diag.log(재생 진단 기록)가 있는 data 폴더를 탐색기로 연다 — 문제 신고 때 diag.log·diag.old.log를 보내기 쉽게
                use windows::Win32::UI::Shell::ShellExecuteW;
                use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
                use windows::core::{HSTRING, PCWSTR, w};
                let dir = HSTRING::from(self.store.dir().as_os_str());
                unsafe {
                    ShellExecuteW(None, w!("open"), &dir, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                }
            }
            Action::ShowWindow => self.show_window(),
            Action::Quit => {
                self.save_position();
                return true;
            }
            Action::ToggleMini => {
                if self.mini.is_some() { self.close_mini(true) } else { self.show_mini(target) }
                self.rebuild_menu();
            }
            Action::AutoShowMini => {
                let on = !self.auto_show_mini();
                self.set_mini_cfg("autoShow", json!(on));
                self.rebuild_menu();
            }
            Action::MiniExpanded => self.toggle_mini_mode(),
            Action::MiniDock => {
                let on = !self.dock_on_taskbar();
                self.set_mini_cfg("dock", json!(if on { "taskbar" } else { "float" }));
                self.reset_mini_position();
                self.rebuild_menu();
            }
            Action::MiniCorner(c) => {
                // 0.3.3: "left" | "right" — 작업 표시줄 왼쪽·오른쪽 끝으로
                self.set_mini_cfg("dockAnchor", json!(c));
                self.set_mini_cfg("dockOffset", json!(0.0));
                // 겹치기: "right" = 기본 자리(알림 영역 왼쪽 빈 곳), "left" = 작업 표시줄 왼쪽 끝
                self.set_mini_cfg("overlayLeft", if c == "left" { json!(0.0) } else { Value::Null });
                self.reset_mini_position();
                self.rebuild_menu();
            }
            Action::MiniOpacity(v) => {
                self.set_opacity(v);
                self.rebuild_menu();
            }
            Action::StartMini => {
                let on = !self.start_mini_on();
                self.set_mini_cfg("startMini", json!(on));
                self.rebuild_menu();
            }
            Action::Marquee => {
                let on = self.mini_cfg("marquee").as_bool() == Some(false);
                self.set_mini_cfg("marquee", json!(on));
                if let Some(m) = &self.mini {
                    m.emit("mini:marquee", &json!(on));
                }
                self.rebuild_menu();
            }
            Action::OpenPopup => self.toggle_popup(target),
            Action::CopyLink => {
                if !self.current.video_id.is_empty() {
                    ui::set_clipboard(&format!("https://www.youtube.com/watch?v={}", self.current.video_id));
                }
            }
            Action::CopyTitle => {
                let t = if self.current.artist.is_empty() { self.current.title.clone() } else { format!("{} - {}", self.current.artist, self.current.title) };
                ui::set_clipboard(&t);
            }
            Action::CloseMini => {
                self.close_mini(true);
                self.rebuild_menu();
            }
        }
        false
    }

    fn rebuild_menu(&mut self) {
        let mut actions = HashMap::new();
        let mut add = |item: MenuItem, a: Action| {
            actions.insert(item.id().clone(), a);
            item
        };
        let menu = Menu::new();
        let has = !self.current.title.is_empty();
        let head = if has { truncate(&self.current.title, 28) } else { "재생 중인 곡 없음".into() };
        let _ = menu.append(&MenuItem::new(head, false, None));
        if has && !self.current.artist.is_empty() {
            let _ = menu.append(&MenuItem::new(truncate(&self.current.artist, 28), false, None));
        }
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&add(MenuItem::new(if self.playing { "일시정지" } else { "재생" }, true, None), Action::PlayPause));
        let _ = menu.append(&add(MenuItem::new("다음 곡", true, None), Action::Next));
        let _ = menu.append(&add(MenuItem::new("이전 곡", true, None), Action::Prev));
        let _ = menu.append(&PredefinedMenuItem::separator());

        // 즐겨찾기 (config.json favorites — 기존판과 같은 형식)
        let fav = Submenu::new("즐겨찾기", true);
        let is_fav = has && self.store.is_favorite(&self.current.video_id);
        let _ = fav.append(&add(MenuItem::new(if is_fav { "현재 곡 삭제" } else { "현재 곡 추가" }, has, None), Action::ToggleFavorite));
        let favs = self.store.favorites();
        if !favs.is_empty() {
            let _ = fav.append(&PredefinedMenuItem::separator());
        }
        for f in favs.iter().take(15) {
            let _ = fav.append(&add(MenuItem::new(truncate(&format!("{} — {}", f.title, f.artist), 38), true, None), Action::Open(f.url.clone())));
        }
        let _ = menu.append(&fav);

        let hist = Submenu::new("최근 재생", true);
        let hs = self.store.history_songs();
        if hs.is_empty() {
            let _ = hist.append(&MenuItem::new("(없음)", false, None));
        }
        for h in hs.iter().take(10) {
            let _ = hist.append(&add(MenuItem::new(truncate(&format!("{} — {}", h.title, h.artist), 38), true, None), Action::Open(h.url.clone())));
        }
        let _ = menu.append(&hist);

        let pls = Submenu::new("재생목록 (커스텀 큐)", true);
        let lists = self.store.playlists();
        if lists.is_empty() {
            let _ = pls.append(&MenuItem::new("(없음 — 가사 팝업 '재생목록' 탭에서 만들기)", false, None));
        }
        for p in &lists {
            let _ = pls.append(&add(MenuItem::new(truncate(&format!("{} ({}곡) 재생", p.name, p.songs.len()), 38), true, None), Action::PlayPlaylist(p.id.clone())));
        }
        if self.store.queue_active {
            let _ = pls.append(&PredefinedMenuItem::separator());
            let _ = pls.append(&add(MenuItem::new("큐 재생 끄기", true, None), Action::StopQueue));
        }
        let _ = menu.append(&pls);
        let _ = menu.append(&PredefinedMenuItem::separator());

        // 미니 플레이어 (기존판 설정 메뉴의 미니플레이어 항목 + 끄기 옵션)
        let mut checks: Vec<(CheckMenuItem, Action)> = Vec::new();
        let mini = Submenu::new("미니 플레이어", true);
        let c = CheckMenuItem::new("미니 플레이어 표시", true, self.mini.is_some(), None);
        let _ = mini.append(&c);
        checks.push((c, Action::ToggleMini));
        let c = CheckMenuItem::new("최소화·닫기 때 미니 플레이어 띄우기", true, self.auto_show_mini(), None);
        let _ = mini.append(&c);
        checks.push((c, Action::AutoShowMini));
        let c = CheckMenuItem::new("가사 팝업", true, self.popup.is_some(), None);
        let _ = mini.append(&c);
        checks.push((c, Action::OpenPopup));
        let _ = mini.append(&PredefinedMenuItem::separator());
        let c = CheckMenuItem::new("확장 모드", true, self.mini_expanded(), None);
        let _ = mini.append(&c);
        checks.push((c, Action::MiniExpanded));
        let c = CheckMenuItem::new("제목 흐르기", true, self.mini_cfg("marquee").as_bool() != Some(false), None);
        let _ = mini.append(&c);
        checks.push((c, Action::Marquee));
        let c = CheckMenuItem::new("작업 표시줄에 겹치기 (끄면 바로 위에 띄움)", true, self.dock_on_taskbar(), None);
        let _ = mini.append(&c);
        checks.push((c, Action::MiniDock));
        let pos = Submenu::new("위치", true);
        let (cur_default, cur_left) = if self.mini_overlay {
            let l = self.mini_cfg("overlayLeft").as_f64();
            (l.is_none(), l == Some(0.0))
        } else {
            let at_end = self.mini_cfg("dockOffset").as_f64().unwrap_or(0.0) == 0.0;
            let left = ui::taskbar().map(|tb| self.dock_anchor_left(&tb)).unwrap_or(false);
            (at_end && !left, at_end && left)
        };
        for (label, c) in [("기본 자리 (알림 영역 왼쪽)", "right"), ("왼쪽 끝", "left")] {
            let item = CheckMenuItem::new(label, true, if c == "left" { cur_left } else { cur_default }, None);
            let _ = pos.append(&item);
            checks.push((item, Action::MiniCorner(c)));
        }
        let _ = mini.append(&pos);
        let op = Submenu::new("투명도", true);
        let o = self.mini_opacity();
        for (label, v, lo, hi) in [("100%", 1.0, 0.95, 9.0), ("80%", 0.8, 0.7, 0.95), ("60%", 0.6, 0.5, 0.7), ("40%", 0.4, 0.25, 0.5), ("15%", 0.15, -1.0, 0.25)] {
            let item = CheckMenuItem::new(label, true, o > lo && o <= hi, None);
            let _ = op.append(&item);
            checks.push((item, Action::MiniOpacity(v)));
        }
        let _ = mini.append(&op);
        let _ = menu.append(&mini);

        let sm = CheckMenuItem::new("시작할 때 미니 모드", true, self.start_mini_on(), None);
        let _ = menu.append(&sm);
        checks.push((sm, Action::StartMini));
        let audio = CheckMenuItem::new("음악 전용 모드 (영상 최저 화질)", true, self.store.audio_only(), None);
        let _ = menu.append(&audio);
        checks.push((audio, Action::AudioOnly));
        let skip = CheckMenuItem::new("광고 건너뛰기 버튼 자동 누르기", true, self.store.auto_skip(), None);
        let _ = menu.append(&skip);
        checks.push((skip, Action::AutoSkip));
        for (c, a) in checks {
            actions.insert(c.id().clone(), a);
        }
        let mut add = |item: MenuItem, a: Action| {
            actions.insert(item.id().clone(), a);
            item
        };
        let _ = menu.append(&add(MenuItem::new("진단 로그 폴더 열기", true, None), Action::OpenDiagFolder));
        let _ = menu.append(&add(MenuItem::new("창 열기", true, None), Action::ShowWindow));
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&add(MenuItem::new("종료", true, None), Action::Quit));

        self.tray.set_menu(Some(Box::new(menu)));
        let tip = if has { format!("{} - {}", self.current.title, self.current.artist) } else { TITLE.to_string() };
        let _ = self.tray.set_tooltip(Some(truncate(&tip, 120)));
        self.actions = actions;
    }
}

fn strip_param(url: &str, key: &str) -> String {
    let Some((base, query)) = url.split_once('?') else { return url.to_string() };
    let kept: Vec<&str> = query.split('&').filter(|kv| !kv.starts_with(&format!("{key}="))).collect();
    if kept.is_empty() { base.to_string() } else { format!("{base}?{}", kept.join("&")) }
}

fn allowed_host(url: &str) -> bool {
    let host = url.split("://").nth(1).unwrap_or("").split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host);
    ["youtube.com", "google.com", "google.co.kr", "youtu.be", "gstatic.com", "googleusercontent.com"]
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
        || url.starts_with("about:")
}

/// 이미 실행 중이면 그 창을 띄우고 false
fn single_instance() -> bool {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SW_SHOW, SetForegroundWindow, ShowWindow};
    use windows::core::{HSTRING, PCWSTR, w};
    unsafe {
        let _ = CreateMutexW(None, true, w!("Local\\YouTubeMusicLite.SingleInstance"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = FindWindowW(PCWSTR::null(), &HSTRING::from(TITLE)) {
                let _ = ShowWindow(h, SW_SHOW);
                let _ = SetForegroundWindow(h);
            }
            return false;
        }
    }
    true
}

/// WebView2 런타임이 없으면 안내 창을 띄우고 설치 페이지를 연다 (Windows 11·최신 Windows 10에는 기본 포함)
fn ensure_webview2() -> bool {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONWARNING, MB_YESNO, MessageBoxW, SW_SHOWNORMAL};
    use windows::core::{HSTRING, PCWSTR, w};
    if wry::webview_version().is_ok() {
        return true;
    }
    let msg = HSTRING::from(
        "이 PC에 Microsoft Edge WebView2 런타임이 없습니다.\n\n\
         YouTube Music Lite는 WebView2로 화면을 띄웁니다. 런타임(무료, Microsoft 배포)을 설치한 뒤 다시 실행해 주세요.\n\n\
         지금 설치 페이지를 열까요?\n(https://developer.microsoft.com/microsoft-edge/webview2/ → Evergreen Bootstrapper)",
    );
    unsafe {
        if MessageBoxW(None, &msg, &HSTRING::from(TITLE), MB_YESNO | MB_ICONWARNING) == IDYES {
            ShellExecuteW(None, w!("open"), w!("https://developer.microsoft.com/microsoft-edge/webview2/"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        }
    }
    false
}

fn main() {
    if std::env::var_os("YTLITE_ALLOW_MULTI").is_none() && !single_instance() {
        return;
    }
    if !ensure_webview2() {
        return;
    }
    if std::env::args().any(|a| a == "--version") {
        println!("{} {}", TITLE, env!("CARGO_PKG_VERSION"));
        return;
    }
    let args: Vec<String> = std::env::args().collect();
    let start_in_tray = args.iter().any(|a| a == "--tray");

    let data_dir = data::data_dir();
    let migrated = data::migrate_legacy(&data_dir, &data::legacy_dir());
    if !migrated.is_empty() {
        eprintln!("[ytlite] 기존판 데이터 복사: {migrated:?}");
    }
    let store = Store::load(data_dir);
    // 0.3.8: 시작할 때 미니 모드(기본 켬). WebView2 폴더가 없으면(첫 실행·폴더를 지운 뒤) 로그인부터 해야 하므로 창을 띄운다.
    // 폴더가 있어도 로그인하지 않은 상태면 페이지가 알려 와 창을 띄운다(start_hidden_mini)
    let start_mini = store.config["miniPlayer"]["startMini"].as_bool() != Some(false)
        && data::profile_dir().join("EBWebView").is_dir()
        && std::env::var_os("YTLITE_NO_START_MINI").is_none();
    overlay::set_log_dir(store.dir().to_path_buf());

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    {
        let p = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            let _ = p.send_event(UserEvent::Tray(e));
        }));
        let p = proxy.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            let _ = p.send_event(UserEvent::Menu(e));
        })));
    }

    // 측정용: YTLITE_INNER=1280x684 (기존판 YouTube 뷰 = 1280x720 창 - 36px 타이틀바와 같은 크기)
    let (iw, ih) = std::env::var("YTLITE_INNER").ok()
        .and_then(|s| s.split_once('x').and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))))
        .unwrap_or((1280.0, 720.0));
    let window = WindowBuilder::new()
        .with_title(TITLE)
        .with_inner_size(LogicalSize::new(iw, ih))
        .with_window_icon(window_icon(false))
        .with_taskbar_icon(window_icon(true))
        .with_visible(!start_mini)
        .build(&event_loop)
        .expect("window");

    // 시작 위치: 환경 변수 > 마지막 재생 곡(자동 재생) > 홈. 재생 위치도 복원(config.lastPosition)
    let start_url = std::env::var("YTLITE_START_URL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| {
        let Some(last) = store.history_songs().into_iter().next() else { return HOME_URL.to_string() };
        let lp = &store.config["lastPosition"];
        let t = match (lp["videoId"].as_str(), lp["time"].as_f64()) {
            (Some(v), Some(t)) if v == last.video_id && t > 5.0 => format!("&t={}s", t as u64),
            _ => String::new(),
        };
        format!("{}&autoplay=1{t}", last.url)
    });

    // WebView2(Chromium)도 페이지의 mediaSession으로 자체 SMTC 세션을 만든다 → SMTC를 붙일 때는 HardwareMediaKeyHandling을 끈다
    let use_smtc = std::env::var_os("YTLITE_NO_SMTC").is_none();
    let mut browser_args = String::from("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection");
    if use_smtc {
        browser_args.push_str(",HardwareMediaKeyHandling");
    }
    // 진단·조정용: 끌 기능 추가 (같은 --disable-features 안에 넣어야 한다 — 두 번 주면 뒤엣것만 남음)
    if let Ok(more) = std::env::var("YTLITE_DISABLE_FEATURES") {
        if !more.is_empty() {
            browser_args.push(',');
            browser_args.push_str(&more);
        }
    }
    browser_args.push_str(" --autoplay-policy=no-user-gesture-required");
    if let Ok(port) = std::env::var("YTLITE_DEBUG_PORT") {
        browser_args.push_str(&format!(" --remote-debugging-port={port}"));
    }

    // 진단·조정용: YTLITE_EXTRA_ARGS(브라우저 인자 추가)
    if let Ok(extra) = std::env::var("YTLITE_EXTRA_ARGS") {
        browser_args.push(' ');
        browser_args.push_str(&extra);
    }
    // 0.3.2: AV1 차단(코덱 판별 덮어쓰기)·광고 건너뛰기 제거 — YouTube 광고 차단 경고 대응. docs/rust-port/11-no-adskip.md
    let mut ctx = WebContext::new(Some(data::profile_dir()));
    let script = INJECT_JS
        .replace("/*__SERVICES__*/", SERVICES_JS)
        .replace("__AUDIO_ONLY__", if store.audio_only() { "true" } else { "false" })
        .replace("__CUSTOM_QUEUE__", "false")
        .replace("__AUTO_SKIP__", if store.auto_skip() { "true" } else { "false" });
    let p_ipc = proxy.clone();
    let p_load = proxy.clone();
    let webview = common_webview(WebViewBuilder::new_with_web_context(&mut ctx), &browser_args)
        .with_url(&start_url)
        .with_initialization_script_for_main_only(script, true)
        .with_ipc_handler(move |req| {
            let _ = p_ipc.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .with_on_page_load_handler(move |ev, _url| {
            if matches!(ev, PageLoadEvent::Finished) {
                let _ = p_load.send_event(UserEvent::PageLoaded);
            }
        })
        .with_navigation_handler(|url| allowed_host(&url))
        .with_background_color((15, 15, 15, 255))
        .build(&window)
        .expect("webview (WebView2 런타임 필요)");

    let tray = TrayIconBuilder::new()
        .with_tooltip(TITLE)
        .with_icon({
            let n = icon_px(false);
            tray_icon::Icon::from_resource(1, Some((n, n))).unwrap_or_else(|_| {
                let (rgba, w, h) = load_icon();
                tray_icon::Icon::from_rgba(rgba, w, h).expect("tray icon")
            })
        })
        .with_menu_on_left_click(false)
        .build()
        .expect("tray");

    let mut app = App {
        window,
        webview,
        ctx,
        browser_args,
        tray,
        store,
        proxy,
        actions: HashMap::new(),
        ctx_actions: HashMap::new(),
        current: Song::default(),
        thumbnail: String::new(),
        playing: false,
        muted: false,
        volume: 100,
        yt_playlist: Value::Null,
        hidden: false,
        minimized: false,
        force_play_on_load: false,
        start_in_tray: start_in_tray && !start_mini,
        login_wait: false,
        low_memory_when_hidden: std::env::var_os("YTLITE_NO_LOWMEM").is_none(),
        render_hold: None,
        render_hold_seq: 0,
        burst_until: std::time::Instant::now(),
        rendering_hidden: false,
        no_render: std::env::var_os("YTLITE_NO_RENDER_HOLD").is_some(),
        smtc: None,
        last_pos: (String::new(), 0.0),
        last_pos_saved: std::time::Instant::now(),
        mini: None,
        mini_overlay: false,
        popup: None,
        popup_tab: "lyrics".into(),
        lyrics: None,
        lyrics_vid: String::new(),
        lyrics_loading: String::new(),
        svc_seq: 0,
        pending: HashMap::new(),
    };
    if use_smtc {
        use tao::platform::windows::WindowExtWindows;
        let p = app.proxy.clone();
        match smtc::Smtc::attach(app.window.hwnd(), move |b| {
            let _ = p.send_event(UserEvent::Media(b));
        }) {
            Ok(m) => app.smtc = Some(m),
            Err(e) => eprintln!("[ytlite] SMTC 연결 실패: {e}"),
        }
    }
    {
        use tao::platform::windows::WindowExtWindows;
        let p = std::sync::Mutex::new(app.proxy.clone());
        thumbbar::install(app.window.hwnd(), move |id| {
            if let Ok(p) = p.lock() {
                let _ = p.send_event(UserEvent::Thumb(id));
            }
        });
    }
    app.rebuild_menu();
    app.diag(&format!("host start v{} auto-skip={}", env!("CARGO_PKG_VERSION"), app.store.auto_skip()));
    let main_id = app.window.id();

    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                if start_mini {
                    app.start_hidden_mini(target);
                }
            }
            Event::WindowEvent { window_id, event, .. } if window_id != main_id => {
                // 0.3.6: 작업 표시줄 안에 넣어 둔 막대가 explorer와 함께 없어짐 → 상태를 비우고 3초 뒤 다시 만든다
                // (우리가 닫을 때는 self.mini를 먼저 비우므로 여기 걸리지 않는다)
                if matches!(event, WindowEvent::Destroyed) && app.mini.as_ref().is_some_and(|m| m.window.id() == window_id) {
                    app.diag("overlay mini window destroyed outside (explorer restart?) -> recreate in 3s");
                    overlay::forget();
                    app.mini = None;
                    app.popup = None;
                    later(&app.proxy, 3000, Later::RecreateMini);
                    return;
                }
                // 미니 플레이어·팝업 창 (Alt+F4 등으로 닫기)
                if matches!(event, WindowEvent::CloseRequested) {
                    if app.mini.as_ref().is_some_and(|m| m.window.id() == window_id) {
                        app.close_mini(true);
                    } else {
                        app.close_popup();
                    }
                    app.rebuild_menu();
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => app.hide_to_tray(target),
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => {
                let min = app.window.is_minimized();
                if min && !app.minimized {
                    app.minimized = true;
                    if !app.current.title.is_empty() {
                        // 기존판과 같이: 곡이 있으면 최소화 = 창 숨김 + 미니 플레이어
                        app.hide_to_tray(target);
                    } else {
                        let _ = app.webview.set_visible(false);
                        app.rendering_hidden = false;
                        app.sync_render();
                    }
                } else if !min && app.minimized && !app.hidden {
                    app.minimized = false;
                    app.rendering_hidden = false;
                    let _ = app.webview.set_visible(true);
                }
            }
            Event::UserEvent(UserEvent::Ipc(s)) => app.on_ipc(&s, target),
            Event::UserEvent(UserEvent::UiIpc(k, s)) => app.on_ui_ipc(k, &s, target),
            Event::UserEvent(UserEvent::PageLoaded) => app.on_page_loaded(),
            Event::UserEvent(UserEvent::Lyrics(vid, l)) => {
                if app.lyrics_loading == vid {
                    app.lyrics_loading.clear();
                }
                if vid == app.current.video_id {
                    app.lyrics = l;
                    app.lyrics_vid = vid;
                    app.send_lyrics();
                }
            }
            Event::UserEvent(UserEvent::Thumb(id)) => {
                let a = match id {
                    thumbbar::PREV => Action::Prev,
                    thumbbar::NEXT => Action::Next,
                    _ => Action::PlayPause,
                };
                app.run_action(a, target);
            }
            Event::UserEvent(UserEvent::Media(b)) => {
                use smtc::MediaButton as B;
                match b {
                    B::Play => {
                        app.diag("host media-key=play");
                        app.cmd("play", Value::Null)
                    }
                    B::Pause => {
                        app.diag("host media-key=pause");
                        app.cmd("pause", Value::Null)
                    }
                    B::Next => {
                        app.run_action(Action::Next, target);
                    }
                    B::Prev => {
                        app.run_action(Action::Prev, target);
                    }
                }
            }
            Event::UserEvent(UserEvent::Later(l)) => match l {
                Later::Unstick => app.sync_render(),
                Later::RenderCap(seq) => {
                    if seq == app.render_hold_seq && app.render_hold.is_some() {
                        app.render_hold = None;
                        app.diag("host render-hold cap=600s");
                        app.sync_render();
                    }
                }
                Later::HideAfterStart => app.hide_to_tray(target),
                Later::LoginTimeout => {
                    if app.login_wait {
                        app.login_wait = false;
                        app.diag("host start-mini login=unknown (30s) -> show window");
                        app.show_window();
                        app.rebuild_menu();
                    }
                }
                Later::HideMini => {
                    app.close_mini(true);
                    app.rebuild_menu();
                }
                Later::ClosePopup => {
                    app.close_popup();
                    app.rebuild_menu();
                }
                Later::RecreateMini => {
                    if app.mini.is_none() {
                        app.show_mini(target);
                        app.rebuild_menu();
                    }
                }
            },
            Event::UserEvent(UserEvent::Tray(TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. })) => {
                if app.auto_show_mini() {
                    // 기존판: 트레이 좌클릭 = 미니 플레이어
                    app.show_mini(target);
                    app.rebuild_menu();
                } else if app.hidden || app.minimized {
                    app.show_window()
                } else {
                    app.hide_to_tray(target)
                }
            }
            Event::UserEvent(UserEvent::Menu(e)) => {
                if let Some(a) = app.actions.get(e.id()).or_else(|| app.ctx_actions.get(e.id())).cloned() {
                    if app.run_action(a, target) {
                        *control_flow = ControlFlow::Exit;
                    }
                }
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strips_list_param() {
        assert_eq!(strip_param("https://www.youtube.com/watch?v=a&list=PL1&index=3", "list"), "https://www.youtube.com/watch?v=a&index=3");
        assert_eq!(strip_param("https://x/watch?list=PL1", "list"), "https://x/watch");
    }
    #[test]
    fn host_allowlist() {
        assert!(allowed_host("https://accounts.google.com/ServiceLogin"));
        assert!(allowed_host("https://www.youtube.com/watch?v=1"));
        assert!(!allowed_host("https://evil-youtube.com/"));
        assert!(!allowed_host("https://youtube.com.evil.net/"));
    }
}
