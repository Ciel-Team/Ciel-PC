//! Phase 0 trial: can the app sign in to each service in a window of its own?
//!
//!     cargo run --release -p trial-sign-in -- google     (or spotify, or discord)
//!
//! You sign in yourself; the window closes when it has worked. The session is kept
//! in `target/sign-in-profile`, which is deleted by deleting that folder.

mod service;

use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use service::{Cookies, Service};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

enum News {
    /// The page opened a pop-up, which stays in this window as it does in today's app.
    Popup(String),
    DiscordAnswered(String),
}

fn main() -> Result<()> {
    let name = std::env::args().nth(1).unwrap_or_default();
    let service = Service::named(&name).context("say google, spotify or discord")?;

    let events = EventLoopBuilder::<News>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Ciel")
        .with_inner_size(LogicalSize::new(520, 760))
        .build(&events)?;
    let mut profile = WebContext::new(Some("target/sign-in-profile".into()));
    let (popups, answers) = (events.create_proxy(), events.create_proxy());
    let page = WebViewBuilder::new_with_web_context(&mut profile)
        .with_url(service.start())
        .with_new_window_req_handler(move |url, _| {
            let _ = popups.send_event(News::Popup(url));
            NewWindowResponse::Deny
        })
        .with_ipc_handler(move |message| {
            let _ = answers.send_event(News::DiscordAnswered(message.into_body()));
        })
        .build(&window)?;

    println!("Sign in to {name} in the window. Nothing you type is seen or kept by this trial.");
    let mut next_look = Instant::now();
    events.run(move |event, _, flow| {
        match event {
            Event::UserEvent(News::Popup(url)) => drop(page.load_url(&url)),
            Event::UserEvent(News::DiscordAnswered(status)) => {
                let passed = status == "200";
                println!(
                    "{} discord: the account check answered {status}",
                    verdict(passed)
                );
                *flow = ControlFlow::Exit;
                return;
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                println!("STOPPED {name}: the window was closed first");
                *flow = ControlFlow::Exit;
                return;
            }
            Event::NewEvents(_) if Instant::now() >= next_look => match finished(service, &page) {
                Ok(None) => next_look = Instant::now() + Duration::from_secs(1),
                Ok(Some(proof)) => {
                    println!("PASS {name}: {proof}");
                    *flow = ControlFlow::Exit;
                    return;
                }
                Err(error) => {
                    println!("FAIL {name}: {error:#}");
                    *flow = ControlFlow::Exit;
                    return;
                }
            },
            _ => {}
        }
        *flow = ControlFlow::WaitUntil(next_look);
    })
}

fn verdict(passed: bool) -> &'static str {
    if passed { "PASS" } else { "FAIL" }
}

/// Looks at the page once; `None` means the person is still signing in.
fn finished(service: Service, page: &WebView) -> Result<Option<String>> {
    if !service.landed(&page.url()?) {
        return Ok(None);
    }
    if service == Service::Discord {
        page.evaluate_script(service::DISCORD_CHECK)?;
        return Ok(None);
    }
    let cookies: Cookies = page
        .cookies_for_url(service.home())?
        .iter()
        .map(|cookie| (cookie.name().to_owned(), cookie.value().to_owned()))
        .collect();
    match service {
        Service::Google => service::prove_google(&cookies),
        _ => Ok(service::prove_spotify(&cookies)),
    }
}
