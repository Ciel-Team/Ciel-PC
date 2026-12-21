//! Puts a picture on the clipboard, to paste anywhere: how the Replay story shares.

use anyhow::{Result, bail};
use windows_sys::Win32::{
    Foundation::GlobalFree,
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        Ole::CF_DIB,
    },
};

const HEADER: usize = 40;

/// The picture as Windows keeps one: a header, then rows from the bottom up in blue,
/// green, red and alpha order.
pub fn device_independent(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + rgba.len());
    for value in [HEADER as u32, width, height] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bits a pixel
    out.extend_from_slice(&[0; 24]); // uncompressed, and the sizes and colours left out
    let row = width as usize * 4;
    for line in rgba.chunks_exact(row).rev() {
        for [r, g, b, a] in line.as_chunks::<4>().0 {
            out.extend_from_slice(&[*b, *g, *r, *a]);
        }
    }
    out
}

pub fn copy_image(width: u32, height: u32, rgba: &[u8]) -> Result<()> {
    let bytes = device_independent(width, height, rgba);
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if memory.is_null() {
            bail!("no memory for the picture");
        }
        let place = GlobalLock(memory).cast::<u8>();
        if place.is_null() {
            GlobalFree(memory);
            bail!("no memory for the picture");
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), place, bytes.len());
        GlobalUnlock(memory);
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            GlobalFree(memory);
            bail!("another app is using the clipboard");
        }
        EmptyClipboard();
        // Once taken, the clipboard owns the memory.
        let taken = !SetClipboardData(u32::from(CF_DIB), memory).is_null();
        CloseClipboard();
        if !taken {
            GlobalFree(memory);
            bail!("the clipboard didn't take the picture");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_go_bottom_up_in_blue_green_red() {
        let rgba = [1, 2, 3, 4, 5, 6, 7, 8];
        let out = device_independent(1, 2, &rgba);
        assert_eq!(out.len(), HEADER + 8);
        assert_eq!(&out[HEADER..], &[7, 6, 5, 8, 3, 2, 1, 4]);
    }
}
