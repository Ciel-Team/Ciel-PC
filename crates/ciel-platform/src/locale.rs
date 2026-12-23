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

/// The language this computer shows its menus in, as a tag such as `de-DE` or `zh-Hant-TW`.
pub fn language() -> Option<String> {
    #[cfg(windows)]
    return crate::windows::language();
    #[cfg(not(windows))]
    {
        let said = if cfg!(target_os = "macos") {
            let said = std::process::Command::new("defaults")
                .args(["read", "-g", "AppleLanguages"])
                .output()
                .ok()?;
            String::from_utf8(said.stdout).ok()?
        } else {
            ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
                .iter()
                .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))?
        };
        tag_in(&said)
    }
}

/// The first language named by `AppleLanguages` (`("de-DE", "en-GB")`), `LANGUAGE`
/// (`de_DE:en`) or `LANG` (`de_DE.UTF-8`), written with hyphens.
#[cfg_attr(windows, allow(dead_code))]
fn tag_in(said: &str) -> Option<String> {
    let first = said
        .split(|c: char| matches!(c, '(' | ')' | ',' | ':' | '"') || c.is_whitespace())
        .find(|part| !part.is_empty())?;
    let tag = first.split(['.', '@']).next()?.replace('_', "-");
    (!matches!(tag.as_str(), "C" | "POSIX")).then_some(tag)
}

#[test]
fn the_language_is_read_from_each_system_s_answer() {
    assert_eq!(
        tag_in("(\n    \"zh-Hant-TW\",\n    \"en-GB\"\n)\n").as_deref(),
        Some("zh-Hant-TW")
    );
    assert_eq!(tag_in("de_DE:en").as_deref(), Some("de-DE"));
    assert_eq!(tag_in("pt_BR.UTF-8").as_deref(), Some("pt-BR"));
    assert_eq!(tag_in("C.UTF-8"), None);
    assert_eq!(tag_in(""), None);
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
