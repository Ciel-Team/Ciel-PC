//! Decides the full-screen layout from what is showing.

use crate::panel::Side;

const CHROME: &str = "grid size-8 place-items-center rounded-full text-secondary transition-[background-color,color] duration-100 ease-in-out hover:bg-quinary hover:text-primary";
const GLASSY_CHROME: &str = "grid size-8 place-items-center rounded-full bg-white/10 text-secondary ring-1 ring-white/18 [backdrop-filter:blur(18px)_saturate(1.5)] shadow-[inset_0_1px_0_rgba(255,255,255,0.22)] transition-[background-color,color] duration-100 ease-in-out hover:bg-white/18 hover:text-primary";
const PILL: &str = "grid size-8 flex-none place-items-center rounded-full bg-quinary text-primary hover:bg-quaternary";
const GLASSY_PILL: &str = "grid size-8 flex-none place-items-center rounded-full bg-white/12 text-primary ring-1 ring-white/20 [backdrop-filter:blur(18px)_saturate(1.5)] shadow-[inset_0_1px_0_rgba(255,255,255,0.22)] hover:bg-white/20";

#[derive(Clone, PartialEq)]
pub(super) struct Layout {
    /// The music video is showing in place of the cover.
    pub video: bool,
    pub lyrics: bool,
    pub up_next: bool,
    /// The video fills the window: on its own, or with the lyrics over it.
    pub theater: bool,
    pub glassy_setting: bool,
    /// The pointer has been still over a video, so the controls are hidden.
    pub resting: bool,
}

impl Layout {
    pub fn new(
        video: bool,
        side: Option<Side>,
        playing: bool,
        idle: bool,
        glassy_setting: bool,
    ) -> Self {
        let lyrics = side == Some(Side::Lyrics);
        let up_next = side == Some(Side::UpNext);
        let theater = video && !up_next;
        Self {
            video,
            lyrics,
            up_next,
            theater,
            glassy_setting,
            resting: theater && playing && idle,
        }
    }

    /// The lyrics lie over a playing video.
    pub fn video_lyrics(&self) -> bool {
        self.video && self.lyrics
    }

    /// Lyrics or Up Next sit in a second column beside the cover.
    pub fn two_columns(&self) -> bool {
        (!self.video && self.lyrics) || self.up_next
    }

    /// Added to anything that hides while the pointer is still.
    pub fn hidden(&self) -> &'static str {
        match self.resting {
            true => " pointer-events-none opacity-0",
            false => "",
        }
    }

    fn glassy(&self) -> bool {
        self.glassy_setting && !self.theater
    }

    /// The small round buttons around the edges.
    pub fn chrome(&self) -> &'static str {
        if self.glassy() { GLASSY_CHROME } else { CHROME }
    }

    /// The round buttons beside the song's name.
    pub fn pill(&self) -> &'static str {
        if self.glassy() { GLASSY_PILL } else { PILL }
    }

    /// A button at a corner.
    pub fn corner(&self) -> String {
        format!(
            "absolute z-3 {} transition-[background-color,color,opacity,right] duration-300 ease-panel{}",
            self.chrome(),
            self.hidden()
        )
    }

    /// Where the full-screen toggle sits: clear of the lyrics over a video.
    pub fn right(&self) -> &'static str {
        match self.video_lyrics() {
            true => "right-5 sm:right-[360px]",
            false => "right-5",
        }
    }

    /// Where the video quality menu sits, beside that toggle.
    pub fn quality_right(&self) -> &'static str {
        match self.video_lyrics() {
            true => "right-15 sm:right-[400px]",
            false => "right-15",
        }
    }

    /// The block holding the cover, the controls and the second column.
    pub fn body(&self) -> String {
        if self.theater {
            let clear_of_lyrics = if self.video_lyrics() {
                " sm:pe-[364px]"
            } else {
                ""
            };
            return format!(
                "absolute inset-x-0 bottom-0 flex justify-center bg-[linear-gradient(to_top,rgb(0_0_0/0.72),rgb(0_0_0/0.35)_55%,transparent)] px-6 pt-32 pb-16 transition-[opacity,padding] duration-300 ease-panel{}{clear_of_lyrics}",
                self.hidden()
            );
        }
        let columns = match self.two_columns() {
            true => {
                "grid-cols-[var(--art)_minmax(0,38vw)] max-md:grid-cols-[minmax(0,1fr)] max-md:grid-rows-[minmax(0,1fr)_auto] max-md:items-stretch max-md:gap-y-4"
            }
            false => "grid-cols-[var(--art)]",
        };
        format!(
            "grid h-full items-center justify-center gap-x-[clamp(48px,7vw,144px)] px-[clamp(24px,9vw,144px)] py-16 max-md:px-6 max-md:pb-18 {columns}"
        )
    }
}
