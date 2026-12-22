//! A short message in the corner of the screen, the computer's own way.

use anyhow::Result;
use notify_rust::Notification;

/// Waits on the system, so call this away from the window.
pub fn notify(app_id: &str, title: &str, body: &str) -> Result<()> {
    let mut notification = Notification::new();
    notification.summary(title).body(body).appname("Ciel");
    #[cfg(windows)]
    {
        // Windows shows a notification only for an app it knows the name of.
        let known = format!(r"Software\Classes\AppUserModelId\{app_id}");
        windows_registry::CURRENT_USER
            .create(known)?
            .set_string("DisplayName", "Ciel")?;
        notification.app_id(app_id);
    }
    #[cfg(not(windows))]
    let _ = app_id;
    notification.show()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Puts a real notification on screen, so it only runs when asked for.
    #[test]
    #[ignore = "shows a real notification"]
    fn a_notification_reaches_the_computer() {
        notify(
            "app.ciel.haze.preview.notifytest",
            "Ciel",
            "A test notification",
        )
        .unwrap();
    }
}
