//! The pages, one for each route.

mod accounts;
mod artist;
mod browse;
mod downloads;
mod explore;
mod home;
mod kept;
mod library;
mod list;
mod local;
pub mod party;
mod radio;
pub mod replay;
mod search;
pub mod settings;
mod spotify;
mod studio;
mod year_by_year;

use dioxus::prelude::*;

use crate::nav::Route;
use crate::ui::header::PageHeader as Header;

#[component]
pub fn Page(route: Route) -> Element {
    match route {
        Route::Home => rsx! { home::Home {} },
        Route::Explore => rsx! { explore::Explore {} },
        Route::Moods => rsx! { browse::Moods {} },
        Route::Browse { id, params, title } => rsx! { browse::Browse { id, params, title } },
        Route::Search => rsx! { search::Search {} },
        Route::Album(id) => rsx! { list::Album { id } },
        Route::Playlist(id) => rsx! { list::Playlist { id } },
        Route::Artist(id) => rsx! { artist::Artist { id } },
        Route::Library => rsx! { library::Library {} },
        Route::Studio => rsx! { studio::Studio {} },
        Route::YearByYear => rsx! { year_by_year::YearByYear {} },
        Route::Section(section) => rsx! { library::Section { section } },
        Route::LocalMusic => rsx! { local::LocalMusic {} },
        Route::Downloads => rsx! { downloads::Downloads {} },
        Route::Replay => rsx! { replay::Replay {} },
        Route::Party => rsx! { party::Party {} },
        Route::Spotify => rsx! { spotify::SpotifyHome {} },
        Route::SpotifyPlaylist(id) => {
            rsx! { spotify::SpotifyPlaylist { key: "{id}", id: id } }
        }
        Route::Import => rsx! { accounts::Import {} },
        Route::ImportFrom(service) => {
            rsx! { accounts::ImportFrom { key: "{service}", service: service } }
        }
        Route::Settings => rsx! { settings::Settings {} },
        Route::Setting(which) => rsx! { settings::Setting { which } },
        Route::Radio => rsx! { radio::Radio {} },
    }
}
