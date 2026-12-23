//! Where Windows shows Ciel outside its window: media keys, the tray and the buttons on
//! the taskbar preview. All of these belong to the window's thread.

pub mod media;
pub mod screen;
pub mod shortcut;
pub mod taskbar;
pub mod tray;

/// Something pressed there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    /// The tray icon, or its message.
    Open,
    /// The tray icon's other button.
    Menu,
    Shuffle,
    Previous,
    PlayPause,
    Play,
    Pause,
    Next,
    Repeat,
    /// To this second of the song.
    Seek(f64),
    /// Windows' tray is new, and so are the pictures it needs.
    TrayLost,
}

/// A square picture: its width, and its red, green, blue and alpha, not premultiplied.
#[derive(Clone)]
pub struct Picture {
    pub width: i32,
    pub rgba: Vec<u8>,
}

impl Picture {
    /// Kept until Ciel closes, as Windows goes on using it.
    fn icon(&self) -> Option<windows_sys::Win32::UI::WindowsAndMessaging::HICON> {
        use windows_sys::Win32::{
            Graphics::Gdi::{CreateBitmap, DeleteObject},
            UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO},
        };
        let size = usize::try_from(self.width).ok()?;
        if self.width == 0 || self.rgba.len() != size * size * 4 {
            return None;
        }
        // Windows wants blue first. Alpha already marks transparency, so the mask is all
        // zeros.
        let swap = |p: &[u8; 4]| [p[2], p[1], p[0], p[3]];
        let pixels: Vec<u8> = self.rgba.as_chunks::<4>().0.iter().flat_map(swap).collect();
        let mask = vec![0u8; size.div_ceil(16) * 2 * size];
        // SAFETY: both buffers are as large as the sizes given, and Windows copies them.
        let icon = unsafe {
            let color = CreateBitmap(self.width, self.width, 1, 32, pixels.as_ptr().cast());
            let mask = CreateBitmap(self.width, self.width, 1, 1, mask.as_ptr().cast());
            let icon = CreateIconIndirect(&ICONINFO {
                fIcon: 1,
                hbmMask: mask,
                hbmColor: color,
                ..Default::default()
            });
            DeleteObject(color);
            DeleteObject(mask);
            icon
        };
        (!icon.is_null()).then_some(icon)
    }
}

/// Copies text into one of Windows' fixed places, cut off so it still ends in a zero.
fn fill(place: &mut [u16], text: &str) {
    let room = place.len() - 1;
    place.fill(0);
    for (to, from) in place[..room].iter_mut().zip(text.encode_utf16()) {
        *to = from;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_an_icon_and_cuts_long_text() {
        let white = |width: i32| Picture {
            width,
            rgba: vec![255; (width * width * 4) as usize],
        };
        assert!(white(20).icon().is_some());
        let broken = Picture {
            width: 20,
            rgba: vec![0; 3],
        };
        assert!(broken.icon().is_none());
        let mut place = [7u16; 4];
        fill(&mut place, "Ciel");
        assert_eq!(place, [67, 105, 101, 0]);
    }
}
