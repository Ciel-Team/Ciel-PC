//! The popup dialog, and the confirm dialog.

use crate::i18n::tr;
use dioxus::prelude::*;

const CARD: &str = "ciel-dialog flex max-h-[calc(100dvh-32px)] w-[min(420px,calc(100vw-32px))] animate-zoom flex-col gap-4 overflow-y-auto overscroll-contain rounded-[20px] bg-page p-6 shadow-glass [&>*]:shrink-0";
const BUTTON: &str = "rounded-[14px] px-3.5 py-1.5 type-callout-emphasized disabled:opacity-45 disabled:hover:opacity-45";
const PRIMARY: &str = "bg-key-bg text-white hover:opacity-90";
const SECONDARY: &str = "bg-quinary text-primary hover:bg-quaternary";
/// A text field inside a dialog: full width, the settings fields' look.
pub const FIELD: &str = "w-full rounded-[10px] border-0 bg-quinary px-3 py-[9px] type-body text-primary shadow-[inset_0_1px_2px_rgb(0_0_0/0.12)] outline-none placeholder:text-tertiary focus-visible:ring-2 focus-visible:ring-key/60";

/// A title, description, content and buttons. Each description line is a paragraph.
#[component]
pub fn Dialog(
    #[props(into)] title: String,
    #[props(into)] description: String,
    onclose: EventHandler<()>,
    actions: Element,
    children: Element,
) -> Element {
    rsx! {
        // The popover's default box is reset, so this covers the whole window.
        div {
            class: "fixed z-(--z-modal) grid animate-fade place-items-center bg-scrim",
            style: "inset: 0; margin: 0; width: 100%; height: 100%; max-width: none; max-height: none; border: 0; padding: 0",
            "data-modal": "true",
            onclick: move |_| onclose.call(()),
            onkeydown: move |event| {
                if event.key() == Key::Named(NamedKey::Escape) {
                    onclose.call(());
                }
            },
            div {
                class: CARD,
                role: "alertdialog",
                "aria-modal": "true",
                "aria-label": "{title}",
                onclick: move |event| event.stop_propagation(),
                h2 { class: "type-title-2-emphasized", "{title}" }
                div { class: "flex flex-col gap-2 type-body text-secondary",
                    for (at, paragraph) in description.split('\n').enumerate() {
                        p { key: "{at}", "{paragraph}" }
                    }
                }
                {children}
                div { class: "mt-1 flex justify-end gap-2", {actions} }
            }
        }
    }
}

/// A dialog's button: Cancel is plain, the action `primary`.
#[component]
pub fn DialogButton(
    #[props(default)] primary: bool,
    #[props(default)] disabled: bool,
    /// Takes the keyboard when the dialog opens.
    #[props(default)]
    focused: bool,
    onclick: EventHandler<()>,
    children: Element,
) -> Element {
    let tone = if primary { PRIMARY } else { SECONDARY };
    rsx! {
        button {
            r#type: "button",
            class: "{BUTTON} {tone}",
            disabled,
            // It must be on the page and visible before it can take focus.
            onmounted: move |event| async move {
                if focused {
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    let _ = event.set_focus(true).await;
                }
            },
            onclick: move |_| onclick.call(()),
            {children}
        }
    }
}

/// A title, what it is about, and Cancel beside the action.
#[component]
pub fn ConfirmDialog(
    #[props(into)] title: String,
    #[props(into)] description: String,
    #[props(into)] confirm: String,
    /// Adds "Don't show this again", remembered here.
    #[props(default)]
    remember: Option<Signal<bool>>,
    onconfirm: EventHandler<()>,
    oncancel: EventHandler<()>,
) -> Element {
    rsx! {
        Dialog {
            title,
            description,
            onclose: oncancel,
            actions: rsx! {
                DialogButton { onclick: move |()| oncancel.call(()), {tr("Cancel")} }
                DialogButton { primary: true, focused: true, onclick: move |()| onconfirm.call(()), "{confirm}" }
            },
            if let Some(mut remember) = remember {
                label { class: "flex cursor-pointer items-center gap-2.5 type-callout text-secondary",
                    input {
                        r#type: "checkbox",
                        class: "size-4 accent-key",
                        checked: remember(),
                        onchange: move |event| remember.set(event.checked()),
                    }
                    {tr("Don’t show this again")}
                }
            }
        }
    }
}
