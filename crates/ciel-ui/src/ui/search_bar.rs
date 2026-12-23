//! A search header that floats once the page scrolls.

use dioxus::prelude::*;

/// Narrows the bar once the page has scrolled; two thresholds keep it steady at the top.
pub const SCRIPT: &str = r#"document.addEventListener('scroll', (e) => {
  const page = e.target;
  if (page.id !== 'scrollable-page') return;
  const bar = page.querySelector('.ciel-scroll-search');
  if (!bar) return;
  const on = bar.dataset.floating === 'true';
  const next = on ? page.scrollTop > 12 : page.scrollTop > 36;
  if (next !== on) bar.dataset.floating = next;
}, true);"#;

#[component]
pub fn ScrollSearchBar(
    /// For a bar that sits under a page's title rather than at its top.
    #[props(default)]
    in_page: bool,
    children: Element,
) -> Element {
    let extra = if in_page { " ciel-in-page" } else { "" };
    rsx! {
        div {
            class: "ciel-scroll-search{extra}",
            "data-variant": "default",
            "data-floating": "false",
            div { class: "ciel-scroll-search-inner", {children} }
        }
    }
}
