//! Music videos on a Mac, decoded by AVFoundation one picture at a time: the same
//! `Video` and `Frame` as Windows' Media Foundation gives, from a saved MP4.
//!
//! shortcut: written away from a Mac and not yet built on one; check it on the first Mac build.

use std::{ffi::c_void, ptr};

use anyhow::{Context, Result, bail, ensure};
use objc2::{
    Encode, Encoding, RefEncode, class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_foundation::{NSArray, NSString, NSURL};

/// One picture, in RGBA, and the second of the video it belongs at.
pub struct Frame {
    pub at: f64,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

pub struct Video {
    asset: Retained<AnyObject>,
    track: Retained<AnyObject>,
    reader: Retained<AnyObject>,
    output: Retained<AnyObject>,
}

impl Video {
    /// Opens a saved video. Call it on the thread that will read it.
    pub fn open(path: &str) -> Result<Self> {
        autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            let none: *const AnyObject = ptr::null();
            // SAFETY: plain AVFoundation calls with the arguments they document.
            let asset: Option<Retained<AnyObject>> =
                unsafe { msg_send![class!(AVURLAsset), URLAssetWithURL: &*url, options: none] };
            let asset = asset.context("AVFoundation couldn’t open the video")?;
            // AVMediaTypeVideo.
            let video = NSString::from_str("vide");
            let tracks: Retained<NSArray<AnyObject>> =
                unsafe { msg_send![&*asset, tracksWithMediaType: &*video] };
            let track = tracks.firstObject().context("the file has no video")?;
            let (reader, output) = start(&asset, &track, 0.0)?;
            Ok(Self {
                asset,
                track,
                reader,
                output,
            })
        })
    }

    /// The next picture from `from` seconds on, or none at the end. Those before it are
    /// passed over without copying them.
    pub fn read(&mut self, from: f64) -> Result<Option<Frame>> {
        loop {
            let next = autoreleasepool(|_| -> Result<Option<Option<Frame>>> {
                // SAFETY: a "copy" call: the sample is ours, released below exactly once.
                let sample: *mut Sample = unsafe { msg_send![&*self.output, copyNextSampleBuffer] };
                if sample.is_null() {
                    // 3 is AVAssetReaderStatusFailed; the end otherwise.
                    let status: isize = unsafe { msg_send![&*self.reader, status] };
                    ensure!(status != 3, "AVFoundation stopped reading the video");
                    return Ok(None);
                }
                let frame = unsafe { picture(sample, from) };
                unsafe { CFRelease(sample.cast()) };
                Ok(Some(frame))
            })?;
            match next {
                None => return Ok(None),
                Some(Some(frame)) => return Ok(Some(frame)),
                // Before `from`, or a sample with no picture: the next one goes on.
                Some(None) => {}
            }
        }
    }

    /// Jumps to a second of the video; the next picture read is from about there. A reader
    /// only goes forwards, so a new one starts there.
    pub fn seek(&mut self, seconds: f64) -> Result<()> {
        autoreleasepool(|_| {
            unsafe {
                let _: () = msg_send![&*self.reader, cancelReading];
            }
            let (reader, output) = start(&self.asset, &self.track, seconds.max(0.0))?;
            (self.reader, self.output) = (reader, output);
            Ok(())
        })
    }
}

/// A reader of the video track from `from` seconds, giving BGRA pictures.
fn start(
    asset: &AnyObject,
    track: &AnyObject,
    from: f64,
) -> Result<(Retained<AnyObject>, Retained<AnyObject>)> {
    // SAFETY: plain AVFoundation calls with the arguments they document.
    unsafe {
        let reader: Option<Retained<AnyObject>> = msg_send![class!(AVAssetReader), assetReaderWithAsset: asset, error: ptr::null_mut::<*mut AnyObject>()];
        let Some(reader) = reader else {
            bail!("AVFoundation couldn’t read the video");
        };
        // kCVPixelBufferPixelFormatTypeKey is "PixelFormatType"; 'BGRA' is 32-bit BGRA.
        let key = NSString::from_str("PixelFormatType");
        let bgra: Retained<AnyObject> =
            msg_send![class!(NSNumber), numberWithUnsignedInt: 0x4247_5241u32];
        let settings: Retained<AnyObject> =
            msg_send![class!(NSDictionary), dictionaryWithObject: &*bgra, forKey: &*key];
        let output: Retained<AnyObject> = msg_send![
            class!(AVAssetReaderTrackOutput),
            assetReaderTrackOutputWithTrack: track,
            outputSettings: &*settings
        ];
        let _: () = msg_send![&*output, setAlwaysCopiesSampleData: false];
        let range = TimeRange {
            start: Time::seconds(from),
            duration: Time::FOREVER,
        };
        let _: () = msg_send![&*reader, setTimeRange: range];
        let fits: bool = msg_send![&*reader, canAddOutput: &*output];
        ensure!(fits, "AVFoundation can’t give this video as pictures");
        let _: () = msg_send![&*reader, addOutput: &*output];
        let started: bool = msg_send![&*reader, startReading];
        ensure!(started, "AVFoundation couldn’t start reading the video");
        Ok((reader, output))
    }
}

/// The sample's picture as RGBA, or none before `from` or when it holds none.
///
/// SAFETY: `sample` is a live CMSampleBuffer.
unsafe fn picture(sample: *mut Sample, from: f64) -> Option<Frame> {
    unsafe {
        let at = CMSampleBufferGetPresentationTimeStamp(sample).in_seconds();
        let image = CMSampleBufferGetImageBuffer(sample);
        if image.is_null() || at < from {
            return None;
        }
        // 1 is kCVPixelBufferLock_ReadOnly.
        if CVPixelBufferLockBaseAddress(image, 1) != 0 {
            return None;
        }
        let (width, height) = (CVPixelBufferGetWidth(image), CVPixelBufferGetHeight(image));
        let (first, pitch) = (
            CVPixelBufferGetBaseAddress(image).cast::<u8>(),
            CVPixelBufferGetBytesPerRow(image),
        );
        let row = width * 4;
        let mut pixels = Vec::with_capacity(row * height);
        if !first.is_null() {
            for y in 0..height {
                // SAFETY: the locked picture has `height` rows of `row` bytes, `pitch` apart.
                let line = std::slice::from_raw_parts(first.add(y * pitch), row);
                let rgba = line
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|[b, g, r, _]| [*r, *g, *b, 255]);
                pixels.extend(rgba);
            }
        }
        CVPixelBufferUnlockBaseAddress(image, 1);
        (!first.is_null()).then_some(Frame {
            at,
            width: width as u32,
            height: height as u32,
            pixels,
        })
    }
}

/// CoreMedia's CMTime: `value / timescale` seconds.
#[repr(C)]
#[derive(Clone, Copy)]
struct Time {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}

impl Time {
    /// kCMTimeFlags_Valid, then with kCMTimeFlags_PositiveInfinity.
    const FOREVER: Self = Self {
        value: 0,
        timescale: 0,
        flags: 1 | 4,
        epoch: 0,
    };

    fn seconds(seconds: f64) -> Self {
        Self {
            value: (seconds * 600.0) as i64,
            timescale: 600,
            flags: 1,
            epoch: 0,
        }
    }

    fn in_seconds(self) -> f64 {
        match self.timescale {
            0 => 0.0,
            scale => self.value as f64 / f64::from(scale),
        }
    }
}

// SAFETY: as CoreMedia lays them out, and as the Objective-C runtime names them.
unsafe impl Encode for Time {
    const ENCODING: Encoding = Encoding::Struct(
        "?",
        &[i64::ENCODING, i32::ENCODING, u32::ENCODING, i64::ENCODING],
    );
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TimeRange {
    start: Time,
    duration: Time,
}

// SAFETY: two CMTimes, as CoreMedia lays out CMTimeRange.
unsafe impl Encode for TimeRange {
    const ENCODING: Encoding = Encoding::Struct("?", &[Time::ENCODING, Time::ENCODING]);
}

/// A CMSampleBuffer, only ever behind a pointer.
#[repr(C)]
struct Sample {
    _private: [u8; 0],
}

// SAFETY: CMSampleBufferRef, as the Objective-C runtime names it.
unsafe impl RefEncode for Sample {
    const ENCODING_REF: Encoding =
        Encoding::Pointer(&Encoding::Struct("opaqueCMSampleBuffer", &[]));
}

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMSampleBufferGetPresentationTimeStamp(sample: *mut Sample) -> Time;
    fn CMSampleBufferGetImageBuffer(sample: *mut Sample) -> *mut c_void;
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    fn CVPixelBufferLockBaseAddress(image: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferUnlockBaseAddress(image: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferGetBaseAddress(image: *mut c_void) -> *mut c_void;
    fn CVPixelBufferGetBytesPerRow(image: *mut c_void) -> usize;
    fn CVPixelBufferGetWidth(image: *mut c_void) -> usize;
    fn CVPixelBufferGetHeight(image: *mut c_void) -> usize;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: *const c_void);
}
