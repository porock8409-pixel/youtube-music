//! Windows 미디어 컨트롤(SMTC) 연결: 하드웨어 미디어 키, 볼륨 오버레이/잠금 화면의 재생 컨트롤과 곡 정보.
//! 기존판에는 명시 코드가 없다(Chromium 기본 동작에 의존). 여기서는 앱 창(HWND)에 SMTC를 직접 붙인다.
//! 버튼 이벤트는 WinRT 스레드에서 오므로 이벤트 루프 프록시로 넘긴다.

use windows::Foundation::{TypedEventHandler, Uri};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton,
    SystemMediaTransportControlsButtonPressedEventArgs,
};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::{HSTRING, Ref, factory};

#[derive(Clone, Copy, Debug)]
pub enum MediaButton {
    Play,
    Pause,
    Next,
    Prev,
}

pub struct Smtc {
    controls: SystemMediaTransportControls,
}

impl Smtc {
    pub fn attach(hwnd: isize, on_button: impl Fn(MediaButton) + Send + 'static) -> windows::core::Result<Smtc> {
        let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(HWND(hwnd as _))? };
        controls.SetIsEnabled(true)?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsNextEnabled(true)?;
        controls.SetIsPreviousEnabled(true)?;
        controls.ButtonPressed(&TypedEventHandler::new(
            move |_: Ref<SystemMediaTransportControls>, args: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
                if let Some(a) = args.as_ref() {
                    let b = match a.Button()? {
                        SystemMediaTransportControlsButton::Play => Some(MediaButton::Play),
                        SystemMediaTransportControlsButton::Pause => Some(MediaButton::Pause),
                        SystemMediaTransportControlsButton::Next => Some(MediaButton::Next),
                        SystemMediaTransportControlsButton::Previous => Some(MediaButton::Prev),
                        _ => None,
                    };
                    if let Some(b) = b {
                        on_button(b);
                    }
                }
                Ok(())
            },
        ))?;
        Ok(Smtc { controls })
    }

    pub fn set_metadata(&self, title: &str, artist: &str, thumbnail: &str) -> windows::core::Result<()> {
        let du = self.controls.DisplayUpdater()?;
        du.SetType(MediaPlaybackType::Music)?;
        let mp = du.MusicProperties()?;
        mp.SetTitle(&HSTRING::from(title))?;
        mp.SetArtist(&HSTRING::from(artist))?;
        if !thumbnail.is_empty() {
            if let Ok(uri) = Uri::CreateUri(&HSTRING::from(thumbnail)) {
                du.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&uri)?)?;
            }
        }
        du.Update()
    }

    pub fn set_playing(&self, playing: bool) -> windows::core::Result<()> {
        self.controls.SetPlaybackStatus(if playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })
    }
}
