//! YouTube Music Lite — Electron 판(v3.7.0)의 Windows 경량 시제품. tao(창) + wry(WebView2) + tray-icon.
//!
//! 범위: 로그인 유지(별도 WebView2 프로필), 재생, 최소화·트레이 상태 백그라운드 재생, 트레이 메뉴,
//! 기존판 데이터(즐겨찾기·최근 재생·재생목록) 복사 이관, 광고 스킵·음악 전용 모드·커스텀 큐 재생.
//! 나머지(미니 플레이어, 가사, 검색 등)는 docs/rust-port/ 우선순위 표 참고.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod data;
mod smtc;

use data::{Song, Store};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Icon as WindowIcon, Window, WindowBuilder};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use wry::{MemoryUsageLevel, PageLoadEvent, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

const TITLE: &str = "YouTube Music Lite";
const HOME_URL: &str = "https://www.youtube.com";
const ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");
const INJECT_JS: &str = include_str!("inject.js");

enum UserEvent {
    Ipc(String),
    Tray(TrayIconEvent),
    Menu(MenuEvent),
    PageLoaded,
    Unstick,
    HideAfterStart,
    Media(smtc::MediaButton),
}

#[derive(Clone)]
enum Action {
    PlayPause,
    Next,
    Prev,
    ToggleFavorite,
    Open(String),
    PlayPlaylist(String),
    StopQueue,
    AudioOnly,
    ShowWindow,
    Quit,
}

struct App {
    window: Window,
    webview: WebView,
    tray: TrayIcon,
    store: Store,
    proxy: EventLoopProxy<UserEvent>,
    actions: HashMap<MenuId, Action>,
    current: Song,
    thumbnail: String,
    playing: bool,
    ad: bool,
    hidden: bool,
    minimized: bool,
    queue: Option<(Vec<Song>, usize)>,
    force_play_on_load: bool,
    start_in_tray: bool,
    low_memory_when_hidden: bool,
    smtc: Option<smtc::Smtc>,
    /// 재생 복원용 마지막 위치 (videoId, 초)
    last_pos: (String, f64),
    last_pos_saved: std::time::Instant,
}

fn load_icon() -> (Vec<u8>, u32, u32) {
    let img = image::load_from_memory(ICON_PNG).expect("icon").into_rgba8();
    let (w, h) = img.dimensions();
    (img.into_raw(), w, h)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() > max { s.chars().take(max - 1).collect::<String>() + "…" } else { s.to_string() }
}

impl App {
    fn eval(&self, js: &str) {
        let _ = self.webview.evaluate_script(js);
    }

    fn cmd(&self, name: &str, arg: Value) {
        self.eval(&format!("window.__ytl && window.__ytl.cmd({}, {})", Value::from(name), arg));
    }

    /// 창을 숨기고 WebView를 백그라운드로 보낸다 (렌더링 중단, 오디오는 계속)
    fn save_position(&mut self) {
        if !self.last_pos.0.is_empty() {
            self.store.config["lastPosition"] = serde_json::json!({ "videoId": self.last_pos.0, "time": self.last_pos.1 });
            self.store.save_config();
        }
    }

    fn hide_to_tray(&mut self) {
        self.save_position();
        self.window.set_visible(false);
        let _ = self.webview.set_visible(false);
        if self.low_memory_when_hidden {
            let _ = self.webview.set_memory_usage_level(MemoryUsageLevel::Low);
        }
        self.hidden = true;
    }

    fn show_window(&mut self) {
        let _ = self.webview.set_memory_usage_level(MemoryUsageLevel::Normal);
        self.window.set_visible(true);
        self.window.set_minimized(false);
        let _ = self.webview.set_visible(true);
        self.window.set_focus();
        self.hidden = false;
        self.minimized = false;
    }

    fn navigate(&mut self, url: &str) {
        let mut u = url.to_string();
        if self.queue.is_some() {
            // 커스텀 큐 재생 중엔 YouTube 재생목록 자동재생을 막는다 (기존판 navigateToUrl과 같음)
            u = strip_param(&strip_param(&u, "list"), "index");
        }
        u.push_str(if u.contains('?') { "&autoplay=1" } else { "?autoplay=1" });
        self.force_play_on_load = true;
        let _ = self.webview.load_url(&u);
    }

    fn play_queue_index(&mut self, idx: usize) {
        let Some((songs, i)) = self.queue.as_mut() else { return };
        if songs.is_empty() {
            return;
        }
        *i = idx % songs.len();
        let url = songs[*i].url.clone();
        self.navigate(&url);
    }

    fn on_ipc(&mut self, raw: &str) {
        let Ok(msg) = serde_json::from_str::<Value>(raw) else { return };
        let s = |k: &str| msg.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        match msg.get("t").and_then(|v| v.as_str()) {
            Some("meta") => {
                self.current = Song { title: s("title"), artist: s("artist"), video_id: s("videoId"), url: String::new() };
                self.thumbnail = s("thumbnail");
                self.store.add_history(&self.current, &self.thumbnail);
                if let Some(m) = &self.smtc {
                    let _ = m.set_metadata(&self.current.title, &self.current.artist, &self.thumbnail);
                }
                if let Some((songs, i)) = self.queue.as_mut() {
                    if let Some(p) = songs.iter().position(|x| x.video_id == self.current.video_id) {
                        *i = p;
                    }
                }
                self.rebuild_menu();
            }
            Some("state") => {
                self.playing = msg.get("playing").and_then(|v| v.as_bool()).unwrap_or(false);
                if let Some(m) = &self.smtc {
                    let _ = m.set_playing(self.playing);
                }
                if !self.playing {
                    self.save_position();
                }
                if self.playing && self.start_in_tray {
                    // 첫 재생이 시작되고 2초 뒤 트레이로 (페이지를 한 번은 그려야 YouTube 플레이어가 제대로 선다)
                    self.start_in_tray = false;
                    let p = self.proxy.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(2));
                        let _ = p.send_event(UserEvent::HideAfterStart);
                    });
                }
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
            Some("ad") => self.ad = msg.get("on").and_then(|v| v.as_bool()).unwrap_or(false),
            Some("ended") => {
                if let Some((_, i)) = self.queue.as_ref() {
                    let next = i + 1;
                    self.play_queue_index(next);
                }
            }
            Some("stuck") if self.hidden || self.minimized => {
                // 숨긴 페이지가 곡 끝에서 다음 곡으로 못 넘어감 → 3초만 렌더링을 켠다 (기존판 holdYoutubeRendering)
                unsafe {
                    let _ = self.webview.controller().SetIsVisible(true);
                }
                let p = self.proxy.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(3));
                    let _ = p.send_event(UserEvent::Unstick);
                });
            }
            _ => {}
        }
    }

    fn on_page_loaded(&mut self) {
        self.cmd("audioOnly", Value::from(self.store.audio_only()));
        self.cmd("customQueue", Value::from(self.queue.is_some()));
        if self.force_play_on_load {
            self.force_play_on_load = false;
            self.cmd("forcePlay", Value::Null);
        }
    }

    fn run_action(&mut self, a: Action) -> bool {
        match a {
            Action::PlayPause => self.cmd("playPause", Value::Null),
            Action::Next => match self.queue.as_ref() {
                Some((_, i)) => {
                    let n = i + 1;
                    self.play_queue_index(n)
                }
                None => self.cmd("next", Value::Null),
            },
            Action::Prev => match self.queue.as_ref() {
                Some((songs, i)) => {
                    let n = (i + songs.len() - 1) % songs.len().max(1);
                    self.play_queue_index(n)
                }
                None => self.cmd("prev", Value::Null),
            },
            Action::ToggleFavorite => {
                if !self.current.video_id.is_empty() {
                    self.store.toggle_favorite(&self.current, &self.thumbnail);
                    self.rebuild_menu();
                }
            }
            Action::Open(url) => self.navigate(&url),
            Action::PlayPlaylist(id) => {
                if let Some(pl) = self.store.playlists().into_iter().find(|p| p.id == id) {
                    if !pl.songs.is_empty() {
                        self.queue = Some((pl.songs, 0));
                        self.play_queue_index(0);
                        self.rebuild_menu();
                    }
                }
            }
            Action::StopQueue => {
                self.queue = None;
                self.cmd("customQueue", Value::Bool(false));
                self.rebuild_menu();
            }
            Action::AudioOnly => {
                let on = !self.store.audio_only();
                self.store.set_audio_only(on);
                self.cmd("audioOnly", Value::Bool(on));
                self.rebuild_menu();
            }
            Action::ShowWindow => self.show_window(),
            Action::Quit => {
                self.save_position();
                return true;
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
            let _ = pls.append(&MenuItem::new("(없음 — 기존판에서 이관)", false, None));
        }
        for p in &lists {
            let _ = pls.append(&add(MenuItem::new(truncate(&format!("{} ({}곡) 재생", p.name, p.songs.len()), 38), true, None), Action::PlayPlaylist(p.id.clone())));
        }
        if self.queue.is_some() {
            let _ = pls.append(&PredefinedMenuItem::separator());
            let _ = pls.append(&add(MenuItem::new("큐 재생 끄기", true, None), Action::StopQueue));
        }
        let _ = menu.append(&pls);
        let _ = menu.append(&PredefinedMenuItem::separator());

        let audio = CheckMenuItem::new("음악 전용 모드 (영상 최저 화질)", true, self.store.audio_only(), None);
        actions.insert(audio.id().clone(), Action::AudioOnly);
        let _ = menu.append(&audio);
        let mut add = |item: MenuItem, a: Action| {
            actions.insert(item.id().clone(), a);
            item
        };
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
        // windows_subsystem=windows라 콘솔 출력은 안 보일 수 있다 → 제목 표시줄/README로 확인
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

    let (rgba, w, h) = load_icon();
    // 측정용: YTLITE_INNER=1280x684 (기존판 YouTube 뷰 = 1280x720 창 - 36px 타이틀바와 같은 크기)
    let (iw, ih) = std::env::var("YTLITE_INNER").ok()
        .and_then(|s| s.split_once('x').and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))))
        .unwrap_or((1280.0, 720.0));
    let window = WindowBuilder::new()
        .with_title(TITLE)
        .with_inner_size(LogicalSize::new(iw, ih))
        .with_window_icon(WindowIcon::from_rgba(rgba.clone(), w, h).ok())
        .build(&event_loop)
        .expect("window");

    // 시작 위치: 환경 변수 > 마지막 재생 곡(자동 재생) > 홈. 기존판의 '재생 복원'과 같은 동작
    // 재생 위치도 복원: config.lastPosition이 마지막 곡과 같으면 &t=초
    let start_url = std::env::var("YTLITE_START_URL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| {
        let Some(last) = store.history_songs().into_iter().next() else { return HOME_URL.to_string() };
        let lp = &store.config["lastPosition"];
        let t = match (lp["videoId"].as_str(), lp["time"].as_f64()) {
            (Some(v), Some(t)) if v == last.video_id && t > 5.0 => format!("&t={}s", t as u64),
            _ => String::new(),
        };
        format!("{}&autoplay=1{t}", last.url)
    });

    // WebView2(Chromium)도 페이지의 mediaSession으로 자체 SMTC 세션을 만든다(런타임 158에서 실측) → 우리 SMTC와 겹치므로
    // SMTC를 붙일 때는 HardwareMediaKeyHandling을 꺼서 세션을 하나로 만든다(우리 쪽은 커스텀 큐 순서로 다음/이전 처리)
    let use_smtc = std::env::var_os("YTLITE_NO_SMTC").is_none();
    let mut browser_args = String::from("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection");
    if use_smtc {
        browser_args.push_str(",HardwareMediaKeyHandling");
    }
    browser_args.push_str(" --autoplay-policy=no-user-gesture-required");
    if let Ok(port) = std::env::var("YTLITE_DEBUG_PORT") {
        browser_args.push_str(&format!(" --remote-debugging-port={port}"));
    }

    let mut ctx = WebContext::new(Some(data::profile_dir()));
    let script = INJECT_JS
        .replace("__AUDIO_ONLY__", if store.audio_only() { "true" } else { "false" })
        .replace("__CUSTOM_QUEUE__", "false");
    let p_ipc = proxy.clone();
    let p_load = proxy.clone();
    let webview = WebViewBuilder::new_with_web_context(&mut ctx)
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
        .with_new_window_req_handler(|_url, _features| wry::NewWindowResponse::Deny)
        .with_additional_browser_args(browser_args)
        .with_autoplay(true)
        .with_devtools(cfg!(debug_assertions))
        .with_background_color((15, 15, 15, 255))
        .build(&window)
        .expect("webview (WebView2 런타임 필요)");

    let tray = TrayIconBuilder::new()
        .with_tooltip(TITLE)
        .with_icon(tray_icon::Icon::from_rgba(rgba, w, h).expect("tray icon"))
        .with_menu_on_left_click(false)
        .build()
        .expect("tray");

    let mut app = App {
        window,
        webview,
        tray,
        store,
        proxy,
        actions: HashMap::new(),
        current: Song::default(),
        thumbnail: String::new(),
        playing: false,
        ad: false,
        hidden: false,
        minimized: false,
        queue: None,
        force_play_on_load: false,
        start_in_tray,
        low_memory_when_hidden: std::env::var_os("YTLITE_NO_LOWMEM").is_none(),
        smtc: None,
        last_pos: (String::new(), 0.0),
        last_pos_saved: std::time::Instant::now(),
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
    app.rebuild_menu();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {}
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => app.hide_to_tray(),
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => {
                let min = app.window.is_minimized();
                if min && !app.minimized {
                    app.minimized = true;
                    if !app.current.title.is_empty() {
                        // 기존판과 같이: 곡이 있으면 최소화 = 트레이로
                        app.hide_to_tray();
                    } else {
                        let _ = app.webview.set_visible(false);
                    }
                } else if !min && app.minimized && !app.hidden {
                    app.minimized = false;
                    let _ = app.webview.set_visible(true);
                }
            }
            Event::UserEvent(UserEvent::Ipc(s)) => app.on_ipc(&s),
            Event::UserEvent(UserEvent::PageLoaded) => app.on_page_loaded(),
            Event::UserEvent(UserEvent::HideAfterStart) => app.hide_to_tray(),
            Event::UserEvent(UserEvent::Media(b)) => {
                use smtc::MediaButton as B;
                match b {
                    B::Play => app.cmd("play", Value::Null),
                    B::Pause => app.cmd("pause", Value::Null),
                    B::Next => { app.run_action(Action::Next); }
                    B::Prev => { app.run_action(Action::Prev); }
                }
            }
            Event::UserEvent(UserEvent::Unstick) => {
                if app.hidden || app.minimized {
                    unsafe {
                        let _ = app.webview.controller().SetIsVisible(false);
                    }
                }
            }
            Event::UserEvent(UserEvent::Tray(TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. })) => {
                if app.hidden || app.minimized { app.show_window() } else { app.hide_to_tray() }
            }
            Event::UserEvent(UserEvent::Menu(e)) => {
                if let Some(a) = app.actions.get(e.id()).cloned() {
                    if app.run_action(a) {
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
