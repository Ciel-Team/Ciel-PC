//! BlueZ serial (RFCOMM) connections over D-Bus. One profile handles both incoming and
//! outgoing connections.

use std::{
    collections::HashMap,
    os::{fd, unix::net::UnixStream},
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::Duration,
};

use anyhow::{Context, Result};
use zbus::{
    blocking::{Connection, Proxy, fdo::ObjectManagerProxy},
    interface,
    zvariant::{ObjectPath, OwnedFd, OwnedObjectPath, OwnedValue, Value},
};

use super::Stream;

const PATH: &str = "/app/ciel/link";
const CHANNEL: u16 = 22;

type Take = Arc<dyn Fn(Stream) + Send + Sync>;

#[derive(Default)]
struct Shared {
    /// Our own connections under way, by the device's object path.
    waiting: Mutex<HashMap<String, mpsc::Sender<UnixStream>>>,
    /// Who takes a connection a device made, while listening.
    take: Mutex<Option<Take>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Profile(Arc<Shared>);

#[interface(name = "org.bluez.Profile1")]
impl Profile {
    fn release(&self) {}

    fn new_connection(
        &self,
        device: OwnedObjectPath,
        socket: OwnedFd,
        _properties: HashMap<String, OwnedValue>,
    ) {
        let stream = UnixStream::from(fd::OwnedFd::from(socket));
        let _ = stream.set_nonblocking(false);
        if let Some(waiter) = lock(&self.0.waiting).remove(device.as_str()) {
            let _ = waiter.send(stream);
        } else if let Some(take) = lock(&self.0.take).clone() {
            thread::spawn(move || take(Box::new(stream)));
        }
    }

    fn request_disconnection(&self, _device: OwnedObjectPath) {}
}

#[derive(Clone)]
struct Bluez {
    connection: Connection,
    shared: Arc<Shared>,
}

/// Registers the profile with BlueZ the first time.
fn bluez(service: &str) -> Result<Bluez> {
    static ONCE: Mutex<Option<Bluez>> = Mutex::new(None);
    let mut once = lock(&ONCE);
    if let Some(bluez) = once.as_ref() {
        return Ok(bluez.clone());
    }
    let connection = Connection::system().context("No system message bus")?;
    let shared = Arc::new(Shared::default());
    connection
        .object_server()
        .at(PATH, Profile(shared.clone()))?;
    let manager = Proxy::new(
        &connection,
        "org.bluez",
        "/org/bluez",
        "org.bluez.ProfileManager1",
    )?;
    let options: HashMap<&str, Value> = HashMap::from([
        ("Name", Value::from("Ciel Link")),
        ("Channel", Value::from(CHANNEL)),
        ("RequireAuthorization", Value::from(false)),
    ]);
    manager
        .call_method(
            "RegisterProfile",
            &(ObjectPath::try_from(PATH)?, service, options),
        )
        .context("Bluetooth isn't available")?;
    let bluez = Bluez { connection, shared };
    *once = Some(bluez.clone());
    Ok(bluez)
}

fn text(service: u128) -> String {
    let hex = format!("{service:032x}");
    [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ]
    .join("-")
}

/// Offers a service until dropped.
pub struct Listener(Arc<Shared>);

impl Drop for Listener {
    fn drop(&mut self) {
        *lock(&self.0.take) = None;
    }
}

/// Lets paired devices connect to `service`, each line handed to `take` on its own thread.
pub fn listen(service: u128, take: impl Fn(Stream) + Send + Sync + 'static) -> Result<Listener> {
    let bluez = bluez(&text(service))?;
    *lock(&bluez.shared.take) = Some(Arc::new(take));
    Ok(Listener(bluez.shared))
}

/// The object paths of the devices paired with this computer.
fn paired(connection: &Connection) -> Result<Vec<OwnedObjectPath>> {
    let manager = ObjectManagerProxy::builder(connection)
        .destination("org.bluez")?
        .path("/")?
        .build()?;
    let mut paired = Vec::new();
    for (path, interfaces) in manager.get_managed_objects()? {
        let device = interfaces
            .iter()
            .find(|(name, _)| name.as_str() == "org.bluez.Device1");
        let is_paired = device
            .and_then(|(_, properties)| properties.get("Paired"))
            .and_then(|value| value.downcast_ref::<bool>().ok());
        if is_paired == Some(true) {
            paired.push(path);
        }
    }
    Ok(paired)
}

/// The first line to a paired device offering `service` that `wanted` accepts.
pub fn find(service: u128, mut wanted: impl FnMut(&mut Stream) -> bool) -> Result<Option<Stream>> {
    let uuid = text(service);
    let bluez = bluez(&uuid)?;
    for path in paired(&bluez.connection)? {
        let device = Proxy::new(
            &bluez.connection,
            "org.bluez",
            path.as_str(),
            "org.bluez.Device1",
        )?;
        let (say, heard) = mpsc::channel();
        lock(&bluez.shared.waiting).insert(path.to_string(), say);
        // Fails for a device that is out of reach or offers no such service.
        let asked = device.call_method("ConnectProfile", &(uuid.as_str(),));
        let stream = asked
            .ok()
            .and_then(|_| heard.recv_timeout(Duration::from_secs(10)).ok());
        lock(&bluez.shared.waiting).remove(path.as_str());
        let Some(stream) = stream else {
            continue;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        let mut line: Stream = Box::new(stream);
        if wanted(&mut line) {
            return Ok(Some(line));
        }
    }
    Ok(None)
}
