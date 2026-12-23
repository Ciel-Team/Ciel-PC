//! Windows exclusive audio output (WASAPI): Ciel uses the device alone, without Windows
//! mixing.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{SyncSender, sync_channel},
    },
    thread::{self, JoinHandle},
};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
        Media::Audio::*,
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            Threading::{
                AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW,
                WaitForSingleObject,
            },
        },
    },
    core::{GUID, HSTRING, w},
};

const EXTENSIBLE: u16 = 0xfffe;
const PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
const LEFT_AND_RIGHT: u32 = 0x3;
/// If the device does not ask for sound for this long, it is gone.
const PATIENCE_MS: u32 = 2000;

/// Fills interleaved stereo with sound from -1 to 1.
pub type Fill = Box<dyn FnMut(&mut [f32]) + Send>;

/// The picture the volume mixer shows for Ciel, in place of the one built into the program.
pub fn mixer_icon(icon: &Path) -> Result<()> {
    // SAFETY: COM calls on this thread; the path is copied during the call.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let sessions: IAudioSessionManager = device.Activate(CLSCTX_ALL, None)?;
        let session = sessions.GetAudioSessionControl(None, 0)?;
        session.SetIconPath(&HSTRING::from(icon), std::ptr::null())?;
        // Held while Ciel runs: a session nobody holds is dropped, and its picture with it.
        // shortcut: the output in use at the time; another one shows the built-in picture.
        std::mem::forget(session);
    }
    Ok(())
}

/// How each sample is written, best first.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sample {
    Float,
    /// Bits used, in a 32-bit box.
    Int32(u16),
    Int24,
    Int16,
}

impl Sample {
    const ALL: [Self; 5] = [
        Self::Float,
        Self::Int32(32),
        Self::Int32(24),
        Self::Int24,
        Self::Int16,
    ];

    fn bytes(self) -> usize {
        match self {
            Self::Float | Self::Int32(_) => 4,
            Self::Int24 => 3,
            Self::Int16 => 2,
        }
    }

    fn format(self, rate: u32) -> WAVEFORMATEXTENSIBLE {
        let bytes = self.bytes() as u16;
        let valid = match self {
            Self::Float => 32,
            Self::Int32(bits) => bits,
            Self::Int24 => 24,
            Self::Int16 => 16,
        };
        WAVEFORMATEXTENSIBLE {
            Format: WAVEFORMATEX {
                wFormatTag: EXTENSIBLE,
                nChannels: 2,
                nSamplesPerSec: rate,
                nAvgBytesPerSec: rate * u32::from(bytes) * 2,
                nBlockAlign: bytes * 2,
                wBitsPerSample: bytes * 8,
                cbSize: 22,
            },
            Samples: WAVEFORMATEXTENSIBLE_0 {
                wValidBitsPerSample: valid,
            },
            dwChannelMask: LEFT_AND_RIGHT,
            SubFormat: if self == Self::Float { FLOAT } else { PCM },
        }
    }

    fn write(self, sound: &[f32], out: &mut [u8]) {
        for (sample, out) in sound.iter().zip(out.chunks_exact_mut(self.bytes())) {
            let s = f64::from(sample.clamp(-1.0, 1.0));
            match self {
                Self::Float => out.copy_from_slice(&sample.to_le_bytes()),
                Self::Int32(bits) => {
                    let whole = (s * f64::from((1u32 << (bits - 1)) - 1)) as i32;
                    out.copy_from_slice(&(whole << (32 - bits)).to_le_bytes());
                }
                Self::Int24 => {
                    let whole = (s * 8_388_607.0) as i32;
                    out.copy_from_slice(&whole.to_le_bytes()[..3]);
                }
                Self::Int16 => out.copy_from_slice(&((s * 32767.0) as i16).to_le_bytes()),
            }
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Float => "32-bit float",
            Self::Int32(32) => "32-bit",
            Self::Int32(_) | Self::Int24 => "24-bit",
            Self::Int16 => "16-bit",
        }
    }
}

/// Sound keeps flowing to the device for as long as this is kept.
pub struct Exclusive {
    stop: Arc<AtomicBool>,
    lost: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// The device and the kind of sample, for the settings to show.
    pub described: String,
}

impl Exclusive {
    /// Opens the chosen device, else the computer's default one, at this rate, or says
    /// why it can't.
    pub fn open(rate: u32, wanted: Option<String>, fill: Fill) -> Result<Self> {
        let (stop, lost) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let (ready, answer) = sync_channel(1);
        let (stopping, losing) = (stop.clone(), lost.clone());
        let thread = thread::Builder::new()
            .name("exclusive output".into())
            .spawn(move || run(rate, wanted.as_deref(), fill, &ready, &stopping, &losing))?;
        let described = answer.recv().context("the exclusive output stopped")??;
        Ok(Self {
            stop,
            lost,
            thread: Some(thread),
            described,
        })
    }

    /// The device went away or another program took it.
    pub fn lost(&self) -> bool {
        self.lost.load(Relaxed)
    }
}

impl Drop for Exclusive {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Opened {
    client: IAudioClient,
    render: IAudioRenderClient,
    event: HANDLE,
    frames: u32,
    sample: Sample,
    name: String,
}

fn run(
    rate: u32,
    wanted: Option<&str>,
    mut fill: Fill,
    ready: &SyncSender<Result<String>>,
    stop: &AtomicBool,
    lost: &AtomicBool,
) {
    let opened = match open(rate, wanted) {
        Ok(opened) => opened,
        Err(problem) => {
            let _ = ready.send(Err(problem));
            return;
        }
    };
    let _ = ready.send(Ok(format!(
        "{} · {} / {} kHz",
        opened.name,
        opened.sample.name(),
        rate / 1000
    )));
    // Ahead of whatever else is busy: the device keeps no sound in reserve, so a block
    // that comes late crackles.
    let mut task = 0;
    // SAFETY: the name is a constant, and `task` outlives the call.
    let ahead = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task) };
    let flowed = flow(&opened, &mut fill, stop);
    if flowed.is_err() && !stop.load(Relaxed) {
        lost.store(true, Relaxed);
    }
    unsafe {
        if let Ok(handle) = ahead {
            let _ = AvRevertMmThreadCharacteristics(handle);
        }
        let _ = opened.client.Stop();
        let _ = CloseHandle(opened.event);
    }
}

fn open(rate: u32, wanted: Option<&str>) -> Result<Opened> {
    unsafe {
        // Already set up on this thread is fine too.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = match wanted {
            Some(id) => devices
                .GetDevice(&HSTRING::from(id))
                .context("the chosen output isn’t connected")?,
            None => devices.GetDefaultAudioEndpoint(eRender, eConsole)?,
        };
        let name = device_name(&device);
        let mut client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let sample = Sample::ALL
            .into_iter()
            .find(|sample| {
                let format = sample.format(rate);
                let asked = client.IsFormatSupported(
                    AUDCLNT_SHAREMODE_EXCLUSIVE,
                    &raw const format.Format,
                    None,
                );
                asked.is_ok()
            })
            .with_context(|| {
                format!("{name} doesn’t take {} kHz stereo on its own", rate / 1000)
            })?;
        let format = sample.format(rate);
        let mut period = 0;
        client.GetDevicePeriod(Some(&mut period), None)?;
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
        let first = client.Initialize(
            AUDCLNT_SHAREMODE_EXCLUSIVE,
            flags,
            period,
            period,
            &raw const format.Format,
            None,
        );
        if let Err(error) = first {
            if error.code() != AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED {
                bail!(refusal(error.code(), &name));
            }
            // The device wants a whole number of its own blocks: ask again for that.
            let frames = client.GetBufferSize()?;
            period = (10_000_000.0 * f64::from(frames) / f64::from(rate)).round() as i64;
            client = device.Activate(CLSCTX_ALL, None)?;
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_EXCLUSIVE,
                    flags,
                    period,
                    period,
                    &raw const format.Format,
                    None,
                )
                .map_err(|error| anyhow::anyhow!(refusal(error.code(), &name)))?;
        }
        let event = CreateEventW(None, false, false, None)?;
        client.SetEventHandle(event)?;
        let render: IAudioRenderClient = client.GetService()?;
        let frames = client.GetBufferSize()?;
        // Silence first, so the device has something the moment it starts.
        let buffer = render.GetBuffer(frames)?;
        std::ptr::write_bytes(buffer, 0, frames as usize * sample.bytes() * 2);
        render.ReleaseBuffer(frames, 0)?;
        client.Start()?;
        Ok(Opened {
            client,
            render,
            event,
            frames,
            sample,
            name,
        })
    }
}

fn flow(opened: &Opened, fill: &mut Fill, stop: &AtomicBool) -> Result<()> {
    let frames = opened.frames as usize;
    let mut sound = vec![0.0f32; frames * 2];
    while !stop.load(Relaxed) {
        unsafe {
            if WaitForSingleObject(opened.event, PATIENCE_MS) != WAIT_OBJECT_0 {
                bail!("the device stopped asking for sound");
            }
            fill(&mut sound);
            let buffer = opened.render.GetBuffer(opened.frames)?;
            let out = std::slice::from_raw_parts_mut(buffer, frames * opened.sample.bytes() * 2);
            opened.sample.write(&sound, out);
            opened.render.ReleaseBuffer(opened.frames, 0)?;
        }
    }
    Ok(())
}

fn refusal(code: windows::core::HRESULT, name: &str) -> String {
    match code {
        AUDCLNT_E_DEVICE_IN_USE => format!("Another app is using {name} on its own"),
        AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED => {
            format!("Windows doesn’t allow apps to use {name} on their own")
        }
        code => format!("{name} refused exclusive output ({code})"),
    }
}

fn device_name(device: &IMMDevice) -> String {
    use windows::Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName, System::Com::STGM_READ,
    };
    unsafe {
        let named = device
            .OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName));
        let name = named.map(|value| value.to_string()).unwrap_or_default();
        if name.is_empty() {
            "This device".into()
        } else {
            name
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_each_kind_of_sample() {
        let mut out = [0u8; 8];
        Sample::Int16.write(&[1.0, -1.0], &mut out[..4]);
        assert_eq!(&out[..4], &[0xff, 0x7f, 0x01, 0x80]);
        Sample::Int24.write(&[1.0], &mut out[..3]);
        assert_eq!(&out[..3], &[0xff, 0xff, 0x7f]);
        Sample::Int32(24).write(&[1.0], &mut out[..4]);
        assert_eq!(&out[..4], &[0x00, 0xff, 0xff, 0x7f]);
        Sample::Float.write(&[0.5], &mut out[..4]);
        assert_eq!(f32::from_le_bytes([out[0], out[1], out[2], out[3]]), 0.5);
    }

    /// Takes the computer's speakers for a second, so it only runs when asked.
    #[test]
    #[ignore = "uses the speakers"]
    fn opens_the_default_device() {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = calls.clone();
        let fill: Fill = Box::new(move |sound| {
            sound.fill(0.0);
            counted.fetch_add(1, Relaxed);
        });
        match Exclusive::open(48_000, None, fill) {
            Ok(output) => {
                println!("opened: {}", output.described);
                thread::sleep(std::time::Duration::from_secs(1));
                assert!(calls.load(Relaxed) > 10 && !output.lost());
            }
            Err(problem) => println!("refused, as Ciel then falls back: {problem:#}"),
        }
    }
}
