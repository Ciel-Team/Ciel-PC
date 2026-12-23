//! The glass menu that opens beside what was clicked, and its rows.

use dioxus::prelude::*;

use crate::i18n::tr;
use crate::icons::Icon;

const PANEL: &str = "invisible fixed z-(--z-contextual-menus) overflow-y-auto rounded-[16px] border-[0.5px] border-vibrant-divider bg-(--menuMaterialBackground) p-[6px] shadow-[inset_0_0.5px_0_rgba(255,255,255,0.28),0_12px_40px_var(--glassMaterialShadowColor)] [backdrop-filter:saturate(2.2)_blur(32px)] [contain:layout_style] ciel-menu-in";

const ITEM: &str = "ciel-menu-item flex min-h-9 w-full items-center gap-2.5 rounded-[9px] px-2.5 py-1.5 text-start type-body text-primary transition-colors duration-100 enabled:hover:bg-quinary focus-visible:bg-quinary disabled:text-tertiary data-destructive:text-destructive";

/// Places a menu by its corner next to what was clicked, inside the window. A right-click
/// menu grows from the pointer. Menus use the top layer so nothing can clip them.
pub const SCRIPT: &str = r#"(() => {
  let from = null, pointed = false;
  addEventListener('click', (e) => {
    const b = e.target.closest?.('button, a, [role=button]');
    if (b && !b.closest('[data-place]')) { from = b.getBoundingClientRect(); pointed = false; }
  }, true);
  addEventListener('contextmenu', (e) => {
    from = { left: e.clientX, right: e.clientX, top: e.clientY, bottom: e.clientY };
    pointed = true;
  }, true);
  const put = (el) => {
    el.dataset.placed = 'true';
    for (const layer of [el.previousElementSibling, el]) {
      layer.popover = 'manual';
      layer.showPopover();
    }
    let place = el.dataset.place;
    const pad = 8, at = from ?? { left: innerWidth / 2 - 126, right: innerWidth / 2 + 126, top: innerHeight / 6, bottom: innerHeight / 6 };
    if (pointed) place = (at.top > innerHeight / 2 ? 'above' : 'below') + '-' + (at.left > innerWidth / 2 ? 'end' : 'start');
    const s = el.style;
    s.inset = 'auto';
    if (place.endsWith('start')) s.left = Math.max(pad, at.left) + 'px';
    else s.right = Math.max(pad, innerWidth - at.right) + 'px';
    const above = place.startsWith('above');
    const edge = Math.max(pad, above ? innerHeight - at.bottom : at.top);
    s[above ? 'bottom' : 'top'] = edge + 'px';
    s.maxHeight = innerHeight - edge - pad + 'px';
    el.dataset.side = above ? 'above' : 'below';
    s.transformOrigin = (above ? 'bottom ' : 'top ') + (place.endsWith('start') ? 'left' : 'right');
    s.visibility = 'visible';
  };
  const raise = (el) => {
    el.dataset.placed = 'true';
    el.popover = 'manual';
    el.showPopover();
  };
  // A copy stays for the 170 ms closing animation.
  const leave = (menu) => {
    if (document.documentElement.hasAttribute('data-reduce-motion')
      || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const ghost = menu.cloneNode(true);
    ghost.inert = true;
    ghost.setAttribute('aria-hidden', 'true');
    for (const name of ['role', 'aria-label', 'data-place']) ghost.removeAttribute(name);
    ghost.querySelectorAll('svg[data-em]').forEach((icon) => icon.removeAttribute('data-em'));
    ghost.classList.remove('ciel-menu-in');
    ghost.style.pointerEvents = 'none';
    document.body.appendChild(ghost);
    ghost.popover = 'manual';
    ghost.showPopover();
    const rest = 'translateY(' + (menu.dataset.side === 'above' ? 5 : -5) + 'px) scale(.94)';
    const exit = ghost.animate([{ transform: 'none', opacity: 1 }, { transform: rest, opacity: 0 }],
      { duration: 170, easing: 'cubic-bezier(.4, 0, 1, 1)', fill: 'forwards' });
    exit.finished.finally(() => ghost.remove());
  };
  new MutationObserver((changes) => {
    for (const change of changes) {
      for (const node of change.removedNodes) {
        if (node.nodeType !== 1 || node.isConnected) continue;
        if (node.matches('[data-place][data-placed]')) leave(node);
        node.querySelectorAll('[data-place][data-placed]').forEach(leave);
      }
    }
    document.querySelectorAll('[data-place]:not([data-placed])').forEach(put);
    document.querySelectorAll('[data-modal]:not([data-placed])').forEach(raise);
  })
    .observe(document, { childList: true, subtree: true });
})();"#;

#[component]
pub fn Popover(
    /// Which corner meets what opened it: "below-end", "above-start" and so on.
    place: &'static str,
    label: String,
    #[props(default = "max-w-[300px] min-w-[185px]".to_owned(), into)] width: String,
    onclose: EventHandler<()>,
    children: Element,
) -> Element {
    rsx! {
        div {
            class: "fixed inset-0 z-[calc(var(--z-contextual-menus)-1)]",
            "aria-hidden": "true",
            onmousedown: move |event| {
                event.stop_propagation();
                onclose.call(());
            },
            oncontextmenu: move |event| {
                event.prevent_default();
                onclose.call(());
            },
        }
        div {
            class: "{PANEL} {width}",
            "data-place": place,
            role: "menu",
            "aria-label": "{label}",
            onclick: move |event| event.stop_propagation(),
            onmousedown: move |event| event.stop_propagation(),
            div { {children} }
        }
    }
}

#[component]
pub fn MenuItem(
    onselect: EventHandler<()>,
    /// A symbol before the label.
    #[props(default)]
    symbol: Option<&'static str>,
    /// Anything else before the label, such as a picture.
    #[props(default)]
    lead: Option<Element>,
    #[props(default, into)] description: String,
    /// A tick, for one of several choices; none leaves no room for one.
    #[props(default)]
    checked: Option<bool>,
    #[props(default)] destructive: bool,
    #[props(default)] disabled: bool,
    #[props(default)] trailing: Option<Element>,
    children: Element,
) -> Element {
    rsx! {
        button {
            r#type: "button",
            class: ITEM,
            role: if checked.is_some() { "menuitemradio" } else { "menuitem" },
            "aria-checked": checked.map(|checked| checked.to_string()),
            "data-destructive": destructive.then_some("true"),
            disabled,
            onclick: move |_| onselect.call(()),
            if let Some(checked) = checked {
                span { class: "inline-grid w-3.5 flex-none place-items-center text-key",
                    if checked {
                        Icon { name: "Checkmark", size: 14 }
                    }
                }
            }
            if let Some(symbol) = symbol {
                span { class: "inline-grid w-5 flex-none place-items-center text-secondary",
                    Icon { name: symbol, size: 17 }
                }
            }
            if let Some(lead) = lead {
                span { class: "inline-grid w-5 flex-none place-items-center text-secondary", {lead} }
            }
            span { class: "flex min-w-0 flex-1 flex-col",
                span { class: "break-words", {children} }
                if !description.is_empty() {
                    span { class: "break-words text-[11px] leading-[14px] text-secondary", "{description}" }
                }
            }
            if let Some(trailing) = trailing {
                span { class: "flex-none text-secondary", {trailing} }
            }
        }
    }
}

/// One of the tiles side by side at the top of a song's menu.
#[component]
pub fn MenuQuickAction(
    icon: Element,
    label: String,
    #[props(default)] active: bool,
    #[props(default)] disabled: bool,
    onselect: EventHandler<()>,
) -> Element {
    rsx! {
        button {
            r#type: "button",
            role: "menuitem",
            disabled,
            class: "ciel-menu-quick-action flex flex-col items-center justify-center gap-1 rounded-[10px] px-1.5 py-2 text-center transition-colors duration-100 enabled:hover:bg-quinary focus-visible:bg-quinary disabled:opacity-45",
            onclick: move |_| onselect.call(()),
            span { class: if active { "text-key" } else { "text-primary" }, {icon} }
            span { class: "max-w-full truncate text-[11px] leading-[14px] font-medium text-primary", "{label}" }
        }
    }
}

#[component]
pub fn MenuSeparator() -> Element {
    rsx! {
        div { class: "mx-2 my-[5px] border-t-[0.5px] border-t-vibrant-divider", role: "separator" }
    }
}

/// "Play next" and "Add to queue". `onadd` is told which: true is next.
#[component]
pub fn QueueItems(onadd: EventHandler<bool>, #[props(default)] disabled: bool) -> Element {
    rsx! {
        MenuItem {
            symbol: "TextLineFirstAndArrowtriangleForward",
            disabled,
            onselect: move |()| onadd.call(true),
            {tr("Play next")}
        }
        MenuItem {
            symbol: "TextLineLastAndArrowtriangleForward",
            disabled,
            onselect: move |()| onadd.call(false),
            {tr("Add to queue")}
        }
    }
}

/// A heading inside a menu.
#[component]
pub fn MenuHeader(children: Element) -> Element {
    rsx! {
        div { class: "px-2 pt-1.5 pb-1 type-subhead-emphasized text-secondary", {children} }
    }
}
