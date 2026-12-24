//! AutoMix: DJ mixes from one song into the next. NOTICE.txt says where it comes from.

mod blend;
mod deck;
mod eq;
mod grid;
mod length;
mod loops;
mod overview;
mod plan;
mod track;

pub use blend::{Clock, Incoming, Mix};
pub use deck::Deck;
pub use grid::Grid;
pub use length::AUTO_BARS;
pub use loops::{
    CheckedBy, IN_REGION_SEC, Line, LoopPick, LoopPlan, LoopTimes, OUT_REGION_SEC, OUT_SEARCH_SEC,
    Region, SungSpans, mask_stats, plan_loop_mix, sung_spans,
};
pub use overview::{Picture, bands, picture};
pub use plan::{
    MIN_GRID_CONFIDENCE, Now, Plan, Style, effective_blend_bars, mix_out_window, plan,
    planned_bars, stretch_allowed,
};
pub use track::{
    ANALYSIS_VERSION, BeatSide, Camelot, LocalGrid, Track, VocalWindow, analyse, camelot_of,
    camelot_score,
};
