//! Sends what is played to the account's YouTube Music history, in order, on its own thread.

use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use ciel_core::youtube::{History, Play, Report, State};

use super::Order;
use crate::online::Online;

pub struct Reporter {
    history: History,
    /// `None` only while closing.
    reports: Option<Sender<Report>>,
    thread: JoinHandle<()>,
}

impl Reporter {
    pub fn new(online: Online, orders: Sender<Order>) -> Self {
        let (reports, receive) = channel();
        Self {
            history: History::default(),
            reports: Some(reports),
            thread: thread::spawn(move || send(&online, &receive, &orders)),
        }
    }

    pub fn look(&mut self, id: &str, seconds: f64, state: State) {
        let reports = self.history.look(id, seconds, state);
        self.send(reports);
    }

    pub fn opened(&mut self, id: &str, play: Option<Play>) {
        self.history.opened(id, play);
    }

    /// The song ended or was left.
    pub fn finish(&mut self) {
        let last = self.history.close();
        self.send(last);
    }

    /// Gives the last report a moment to send, but never delays closing for it.
    pub fn close(mut self) {
        self.finish();
        self.reports = None;
        let patience = Instant::now() + Duration::from_secs(2);
        while !self.thread.is_finished() && Instant::now() < patience {
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn send(&self, reports: impl IntoIterator<Item = Report>) {
        for report in reports {
            let _ = self.reports.as_ref().map(|reports| reports.send(report));
        }
    }
}

/// History is optional: a failed report is only logged.
fn send(online: &Online, reports: &Receiver<Report>, orders: &Sender<Order>) {
    for report in reports {
        let youtube = online.youtube().ok().filter(|y| y.is_signed_in());
        let note = |problem: &anyhow::Error| eprintln!("history: {problem:#}");
        match (report, youtube) {
            (Report::Open(id), None) => drop(orders.send(Order::PlayOpened(id, None))),
            (Report::Open(id), Some(_)) if !super::local::is_youtube(&id) => {
                drop(orders.send(Order::PlayOpened(id, None)));
            }
            (Report::Open(id), Some(youtube)) => {
                let play = youtube.open_play(&id).inspect_err(note).ok().flatten();
                let _ = orders.send(Order::PlayOpened(id, play));
            }
            (Report::Send(_), None) => {}
            // Share Listening Activity to YouTube is off.
            (Report::Send(_), Some(_))
                if !ciel_core::choices::on(&ciel_core::choices::SHARE_HISTORY) => {}
            (Report::Send(url), Some(youtube)) => {
                let _ = youtube.send_report(&url).inspect_err(note);
            }
        }
    }
}
