//! Windows' RFCOMM services (WinRT).

use std::{
    io::{self, Read, Write},
    sync::Arc,
    thread,
};

use ::windows::{
    Devices::{
        Bluetooth::{
            BluetoothCacheMode, BluetoothDevice,
            Rfcomm::{RfcommServiceId, RfcommServiceProvider},
        },
        Enumeration::DeviceInformation,
    },
    Foundation::TypedEventHandler,
    Networking::Sockets::{
        SocketProtectionLevel, StreamSocket, StreamSocketListener,
        StreamSocketListenerConnectionReceivedEventArgs,
    },
    Storage::Streams::{DataReader, DataWriter, InputStreamOptions},
    core::{GUID, Ref},
};
use anyhow::Result;

use super::Stream;

const PROTECTION: SocketProtectionLevel =
    SocketProtectionLevel::BluetoothEncryptionAllowNullAuthentication;

struct Line {
    socket: StreamSocket,
    reader: DataReader,
    writer: DataWriter,
}

impl Line {
    fn new(socket: StreamSocket) -> ::windows::core::Result<Self> {
        let reader = DataReader::CreateDataReader(&socket.InputStream()?)?;
        // Return whatever has arrived instead of waiting for the full length.
        reader.SetInputStreamOptions(InputStreamOptions::Partial)?;
        let writer = DataWriter::CreateDataWriter(&socket.OutputStream()?)?;
        Ok(Self {
            socket,
            reader,
            writer,
        })
    }
}

impl Read for Line {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let held = self.reader.UnconsumedBufferLength()?;
        if held == 0 {
            let asked = u32::try_from(into.len()).unwrap_or(u32::MAX);
            if self.reader.LoadAsync(asked)?.join()? == 0 {
                return Ok(0);
            }
        }
        let count = into
            .len()
            .min(self.reader.UnconsumedBufferLength()? as usize);
        self.reader.ReadBytes(&mut into[..count])?;
        Ok(count)
    }
}

impl Write for Line {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> {
        self.writer.WriteBytes(from)?;
        Ok(from.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.StoreAsync()?.join()?;
        Ok(())
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        let _ = self.socket.Close();
    }
}

/// Offers a service until dropped.
pub struct Listener {
    provider: RfcommServiceProvider,
    socket: StreamSocketListener,
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.provider.StopAdvertising();
        let _ = self.socket.Close();
    }
}

/// Lets paired devices connect to `service`, each line handed to `take` on its own thread.
pub fn listen(service: u128, take: impl Fn(Stream) + Send + Sync + 'static) -> Result<Listener> {
    let id = RfcommServiceId::FromUuid(GUID::from_u128(service))?;
    let provider = RfcommServiceProvider::CreateAsync(&id)?.join()?;
    let socket = StreamSocketListener::new()?;
    let take = Arc::new(take);
    socket.ConnectionReceived(&TypedEventHandler::new(
        move |_, received: Ref<'_, StreamSocketListenerConnectionReceivedEventArgs>| {
            if let Some(received) = received.as_ref() {
                let line = Line::new(received.Socket()?)?;
                let take = take.clone();
                thread::spawn(move || take(Box::new(line)));
            }
            Ok(())
        },
    ))?;
    let name = provider.ServiceId()?.AsString()?;
    socket
        .BindServiceNameWithProtectionLevelAsync(&name, PROTECTION)?
        .join()?;
    provider.StartAdvertising(&socket)?;
    Ok(Listener { provider, socket })
}

/// The first line to a paired device offering `service` that `wanted` accepts.
pub fn find(service: u128, mut wanted: impl FnMut(&mut Stream) -> bool) -> Result<Option<Stream>> {
    let id = RfcommServiceId::FromUuid(GUID::from_u128(service))?;
    let paired = BluetoothDevice::GetDeviceSelectorFromPairingState(true)?;
    for info in DeviceInformation::FindAllAsyncAqsFilter(&paired)?.join()? {
        let found = (|| -> ::windows::core::Result<Option<Stream>> {
            let device = BluetoothDevice::FromIdAsync(&info.Id()?)?.join()?;
            // Ask the device itself: Ciel may have been opened after the two were paired.
            let services = device
                .GetRfcommServicesForIdWithCacheModeAsync(&id, BluetoothCacheMode::Uncached)?
                .join()?;
            let Some(service) = services.Services()?.into_iter().next() else {
                return Ok(None);
            };
            let socket = StreamSocket::new()?;
            socket
                .ConnectWithProtectionLevelAsync(
                    &service.ConnectionHostName()?,
                    &service.ConnectionServiceName()?,
                    PROTECTION,
                )?
                .join()?;
            Ok(Some(Box::new(Line::new(socket)?)))
        })();
        // One that is off or out of reach: on to the next.
        let Ok(Some(mut line)) = found else {
            continue;
        };
        if wanted(&mut line) {
            return Ok(Some(line));
        }
    }
    Ok(None)
}
