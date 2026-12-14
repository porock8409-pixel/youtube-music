//! 미니 플레이어·가사 팝업 창 — 기존판 renderer/mini-player.html, renderer/mini-lyrics-popup.html의 사본(rust-lite/ui/,
//! 0.3.0에서 마퀴는 마우스를 올렸을 때만·외부 문자열 이스케이프로 고침)을 두 번째·세 번째 WebView에 띄운다. 같은 WebView2 환경(같은 프로필·같은 인자)을 써서
//! 브라우저·GPU 프로세스는 YouTube 창과 공유하고, 렌더러만 늘어난다.
//! 창은 필요할 때 만들고 숨길 때 없앤다 (숨긴 WebView를 남겨 두면 렌더러 메모리를 계속 쥔다).

use std::borrow::Cow;
use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event_loop::{EventLoopProxy, EventLoopWindowTarget};
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Window, WindowBuilder};
use wry::http::Response;
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};

const MINI_HTML: &str = include_str!("../ui/mini-player.html");
const POPUP_HTML: &str = include_str!("../ui/mini-lyrics-popup.html");
const BRIDGE_JS: &str = include_str!("bridge.js");

/// 기존판 MINI_SIZES, 가사 팝업 360×320 (DIP)
pub const MINI_COMPACT: (f64, f64) = (360.0, 72.0);
pub const MINI_EXPANDED: (f64, f64) = (360.0, 300.0);
pub const POPUP: (f64, f64) = (360.0, 320.0);
pub const MARGIN: f64 = 12.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Mini,
    Popup,
}

pub struct UiWin {
    pub window: Window,
    pub webview: WebView,

}

impl UiWin {
    pub fn emit(&self, ch: &str, data: &serde_json::Value) {
        let _ = self.webview.evaluate_script(&format!("window.__ui&&window.__ui.emit({},{})", serde_json::Value::from(ch), data));
    }
    pub fn resolve(&self, id: u64, data: &serde_json::Value) {
        let _ = self.webview.evaluate_script(&format!("window.__ui&&window.__ui.resolve({id},{data})"));
    }
    pub fn hwnd(&self) -> isize {
        self.window.hwnd()
    }
    pub fn scale(&self) -> f64 {
        self.window.scale_factor()
    }
    pub fn pos(&self) -> (i32, i32) {
        self.window.outer_position().map(|p| (p.x, p.y)).unwrap_or((0, 0))
    }
    pub fn size_px(&self) -> (i32, i32) {
        let s = self.window.outer_size();
        (s.width as i32, s.height as i32)
    }
    pub fn set_pos(&self, x: i32, y: i32) {
        self.window.set_outer_position(PhysicalPosition::new(x, y));
    }
}

/// 모니터 작업 영역(작업 표시줄 제외, 물리 픽셀). hwnd가 있으면 그 창의 모니터, 없으면 마우스가 있는 모니터
pub fn work_area(hwnd: Option<isize>) -> (i32, i32, i32, i32) {
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow};
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    unsafe {
        let mon = match hwnd {
            Some(h) => MonitorFromWindow(HWND(h as _), MONITOR_DEFAULTTONEAREST),
            None => {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST)
            }
        };
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            let r = mi.rcWork;
            return (r.left, r.top, r.right - r.left, r.bottom - r.top);
        }
    }
    (0, 0, 1920, 1040)
}

/// 기존판 getWidgetPosition: 설정한 모서리 + 여백 12
pub fn corner_pos(area: (i32, i32, i32, i32), size: (i32, i32), corner: &str, scale: f64) -> (i32, i32) {
    let m = (MARGIN * scale).round() as i32;
    let (ax, ay, aw, ah) = area;
    let x = if corner.contains("right") { ax + aw - size.0 - m } else { ax + m };
    let y = if corner.contains("bottom") { ay + ah - size.1 - m } else { ay + m };
    (x, y)
}

pub fn build<T: 'static>(
    target: &EventLoopWindowTarget<T>,
    ctx: &mut WebContext,
    kind: Kind,
    size: (f64, f64),
    browser_args: &str,
    proxy: EventLoopProxy<T>,
    to_event: fn(Kind, String) -> T,
) -> Option<UiWin> {
    let (rgba, w, h) = crate::load_icon();
    let window = WindowBuilder::new()
        .with_title(if kind == Kind::Mini { "YouTube Music Lite 미니 플레이어" } else { "YouTube Music Lite 가사" })
        .with_inner_size(LogicalSize::new(size.0, size.1))
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_maximizable(false)
        .with_minimizable(false)
        .with_visible(false)
        .with_skip_taskbar(true)
        .with_undecorated_shadow(false)
        .with_window_icon(tao::window::Icon::from_rgba(rgba, w, h).ok())
        .build(target)
        .ok()?;
    let page = if kind == Kind::Mini { "mini.html" } else { "popup.html" };
    let webview = crate::common_webview(WebViewBuilder::new_with_web_context(ctx), browser_args)
        .with_url(format!("http://ytl.localhost/{page}"))
        .with_custom_protocol("ytl".into(), |_id, req| {
            let body: &'static str = match req.uri().path() {
                "/mini.html" => MINI_HTML,
                "/popup.html" => POPUP_HTML,
                _ => "",
            };
            Response::builder()
                .status(if body.is_empty() { 404 } else { 200 })
                .header("Content-Type", "text/html; charset=utf-8")
                .body(Cow::Borrowed(body.as_bytes()))
                .unwrap()
        })
        .with_initialization_script_for_main_only(BRIDGE_JS, true)
        .with_ipc_handler(move |req| {
            let _ = proxy.send_event(to_event(kind, req.body().clone()));
        })
        .with_navigation_handler(|url| url.starts_with("http://ytl.localhost/"))
        .with_transparent(true)
        // Ctrl+휠은 기존판처럼 투명도 조절에 쓴다 → WebView 확대/축소 끔
        .with_hotkeys_zoom(false)
        .with_browser_accelerator_keys(false)
        .build(&window)
        .ok()?;
    Some(UiWin { window, webview })
}

/// 클립보드에 글자 쓰기 (미니 플레이어 우클릭 메뉴 "곡 링크/제목 복사")
pub fn set_clipboard(text: &str) {
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            let p = GlobalLock(h) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                let _ = GlobalUnlock(h);
                let _ = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(h.0)));
            } else {
                let _ = windows::Win32::Foundation::GlobalFree(Some(HGLOBAL(h.0)));
            }
        }
        let _ = CloseClipboard();
    }
}
