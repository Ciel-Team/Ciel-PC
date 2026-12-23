//! Reads the top of an Apple Music artist page: the photo, its animated version, the
//! artist's logo and the colours Apple chose.

use icu_normalizer::DecomposingNormalizerBorrowed;
use serde_json::{Value, json};

use super::motion::Motion;

type Rgb = [u8; 3];

const HERO_MOST: f64 = 4320.0;
const LOGO_MOST: f64 = 2400.0;
/// The width, height and shape a photo needs to fill the top of a page.
const BANNER: (f64, f64, f64) = (640.0, 240.0, 1.35);

/// The widest first.
const VIDEOS: [&str; 8] = [
    "motionArtistWide16x9",
    "motionArtistFullscreen16x9",
    "motionDetailWide",
    "motionArtistWide",
    "motionArtistSquare1x1",
    "motionSquareVideo1x1",
    "motionDetailSquare",
    "motionDetailTall",
];
const PICTURES: [&str; 8] = [
    "bannerUber",
    "storeFlowcase",
    "artistBanner",
    "superHeroWide",
    "centeredFullscreenBackground",
    "subscriptionHero",
    "heroPlaceholder",
    "vip",
];

#[derive(Clone, Debug, PartialEq)]
pub struct ArtistArt {
    pub picture: String,
    /// The picture is wide and large enough for the top of a page.
    pub is_banner: bool,
    pub motion: Option<Motion>,
    /// The artist's logo on a transparent background, and its width divided by its
    /// height.
    pub logo: Option<(String, f64)>,
    pub background: Rgb,
    /// Apple's colour for text on it.
    pub accent: Rgb,
    /// Apple's colour for the Play button, which few artists have.
    pub key: Option<Rgb>,
}

/// Names that differ only in case, accents or punctuation match ("A$AP" is "ASAP"), as on
/// the phone.
pub fn plain(name: &str) -> String {
    let name = name.replace('$', "s");
    let apart = DecomposingNormalizerBorrowed::new_nfd().normalize(&name);
    let letters = apart.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

fn color(value: &Value) -> Option<Rgb> {
    let digits = value.as_str().filter(|digits| digits.len() == 6)?;
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

fn size(picture: &Value) -> Option<(f64, f64)> {
    let side = |name: &str| picture[name].as_f64().filter(|side| *side > 0.0);
    Some((side("width")?, side("height")?))
}

/// Apple's image address has a size placeholder to fill in.
fn address(picture: &Value, most: f64, format: &str) -> Option<String> {
    let (width, height) = size(picture)?;
    let url = picture["url"].as_str().filter(|url| url.contains("{w}"))?;
    let wide = width.min(most);
    let url = url.replace("{w}", &wide.to_string());
    let url = url.replace("{h}", &(wide * height / width).round().to_string());
    Some(url.replace("{c}", "bb").replace("{f}", format))
}

/// The page's header, the only part that says whether there is a logo.
fn header(page: &Value) -> Option<&Value> {
    match page {
        Value::Array(parts) => parts.iter().find_map(header),
        Value::Object(parts) if parts.contains_key("artistLogo") => Some(page),
        Value::Object(parts) => parts.values().find_map(header),
        _ => None,
    }
}

impl ArtistArt {
    pub(super) fn of_page(page: &str) -> Option<Self> {
        let (_, data) = page.split_once("id=\"serialized-server-data\"")?;
        let (_, data) = data.split_once('>')?;
        let data: Value = serde_json::from_str(data.split("</script>").next()?).ok()?;
        let header = header(&data)?;
        let inner = |name: &str| {
            let part = &header[name];
            let part = part.get("dictionary").unwrap_or(part);
            part.is_object().then_some(part)
        };
        let picture = inner("artwork").or_else(|| inner("colorBackdropArtwork"))?;
        let mut videos = inner("videoArtwork").cloned().unwrap_or(json!({}));
        if let Some(Value::Object(wide)) = inner("wideVideoArtwork") {
            for (shape, video) in wide {
                videos[shape] = video.clone();
            }
        }
        let logo = inner("artistLogo").and_then(|logo| {
            let (width, height) = size(logo)?;
            Some((address(logo, LOGO_MOST, "png")?, width / height))
        });
        Some(Self {
            logo,
            key: color(&header["keyColor"]),
            ..Self::build(picture, &videos)?
        })
    }

    pub(super) fn of_catalogue(reply: &Value) -> Option<Self> {
        let about = &reply["data"][0]["attributes"];
        let mut pictures = PICTURES
            .iter()
            .map(|kind| &about["editorialArtwork"][*kind]);
        let picture = pictures.find(|picture| size(picture).is_some());
        Self::build(
            picture.unwrap_or(&about["artwork"]),
            &about["editorialVideo"],
        )
    }

    fn build(picture: &Value, videos: &Value) -> Option<Self> {
        let (width, height) = size(picture)?;
        // The video's first frame has its own colours.
        let mut shapes = VIDEOS.iter().map(|shape| &videos[*shape]);
        let frame = shapes.find(|video| video.is_object());
        let frame = frame.map_or(&Value::Null, |video| &video["previewFrame"]);
        let of = |name: &str| color(&frame[name]).or_else(|| color(&picture[name]));
        let background = of("bgColor")?;
        let (wide, high, shape) = BANNER;
        let crop = picture["crop"].as_str().unwrap_or_default().to_lowercase();
        let is_round = ["sr", "circle", "cc"].contains(&crop.as_str());
        Some(Self {
            picture: address(picture, HERO_MOST, "jpg")?,
            is_banner: width >= wide && height >= high && width / height >= shape && !is_round,
            motion: Motion::first(videos, &VIDEOS),
            logo: None,
            background,
            accent: of("textColor1").unwrap_or(background),
            key: None,
        })
    }

    /// Uses the catalogue's video, and its picture when the page has no wide banner.
    pub(super) fn with(self, more: Self) -> Self {
        let better = !self.is_banner && more.is_banner;
        Self {
            picture: if better { more.picture } else { self.picture },
            is_banner: self.is_banner || better,
            motion: more.motion.or(self.motion),
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(header: Value) -> Option<ArtistArt> {
        let data = json!([{ "data": { "sections": [{ "items": [header] }] } }]);
        let about = "type=\"application/json\" id=\"serialized-server-data\"";
        ArtistArt::of_page(&format!("<html><script {about}>{data}</script></html>"))
    }

    fn picture(width: u32, height: u32) -> Value {
        json!({
            "url": "https://a/{w}x{h}{c}.{f}", "width": width, "height": height,
            "bgColor": "1a2b3c", "textColor1": "f0e0d0",
        })
    }

    #[test]
    fn reads_the_photograph_the_lettering_and_the_colours() {
        let art = page(json!({
            "artistLogo": { "dictionary": picture(2000, 500) },
            "artwork": { "dictionary": picture(4320, 1080) },
            "keyColor": "FA2D48",
        }));
        let art = art.unwrap();
        assert_eq!(art.picture, "https://a/4320x1080bb.jpg");
        assert_eq!(art.logo, Some(("https://a/2000x500bb.png".into(), 4.0)));
        assert_eq!(
            (art.background, art.accent),
            ([26, 43, 60], [240, 224, 208])
        );
        assert_eq!(art.key, Some([250, 45, 72]));
        assert!(art.is_banner && art.motion.is_none());
    }

    #[test]
    fn prefers_the_wide_clip_and_takes_its_colours() {
        let wide = json!({
            "video": "https://a/wide",
            "previewFrame": { "bgColor": "40585a", "textColor1": "d3f6ea" },
        });
        let square = json!({ "video": "https://a/square" });
        let art = page(json!({
            "artistLogo": null,
            "artwork": null,
            "colorBackdropArtwork": { "dictionary": picture(400, 400) },
            "videoArtwork": { "dictionary": { "motionArtistSquare1x1": square } },
            "wideVideoArtwork": { "dictionary": { "motionArtistWide16x9": wide } },
        }));
        let art = art.unwrap();
        let motion = art.motion.clone().unwrap();
        assert_eq!(motion.url, "https://a/wide");
        assert_eq!(motion.spare.as_deref(), Some("https://a/square"));
        assert_eq!(
            (art.background, art.accent),
            ([64, 88, 90], [211, 246, 234])
        );
        assert!(art.logo.is_none() && !art.is_banner);

        let uber = json!({ "bannerUber": picture(3840, 2160) });
        let more = json!({ "data": [{ "attributes": { "editorialArtwork": uber } }] });
        let both = art.with(ArtistArt::of_catalogue(&more).unwrap());
        assert_eq!(both.picture, "https://a/3840x2160bb.jpg");
        assert_eq!(both.motion, Some(motion));
    }

    #[test]
    fn a_page_without_one_is_nothing() {
        assert_eq!(ArtistArt::of_page("<html></html>"), None);
        let broken = "<script id=\"serialized-server-data\">{nope</script>";
        assert_eq!(ArtistArt::of_page(broken), None);
        assert_eq!(page(json!({ "artistLogo": null, "artwork": {} })), None);
        assert_eq!(plain("Beyoncé!"), "beyonce");
    }
}
