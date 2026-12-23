//! Who is signed in: the cookies, the signature made from them, and the channels to choose from.

use std::thread;

use anyhow::{Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

use super::{
    client::{MUSIC, YouTube},
    read::{filled, find, find_all, list, string, text},
};

/// Any one of these can sign a request, in the order Google prefers.
const SIGNING: [&str; 3] = ["SAPISID", "__Secure-3PAPISID", "__Secure-1PAPISID"];
/// Google allows ten logins side by side, and the live ones need not be next to each other.
const MOST_LOGINS: usize = 10;
/// What the login's own channel has for a page id.
const OWN: &str = "own";

/// The sign-in itself. Kept sealed when saved, and never shown.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Cookies(Vec<(String, String)>);

impl Cookies {
    pub fn new(cookies: impl IntoIterator<Item = (String, String)>) -> Self {
        Self(cookies.into_iter().collect())
    }

    /// Missing until the sign-in is finished.
    pub fn signing_secret(&self) -> Option<&str> {
        SIGNING.iter().find_map(|name| {
            let mut cookies = self.0.iter();
            let found = cookies.find(|(n, value)| n == name && !value.is_empty());
            found.map(|(_, value)| value.as_str())
        })
    }

    pub(super) fn header(&self) -> String {
        let pairs: Vec<String> = self.0.iter().map(|(n, v)| format!("{n}={v}")).collect();
        pairs.join("; ")
    }

    /// Takes in one `Set-Cookie`, unless it only clears the cookie.
    pub(super) fn renew(&mut self, header: &str) {
        let pair = header.split(';').next().unwrap_or_default();
        let Some((name, value)) = pair.split_once('=') else {
            return;
        };
        let (name, value) = (name.trim(), value.trim());
        if value.is_empty() || value == "EXPIRED" {
            return;
        }
        match self.0.iter_mut().find(|(known, _)| known == name) {
            Some(known) => known.1 = value.to_owned(),
            None => self.0.push((name.to_owned(), value.to_owned())),
        }
    }
}

/// Google's request signature, as version 2 makes it.
pub(super) fn signature(seconds: u64, secret: &str, origin: &str) -> String {
    let digest = Sha1::digest(format!("{seconds} {secret} {origin}"));
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("SAPISIDHASH {seconds}_{hex}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    pub auth_user: String,
    /// Set for a brand channel.
    pub page_id: Option<String>,
}

impl Login {
    /// Reads a saved channel id, `<login>:<page or own>`.
    pub fn of_channel(id: &str) -> Self {
        let (auth_user, page) = id.split_once(':').unwrap_or(("0", OWN));
        Self {
            auth_user: auth_user.to_owned(),
            page_id: (page != OWN).then(|| page.to_owned()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channel {
    /// `<login>:<page or own>`, as version 2 saves the choice.
    pub id: String,
    pub name: String,
    pub handle: Option<String>,
    pub picture: Option<String>,
    pub login: Login,
    /// YouTube's own choice for this login.
    selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub email: Option<String>,
    pub channels: Vec<Channel>,
}

pub struct Accounts {
    pub list: Vec<Account>,
    /// The login YouTube Music's own page would use.
    web_login: Option<String>,
}

impl Accounts {
    /// Everything this sign-in can act as.
    pub fn read(youtube: &YouTube, cookies: &Cookies) -> Result<Self> {
        let login = |at: usize| {
            let login = Login {
                auth_user: at.to_string(),
                page_id: None,
            };
            youtube.signed_in(cookies.clone(), login)
        };
        let (logins, web_login) = thread::scope(|scope| {
            let reading = std::array::from_fn::<_, MOST_LOGINS, _>(|at| {
                let youtube = login(at);
                scope.spawn(move || read_login(&youtube, &at.to_string()))
            });
            let page = login(0).get(&format!("{MUSIC}/"));
            let logins = reading.map(|thread| thread.join().unwrap_or(Ok(None)));
            (logins, page.ok().as_deref().and_then(session_index))
        });
        let mut list: Vec<Account> = Vec::new();
        let mut problem = None;
        for login in logins {
            match login {
                Ok(Some(found)) if list.iter().all(|known| !same(known, &found)) => {
                    list.push(found);
                }
                Ok(_) => {}
                Err(error) => problem = problem.or(Some(error)),
            }
        }
        match problem {
            Some(error) if list.is_empty() => Err(error),
            _ => Ok(Self { list, web_login }),
        }
    }

    /// The channel chosen before, else the one YouTube Music itself would use.
    pub fn choose(&self, chosen: Option<&str>) -> Option<&Channel> {
        let mut all = self.list.iter().flat_map(|account| &account.channels);
        let before = all.find(|channel| Some(channel.id.as_str()) == chosen);
        before.or_else(|| {
            let uses = |account: &&Account| {
                let first = account.channels.first();
                first.map(|c| &c.login.auth_user) == self.web_login.as_ref()
            };
            let web = self.list.iter().find(uses).or(self.list.first())?;
            let mut channels = web.channels.iter();
            channels
                .find(|channel| channel.selected)
                .or(web.channels.first())
        })
    }
}

fn same(a: &Account, b: &Account) -> bool {
    a.email.is_some() && a.email == b.email
}

/// `None` when nobody is signed in at this place.
fn read_login(youtube: &YouTube, auth_user: &str) -> Result<Option<Account>> {
    let menu = match youtube.call("account/account_menu", json!({})) {
        Ok(menu) => menu,
        // YouTube answers 401 or 403 for a login that has expired.
        Err(error) if is_refusal(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    // The switcher isn't answered for every account; its own channel always exists.
    let switcher = youtube
        .call("account/accounts_list", json!({}))
        .unwrap_or_default();
    Ok(account(&menu, &switcher, auth_user))
}

fn is_refusal(error: &anyhow::Error) -> bool {
    let cause = error.downcast_ref::<ureq::Error>();
    matches!(cause, Some(ureq::Error::StatusCode(401 | 403)))
}

fn account(menu: &Value, switcher: &Value, auth_user: &str) -> Option<Account> {
    let header = find_all(menu, "activeAccountHeaderRenderer")
        .first()
        .copied()?;
    let name = filled(text(&header["accountName"])).unwrap_or_else(|| "YouTube Music".into());
    let email = filled(text(&header["email"]));
    let handle = filled(text(&header["channelHandle"]));
    let mut channels: Vec<Channel> = Vec::new();
    for item in find_all(switcher, "accountItem") {
        let page_id = string(find(item, "pageId"));
        let channel = Channel {
            id: channel_id(auth_user, page_id.as_deref()),
            name: text(&item["accountName"]),
            handle: filled(text(&item["channelHandle"]))
                .or_else(|| filled(text(&item["accountByline"]))),
            picture: picture(item),
            login: Login {
                auth_user: auth_user.to_owned(),
                page_id,
            },
            selected: item["isSelected"] == true,
        };
        if !channel.name.is_empty() && channels.iter().all(|known| known.id != channel.id) {
            channels.push(channel);
        }
    }
    if channels.is_empty() {
        channels.push(Channel {
            id: channel_id(auth_user, None),
            name: name.clone(),
            handle: handle.or_else(|| email.clone()),
            picture: picture(header),
            login: Login {
                auth_user: auth_user.to_owned(),
                page_id: None,
            },
            selected: true,
        });
    }
    Some(Account {
        name,
        email,
        channels,
    })
}

fn channel_id(auth_user: &str, page_id: Option<&str>) -> String {
    format!("{auth_user}:{}", page_id.unwrap_or(OWN))
}

fn picture(node: &Value) -> Option<String> {
    let sizes = list(&node["accountPhoto"]["thumbnails"]);
    string(&sizes.last()?["url"])
}

fn session_index(page: &str) -> Option<String> {
    let pattern = Regex::new(r#""SESSION_INDEX":"?(\d+)"#)
        .context("pattern")
        .ok()?;
    Some(pattern.captures(page)?[1].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cookies() -> Cookies {
        let pair = |(n, v): (&str, &str)| (n.to_owned(), v.to_owned());
        Cookies::new([("SID", "a"), ("__Secure-3PAPISID", "b")].map(pair))
    }

    #[test]
    fn signs_like_todays_app() {
        // sha1("1 secret https://music.youtube.com"), from Node's crypto.
        let expected = "SAPISIDHASH 1_5c1a23f2fa849fc88036fde98c6984531df9cbc9";
        assert_eq!(signature(1, "secret", MUSIC), expected);
    }

    #[test]
    fn keeps_renewed_cookies_and_ignores_cleared_ones() {
        let mut cookies = cookies();
        cookies.renew("SID=new; Path=/; Secure");
        cookies.renew("SIDCC=added; Path=/");
        cookies.renew("__Secure-3PAPISID=; Max-Age=0");
        assert_eq!(
            cookies.header(),
            "SID=new; __Secure-3PAPISID=b; SIDCC=added"
        );
        assert_eq!(cookies.signing_secret(), Some("b"));
    }

    fn two_channels() -> Accounts {
        let menu = json!({ "a": { "activeAccountHeaderRenderer": {
            "accountName": { "runs": [{ "text": "Sam" }] }, "email": { "simpleText": "s@example.org" },
        }}});
        let switcher = json!([
            { "accountItem": { "accountName": { "simpleText": "Sam" }, "isSelected": false } },
            { "accountItem": { "accountName": { "simpleText": "Band" }, "isSelected": true,
                "serviceEndpoint": { "token": { "pageId": "42" } } } },
        ]);
        Accounts {
            list: vec![
                account(&menu, &Value::Null, "1").unwrap(),
                account(&menu, &switcher, "2").unwrap(),
            ],
            web_login: session_index(r#"x "SESSION_INDEX":"2", y"#),
        }
    }

    #[test]
    fn chooses_the_saved_channel_then_youtubes_own() {
        let accounts = two_channels();
        let id = |chosen| accounts.choose(chosen).map(|c| c.id.as_str());
        assert_eq!(id(Some("1:own")), Some("1:own"));
        assert_eq!(id(None), Some("2:42"));
        assert_eq!(id(Some("9:gone")), Some("2:42"));
        for channel in accounts.list.iter().flat_map(|a| &a.channels) {
            assert_eq!(Login::of_channel(&channel.id), channel.login);
        }
    }

    #[test]
    fn nobody_is_signed_in_without_a_header() {
        let answer = json!({ "responseContext": {} });
        assert_eq!(account(&answer, &answer, "0"), None);
    }
}
