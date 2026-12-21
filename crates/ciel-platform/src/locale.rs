//! The country this computer is set to: its two-letter code and its English name.

/// Windows names it; a Mac gives its region (`defaults read -g AppleLocale`, `en_GB`),
/// Linux its `LANG` (`en_GB.UTF-8`), and both are named by their code alone.
pub fn country() -> Option<(String, String)> {
    #[cfg(windows)]
    return crate::windows::country();
    #[cfg(not(windows))]
    {
        let locale = if cfg!(target_os = "macos") {
            let said = std::process::Command::new("defaults")
                .args(["read", "-g", "AppleLocale"])
                .output()
                .ok()?;
            String::from_utf8(said.stdout).ok()?
        } else {
            std::env::var("LANG").ok()?
        };
        let code = code_in(&locale)?;
        Some((code.clone(), code))
    }
}

/// `en_GB`, `en_GB.UTF-8` and `en_GB@rg=gbzzzz` are all GB.
#[cfg_attr(windows, allow(dead_code))]
fn code_in(locale: &str) -> Option<String> {
    let region = locale
        .trim()
        .split(['.', '@'])
        .next()?
        .split(['_', '-'])
        .nth(1)?;
    let wanted = region.len() == 2 && region.chars().all(|c| c.is_ascii_alphabetic());
    wanted.then(|| region.to_ascii_uppercase())
}

#[test]
fn the_region_is_read_from_a_locale() {
    assert_eq!(code_in("en_GB").as_deref(), Some("GB"));
    assert_eq!(code_in("de_DE.UTF-8\n").as_deref(), Some("DE"));
    assert_eq!(code_in("nl_NL@rg=nlzzzz").as_deref(), Some("NL"));
    assert_eq!(code_in("C"), None);
    assert_eq!(code_in("zh-Hans_CN").as_deref(), None);
}
