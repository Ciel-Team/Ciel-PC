//! Music videos, decoded by Windows itself (Media Foundation), one picture at a time.

use anyhow::{Context, Result};
use windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, StructuredStorage::PROPVARIANT},
    },
    core::{GUID, HSTRING, Interface},
};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// One picture, in RGBA, and the second of the video it belongs at.
pub struct Frame {
    pub at: f64,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

pub struct Video {
    reader: IMFSourceReader,
    size: Size,
}

/// The picture inside what Windows decodes, whose rows may go on past its right edge.
#[derive(Clone, Copy)]
struct Size {
    width: u32,
    height: u32,
    row: u32,
}

impl Size {
    fn of(reader: &IMFSourceReader) -> Result<Self> {
        unsafe {
            let kind = reader.GetCurrentMediaType(VIDEO)?;
            let size = kind.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (row, height) = ((size >> 32) as u32, size as u32);
            // Where the picture starts, four bytes each way, then its width and height.
            let mut seen = [0u8; 16];
            let part = match kind.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut seen, None) {
                Ok(()) => |at: usize| u32::from_le_bytes([0, 1, 2, 3].map(|i| seen[at + i])),
                Err(_) => {
                    return Ok(Self {
                        width: row,
                        height,
                        row,
                    });
                }
            };
            Ok(Self {
                width: part(8).clamp(1, row),
                height: part(12).clamp(1, height),
                row,
            })
        }
    }
}

impl Video {
    /// Opens a video on the internet. Call it on the thread that will read it.
    pub fn open(url: &str) -> Result<Self> {
        unsafe {
            // Already started on this thread is fine too.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL).context("Media Foundation didn’t start")?;
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 2)?;
            let attributes = attributes.context("no attributes")?;
            // Lets the reader turn H.264 into plain pixels, on the graphics card where it can.
            attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            attributes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(url), &attributes)
                .context("Windows couldn’t open the video")?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(VIDEO, true)?;
            let wanted = MFCreateMediaType()?;
            wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            reader.SetCurrentMediaType(VIDEO, None, &wanted)?;
            let size = Size::of(&reader)?;
            Ok(Self { reader, size })
        }
    }

    /// The next picture from `from` seconds on, or none at the end. Those before it are passed
    /// over without copying them, which is most of the work.
    pub fn read(&mut self, from: f64) -> Result<Option<Frame>> {
        loop {
            if let Some((at, sample)) = self.decode()? {
                let at = at as f64 / 1e7;
                // A gap in the stream has no sample; the next one goes on.
                if let Some(sample) = sample.filter(|_| at >= from) {
                    return Ok(Some(self.frame(at, &sample)?));
                }
            } else {
                return Ok(None);
            }
        }
    }

    /// When the next sample belongs, and the sample; nothing at the end.
    fn decode(&mut self) -> Result<Option<(i64, Option<IMFSample>)>> {
        unsafe {
            let (mut flags, mut at, mut sample) = (0u32, 0i64, None::<IMFSample>);
            self.reader.ReadSample(
                VIDEO,
                0,
                None,
                Some(&mut flags),
                Some(&mut at),
                Some(&mut sample),
            )?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(None);
            }
            // The decoder only knows its real size once it has seen a picture.
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                self.size = Size::of(&self.reader)?;
            }
            Ok(Some((at, sample)))
        }
    }

    fn frame(&self, at: f64, sample: &IMFSample) -> Result<Frame> {
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer()?;
            let pixels = match buffer.cast::<IMF2DBuffer>() {
                Ok(flat) => {
                    let (mut first, mut pitch) = (std::ptr::null_mut(), 0i32);
                    flat.Lock2D(&mut first, &mut pitch)?;
                    let pixels = self.copy(first, pitch as isize);
                    flat.Unlock2D()?;
                    pixels
                }
                Err(_) => {
                    let mut start = std::ptr::null_mut();
                    buffer.Lock(&mut start, None, None)?;
                    let pixels = self.copy(start, self.size.row as isize * 4);
                    buffer.Unlock()?;
                    pixels
                }
            };
            Ok(Frame {
                at,
                width: self.size.width,
                height: self.size.height,
                pixels,
            })
        }
    }

    /// Jumps to a second of the video; the next picture read is from about there.
    pub fn seek(&mut self, seconds: f64) -> Result<()> {
        let at = PROPVARIANT::from((seconds.max(0.0) * 1e7) as i64);
        unsafe { Ok(self.reader.SetCurrentPosition(&GUID::zeroed(), &at)?) }
    }

    /// Windows gives BGRX rows `pitch` bytes apart; the screen wants RGBA.
    unsafe fn copy(&self, first: *mut u8, pitch: isize) -> Vec<u8> {
        let row = self.size.width as usize * 4;
        let mut pixels = Vec::with_capacity(row * self.size.height as usize);
        for y in 0..self.size.height as isize {
            // SAFETY: Windows holds `height` rows of at least `row` bytes, `pitch` apart.
            let line = unsafe { std::slice::from_raw_parts(first.offset(y * pitch), row) };
            pixels.extend(
                line.as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|[b, g, r, _]| [*r, *g, *b, 255]),
            );
        }
        pixels
    }
}
