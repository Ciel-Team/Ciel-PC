//! What the window shows of Link.

/// Everything Settings and the Devices menu show of Link.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub devices: Vec<Paired>,
    /// Set while this computer shows a code.
    pub pairing: Option<Showing>,
    /// Whether paired devices may send files here, and read this library.
    pub receive: bool,
    pub share: bool,
    /// Whether they may control it from elsewhere, through ciel.party.
    pub relay: bool,
    pub sending: Option<Sending>,
    /// Count up as a library is merged in or a file arrives, so pages read them again.
    pub library: u32,
    pub received: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paired {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// The line to it is up.
    pub connected: bool,
    pub playing: Option<Playing>,
}

/// What a device said it is playing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playing {
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Showing {
    pub code: String,
    /// `host:port`, to type on the phone.
    pub address: String,
    /// What the QR code holds; a phone's camera opens it in Ciel.
    pub link: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sending {
    pub to: String,
    pub name: String,
    pub percent: u8,
}
