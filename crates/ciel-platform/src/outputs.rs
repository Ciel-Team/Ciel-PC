//! The computer's audio outputs, as the exclusive output's picker lists them.

/// One output Windows has switched on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub default: bool,
    pub bluetooth: bool,
    /// Something plugged in rather than built in: a DAC, an optical or HDMI lead.
    pub external: bool,
    pub usb: bool,
}

/// Names that say a sound card outside the computer (`ClassifyExternal`).
#[cfg(windows)]
const EXTERNAL: [&str; 15] = [
    "dac",
    "usb",
    "external",
    "spdif",
    "optical",
    "coaxial",
    "hdmi",
    "displayport",
    "topping",
    "ifi",
    "fiio",
    "focusrite",
    "schiit",
    "smsl",
    "moondrop",
];
// Windows' kinds of endpoint.
#[cfg(windows)]
const LINE_LEVEL: u32 = 2;
#[cfg(windows)]
const HEADPHONES: u32 = 3;
#[cfg(windows)]
const DIGITAL: [u32; 3] = [7, 8, 9];

/// Sorts an output by its name, how it is attached and what Windows says it is.
#[cfg(windows)]
fn sorted(mut output: Output, attached: &str, kind: u32) -> Output {
    let (name, attached) = (output.name.to_lowercase(), attached.to_lowercase());
    output.bluetooth = attached.starts_with("bth")
        || attached.contains("bluetooth")
        || name.contains("bluetooth")
        || name.contains("hands-free ag");
    output.usb = attached.contains("usb");
    output.external = !output.bluetooth
        && (output.usb
            || kind == LINE_LEVEL
            || DIGITAL.contains(&kind)
            || EXTERNAL.iter().any(|word| name.contains(word))
            || (kind == HEADPHONES && !attached.contains("hdaudio")));
    output
}

/// Every output in use, or none where there is no exclusive output to point at one.
#[cfg(not(windows))]
pub fn outputs() -> Vec<Output> {
    Vec::new()
}

#[cfg(windows)]
#[allow(unsafe_code)] // Windows' list of devices is only reachable through it.
pub fn outputs() -> Vec<Output> {
    list().unwrap_or_default()
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn list() -> windows::core::Result<Vec<Output>> {
    use windows::Win32::{
        Devices::FunctionDiscovery::{PKEY_Device_EnumeratorName, PKEY_Device_FriendlyName},
        Media::Audio::*,
        System::Com::{
            CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
            STGM_READ,
        },
    };
    let id_of = |device: &IMMDevice| unsafe {
        let id = device.GetId()?;
        let said = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0.cast()));
        windows::core::Result::Ok(said)
    };
    unsafe {
        // Already set up on this thread is fine too.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let default = devices.GetDefaultAudioEndpoint(eRender, eConsole);
        let default = default
            .and_then(|device| id_of(&device))
            .unwrap_or_default();
        let all = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut found = Vec::new();
        for at in 0..all.GetCount()? {
            let device = all.Item(at)?;
            let id = id_of(&device)?;
            let store = device.OpenPropertyStore(STGM_READ)?;
            let text = |key| {
                let value = store.GetValue(key);
                value.map(|value| value.to_string()).unwrap_or_default()
            };
            let kind = store.GetValue(&PKEY_AudioEndpoint_FormFactor);
            let kind = kind.ok().and_then(|value| u32::try_from(&value).ok());
            let name = text(&PKEY_Device_FriendlyName);
            let output = Output {
                default: id == default,
                name: if name.is_empty() { id.clone() } else { name },
                id,
                ..Output::default()
            };
            found.push(sorted(
                output,
                &text(&PKEY_Device_EnumeratorName),
                kind.unwrap_or(u32::MAX),
            ));
        }
        Ok(found)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn tells_plugged_in_outputs_from_built_in_ones() {
        let output = |name: &str, attached: &str, kind| {
            let output = Output {
                name: name.into(),
                ..Output::default()
            };
            sorted(output, attached, kind)
        };
        let dac = output("Speakers (FiiO K5)", "USB", 1);
        assert!(dac.external && dac.usb && !dac.bluetooth);
        let built_in = output("Speakers (Realtek)", "HDAUDIO", 1);
        assert!(!built_in.external && !built_in.bluetooth);
        let buds = output("Headphones (Buds)", "BTHENUM", HEADPHONES);
        assert!(buds.bluetooth && !buds.external);
    }

    #[test]
    fn lists_without_failing() {
        for output in outputs() {
            assert!(!output.id.is_empty() && !output.name.is_empty());
        }
    }
}
