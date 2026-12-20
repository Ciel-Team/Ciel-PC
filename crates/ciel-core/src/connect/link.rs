//! One connection to a phone, as 2.x's `link.ts`: this computer dials, the phone
//! listens. Hello both ways, then either the pairing (a code on both screens) or a
//! sealed Ready that proves a key both kept; after that every frame is sealed.

use std::{
    net::TcpStream,
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use tungstenite::{Message as Frame, stream::MaybeTlsStream};

use super::{
    crypto::{
        Channel, KeyPair, NONCE_BYTES, nonce, pairing_code, pairing_key, session_keys, transcript,
    },
    protocol::{Hello, Message, PATH, VERSION},
};

type Socket = tungstenite::WebSocket<MaybeTlsStream<TcpStream>>;

const READ_WAIT: Duration = Duration::from_millis(100);
/// The phone's owner has this long to accept the code there.
const DECIDE: Duration = Duration::from_secs(95);

#[derive(Debug, thiserror::Error)]
pub enum HandshakeError {
    #[error("couldn’t reach it")]
    Unreachable,
    #[error("it didn’t answer in time")]
    Timeout,
    #[error("it answered something unexpected")]
    Protocol,
    #[error("it speaks another version of Ciel Connect")]
    Version,
    #[error("it no longer knows this computer")]
    Unpaired,
    #[error("the pairing was declined on the phone")]
    Declined,
    #[error("it is pairing with something else")]
    Busy,
    #[error("it hung up")]
    Closed,
}

/// Who this computer is to phones.
#[derive(Clone, Debug)]
pub struct Own {
    pub id: String,
    pub name: String,
    pub form: String,
    pub app: String,
}

pub struct Greeting {
    socket: Socket,
    pub hello: Hello,
    client_nonce: [u8; NONCE_BYTES],
    server_nonce: Vec<u8>,
}

enum Incoming {
    Text(String),
    Bytes(Vec<u8>),
}

fn next(socket: &mut Socket, wait: Duration) -> Result<Incoming, HandshakeError> {
    let until = Instant::now() + wait;
    loop {
        match socket.read() {
            Ok(Frame::Text(text)) => return Ok(Incoming::Text(text.to_string())),
            Ok(Frame::Binary(bytes)) => return Ok(Incoming::Bytes(bytes.to_vec())),
            Ok(Frame::Close(_)) => return Err(HandshakeError::Closed),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if Instant::now() >= until {
                    return Err(HandshakeError::Timeout);
                }
            }
            Err(_) => return Err(HandshakeError::Closed),
        }
    }
}

/// What a handshake frame that isn't the one wanted says went wrong.
fn failure(incoming: &Incoming) -> HandshakeError {
    let Incoming::Text(text) = incoming else {
        return HandshakeError::Protocol;
    };
    let value: Value = serde_json::from_str(text).unwrap_or_default();
    match (value["t"].as_str(), value["code"].as_str()) {
        (Some("error"), Some("version")) => HandshakeError::Version,
        (Some("error"), Some("unpaired")) => HandshakeError::Unpaired,
        (Some("error"), Some("declined")) => HandshakeError::Declined,
        (Some("error"), Some("busy")) => HandshakeError::Busy,
        _ => HandshakeError::Protocol,
    }
}

fn valid(hello: &Hello) -> bool {
    let text = |value: &str| !value.is_empty() && value.len() <= 256;
    let nonce = BASE64_STANDARD.decode(&hello.nonce).unwrap_or_default();
    [
        &hello.id,
        &hello.name,
        &hello.platform,
        &hello.form,
        &hello.app,
    ]
    .iter()
    .all(|value| text(value))
        && nonce.len() == NONCE_BYTES
}

/// Dials and says hello; the phone's hello back.
pub fn greet(host: &str, port: u16, own: &Own, wait: Duration) -> Result<Greeting, HandshakeError> {
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    let address = format!("{host}:{port}");
    let target = address.parse().map_err(|_| HandshakeError::Unreachable)?;
    let stream =
        TcpStream::connect_timeout(&target, wait).map_err(|_| HandshakeError::Unreachable)?;
    stream
        .set_read_timeout(Some(READ_WAIT))
        .map_err(|_| HandshakeError::Unreachable)?;
    let url = format!("ws://{address}{PATH}");
    let (mut socket, _) = tungstenite::client(url, MaybeTlsStream::Plain(stream))
        .map_err(|_| HandshakeError::Unreachable)?;
    let client_nonce = nonce();
    let hello = json!({
        "t": "hello", "v": VERSION, "id": own.id, "name": own.name, "platform": "windows",
        "form": own.form, "app": own.app, "nonce": BASE64_STANDARD.encode(client_nonce),
    });
    socket
        .send(Frame::text(hello.to_string()))
        .map_err(|_| HandshakeError::Closed)?;
    let answer = next(&mut socket, wait)?;
    let Incoming::Text(text) = &answer else {
        return Err(HandshakeError::Protocol);
    };
    let value: Value = serde_json::from_str(text).map_err(|_| HandshakeError::Protocol)?;
    if value["t"] != "hello" {
        return Err(failure(&answer));
    }
    let hello: Hello = serde_json::from_value(value).map_err(|_| HandshakeError::Protocol)?;
    if hello.v != VERSION {
        return Err(HandshakeError::Version);
    }
    if !valid(&hello) {
        return Err(HandshakeError::Protocol);
    }
    let server_nonce = BASE64_STANDARD
        .decode(&hello.nonce)
        .map_err(|_| HandshakeError::Protocol)?;
    Ok(Greeting {
        socket,
        hello,
        client_nonce,
        server_nonce,
    })
}

fn is_ready(plain: &[u8]) -> bool {
    serde_json::from_slice::<Value>(plain).is_ok_and(|value| value["t"] == "ready")
}

/// A live, sealed session with one phone.
pub struct Link {
    socket: Socket,
    channel: Channel,
    pub peer: Hello,
}

impl Greeting {
    fn ready(&mut self, channel: &mut Channel, own: &Own) -> Result<(), HandshakeError> {
        let ready = json!({ "t": "ready", "name": own.name }).to_string();
        self.socket
            .send(Frame::binary(channel.seal(ready.as_bytes())))
            .map_err(|_| HandshakeError::Closed)
    }

    /// A known phone: both sides prove the key with a sealed Ready.
    pub fn resume(mut self, key: &[u8; 32], own: &Own) -> Result<Link, HandshakeError> {
        if self.hello.known != Some(true) {
            return Err(HandshakeError::Unpaired);
        }
        let (send, receive) = session_keys(key, &self.client_nonce, &self.server_nonce);
        let mut channel = Channel::new(&send, &receive);
        self.ready(&mut channel, own)?;
        let answer = next(&mut self.socket, Duration::from_secs(5))?;
        let Incoming::Bytes(bytes) = &answer else {
            return Err(failure(&answer));
        };
        match channel.open(bytes) {
            Some(plain) if is_ready(&plain) => Ok(Link {
                socket: self.socket,
                channel,
                peer: self.hello,
            }),
            Some(_) => Err(HandshakeError::Protocol),
            None => Err(HandshakeError::Unpaired),
        }
    }

    /// A new phone: `code` is told the six digits both screens show; the key to keep comes back with the link.
    pub fn pair(
        mut self,
        own: &Own,
        code: impl FnOnce(String),
    ) -> Result<(Link, [u8; 32]), HandshakeError> {
        let mine = KeyPair::generate();
        let offer = json!({ "t": "pair", "pub": BASE64_STANDARD.encode(&mine.public) });
        self.socket
            .send(Frame::text(offer.to_string()))
            .map_err(|_| HandshakeError::Closed)?;
        let offered = next(&mut self.socket, Duration::from_secs(5))?;
        let Incoming::Text(text) = &offered else {
            return Err(failure(&offered));
        };
        let value: Value = serde_json::from_str(text).unwrap_or_default();
        if value["t"] != "pair" {
            return Err(failure(&offered));
        }
        let theirs = BASE64_STANDARD
            .decode(value["pub"].as_str().unwrap_or_default())
            .map_err(|_| HandshakeError::Protocol)?;
        let shared = mine.agree(&theirs).ok_or(HandshakeError::Protocol)?;
        let script = transcript(
            &own.id,
            &self.hello.id,
            &self.client_nonce,
            &self.server_nonce,
            &mine.public,
            &theirs,
        );
        code(pairing_code(&shared, &script));
        let decided = next(&mut self.socket, DECIDE)?;
        let Incoming::Bytes(bytes) = &decided else {
            return Err(failure(&decided));
        };
        let key = pairing_key(&shared, &script);
        let (send, receive) = session_keys(&key, &self.client_nonce, &self.server_nonce);
        let mut channel = Channel::new(&send, &receive);
        if !channel.open(bytes).is_some_and(|plain| is_ready(&plain)) {
            return Err(HandshakeError::Protocol);
        }
        self.ready(&mut channel, own)?;
        Ok((
            Link {
                socket: self.socket,
                channel,
                peer: self.hello,
            },
            key,
        ))
    }

    pub fn close(mut self) {
        let _ = self.socket.close(None);
        let _ = self.socket.flush();
    }
}

impl Link {
    /// Runs the session until either side hangs up: `outgoing` is sent sealed, each
    /// message that arrives goes to `heard`.
    pub fn run(mut self, outgoing: &Receiver<Message>, mut heard: impl FnMut(Message)) {
        loop {
            loop {
                match outgoing.try_recv() {
                    Ok(message) => {
                        let plain = serde_json::to_vec(&message).unwrap_or_default();
                        if self
                            .socket
                            .send(Frame::binary(self.channel.seal(&plain)))
                            .is_err()
                        {
                            return;
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        let _ = self.socket.close(None);
                        let _ = self.socket.flush();
                        return;
                    }
                }
            }
            match next(&mut self.socket, READ_WAIT) {
                Ok(Incoming::Bytes(bytes)) => {
                    let message = self
                        .channel
                        .open(&bytes)
                        .and_then(|plain| serde_json::from_slice::<Message>(&plain).ok());
                    match message {
                        Some(Message::Ping { at }) => {
                            let pong =
                                serde_json::to_vec(&Message::Pong { at }).unwrap_or_default();
                            let _ = self.socket.send(Frame::binary(self.channel.seal(&pong)));
                        }
                        Some(message) => heard(message),
                        None => {}
                    }
                }
                Ok(Incoming::Text(_)) | Err(HandshakeError::Timeout) => {}
                Err(_) => return,
            }
        }
    }
}
