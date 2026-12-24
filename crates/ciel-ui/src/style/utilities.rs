//! Classes the markup uses that the copied stylesheets have no rule for: version 2's theme
//! dropped Tailwind's own corners, shadows and colours, and some classes are new since.

pub const CSS: &str = r#"
@layer utilities {
.rounded-xs { border-radius: 2px; }
.rounded-sm { border-radius: 4px; }
.rounded-md { border-radius: 6px; }
.rounded-lg { border-radius: 8px; }
.rounded-xl { border-radius: 12px; }
.rounded-2xl { border-radius: 16px; }
.type-caption, .type-caption-1 { font: var(--footnote); }
.type-caption-1-emphasized { font: 600 11px/14px var(--font-family); }
.shadow-md { box-shadow: 0 4px 6px -1px #0000001a, 0 2px 4px -2px #0000001a; }
.shadow-lg { box-shadow: 0 10px 15px -3px #0000001a, 0 4px 6px -4px #0000001a; }
.text-emerald-300\/95 { color: #6ee7b7f2; }
.opacity-40 { opacity: .4; }
.disabled\:opacity-0:disabled { opacity: 0; }
.left-2 { left: calc(var(--spacing) * 2); }
.self-center { align-self: center; }
.top-16 { top: calc(var(--spacing) * 16); }
.top-full { top: 100%; }
.w-\[clamp\(312px\,100\%\,380px\)\] { width: clamp(312px, 100%, 380px); }
.top-auto { top: auto; }
.py-0 { padding-block: 0; }
.pt-12 { padding-top: calc(var(--spacing) * 12); }
.w-1\/2 { width: 50%; }
.w-4\/5 { width: 80%; }
.w-\[min\(302px\,calc\(100vw-24px\)\)\] { width: min(302px, calc(100vw - 24px)); }
.w-\[min\(760px\,100\%\)\] { width: min(760px, 100%); }
.h-\[9px\] { height: 9px; }
.h-\[11px\] { height: 11px; }
.\[--xs-width\:180px\] { --xs-width: 180px; }
.\[transform\:translate3d\(0\,0\,0\)\] { transform: translate3d(0, 0, 0); }
.\[mask-image\:linear-gradient\(180deg\,\#000_calc\(100\%-80px\)\,transparent\)\] { mask-image: linear-gradient(180deg, #000 calc(100% - 80px), transparent); }
@media not all and (width >= 484px) {
.max-sm\:gap-2 { gap: calc(var(--spacing) * 2); }
.max-sm\:ml-8 { margin-left: calc(var(--spacing) * 8); }
}
@media (width >= 1000px) { .lg\:auto-cols-\[180px\]\! { grid-auto-columns: 180px !important; } }
@media (width >= 1320px) {
.xl\:grid-cols-6 { grid-template-columns: repeat(6, minmax(0, 1fr)); }
.xl\:auto-cols-\[330px\] { grid-auto-columns: 330px; }
}
@media (hover: none) {
.\[\@media\(hover\:none\)\]\:grid { display: grid; }
.\[\@media\(hover\:none\)\]\:opacity-100 { opacity: 1; }
.\[\@media\(hover\:none\)\]\:pointer-events-auto { pointer-events: auto; }
.\[\@media\(hover\:none\)\]\:scale-100 { scale: 1; }
}
@media (prefers-reduced-motion: no-preference) { .animate-pulse { animation: ciel-pulse 2s cubic-bezier(.4, 0, .6, 1) infinite; } }
@keyframes ciel-pulse { 50% { opacity: .5; } }
}
"#;
