//! Keeps a drag on its element after the pointer leaves it (like `setPointerCapture`,
//! which Dioxus cannot call).

/// Add once per page; mark elements with `data-capture`.
pub const SCRIPT: &str = "addEventListener('pointerdown', (event) => {
  event.target.closest?.('[data-capture]')?.setPointerCapture(event.pointerId);
}, true);";
