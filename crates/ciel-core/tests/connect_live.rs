//! Finding phones on the real network. A phone needs Ciel open with Ciel Connect on.

use std::{
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

use ciel_core::connect::discovery::{browse, gateways, query};

#[test]
#[ignore = "needs a network"]
fn the_network_answers_and_phones_are_listed() {
    // Any device that speaks mDNS answers this, so a silence here is the network, not Ciel.
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    let group = SocketAddr::from((Ipv4Addr::new(224, 0, 0, 251), 5353));
    socket
        .send_to(&query("_services._dns-sd._udp.local", 12), group)
        .unwrap();
    let (started, mut answers, mut buffer) = (Instant::now(), Vec::new(), [0u8; 9000]);
    while started.elapsed() < Duration::from_secs(3) {
        if let Ok((_, from)) = socket.recv_from(&mut buffer) {
            answers.push(from.ip());
        }
    }
    answers.dedup();
    println!("mDNS answered from {answers:?}");
    println!("gateways: {:?}", gateways());
    let phones = browse(Duration::from_secs(4));
    for phone in &phones {
        println!("phone: {phone:?}");
    }
    println!("{} phone(s) found", phones.len());
}
