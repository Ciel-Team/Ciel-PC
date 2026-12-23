//! The phone's Google Drive backup, from the desktop: the same hidden app folder, with one
//! file for each month of listening and a manifest for each device.

use std::{
    collections::HashSet,
    io::{Read, Write},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::{presence::new_id, replay::Session};

pub const GOOGLE: &str = "https://www.googleapis.com";
const SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";
const CONSENT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const BOUNDARY: &str = "ciel-part-6f1d9a2c4b8e";

fn http() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .build()
        .into()
}

/// The reply's bytes, or what Google said was wrong.
fn taken(reply: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Vec<u8>> {
    let mut reply = reply.context("Google could not be reached")?;
    let status = reply.status();
    let body = reply
        .body_mut()
        .with_config()
        .limit(64 << 20)
        .read_to_vec()?;
    if status.is_success() {
        return Ok(body);
    }
    let said: Value = serde_json::from_slice(&body).unwrap_or_default();
    let why = said["error"]["message"]
        .as_str()
        .or_else(|| said["error_description"].as_str());
    bail!(
        "Google said no ({status}): {}",
        why.unwrap_or("no reason given")
    )
}

/// A secret for one sign-in.
pub fn one_time() -> String {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).expect("the system’s random numbers");
    BASE64_URL_SAFE_NO_PAD.encode(bytes)
}

/// The page where the listener lets Ciel use its folder, coming back to `redirect`.
pub fn consent_url(client: &str, redirect: &str, verifier: &str, state: &str) -> String {
    let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verifier));
    let asked = [
        ("client_id", client),
        ("redirect_uri", redirect),
        ("response_type", "code"),
        ("scope", SCOPE),
        ("access_type", "offline"),
        ("prompt", "consent"),
        ("code_challenge", challenge.as_str()),
        ("code_challenge_method", "S256"),
        ("state", state),
    ];
    let url = url::Url::parse_with_params(CONSENT, asked).expect("a fixed address");
    url.into()
}

/// The sign-in code in the browser's request line, or `None` for any other request.
pub fn code_in(request: &str, state: &str) -> Option<Result<String>> {
    let path = request.split_whitespace().nth(1)?;
    let url = url::Url::parse("http://127.0.0.1").ok()?.join(path).ok()?;
    let given = |name: &str| {
        let mut pairs = url.query_pairs();
        pairs
            .find(|(key, _)| key == name)
            .map(|(_, v)| v.into_owned())
    };
    if given("state")? != state {
        return None;
    }
    Some(given("code").context("Google sign-in was not allowed"))
}

fn token(form: &[(&str, &str)], wanted: &str) -> Result<String> {
    let body = taken(http().post(TOKEN).send_form(form.iter().copied()))?;
    let said: Value = serde_json::from_slice(&body)?;
    let token = said[wanted].as_str().context("Google sent no token")?;
    Ok(token.to_owned())
}

/// The lasting sign-in, from the code the browser came back with.
pub fn refresh_token(
    (client, secret): (&str, &str),
    redirect: &str,
    code: &str,
    verifier: &str,
) -> Result<String> {
    let form = [
        ("grant_type", "authorization_code"),
        ("client_id", client),
        ("client_secret", secret),
        ("redirect_uri", redirect),
        ("code", code),
        ("code_verifier", verifier),
    ];
    token(&form, "refresh_token")
}

pub fn access_token((client, secret): (&str, &str), refresh: &str) -> Result<String> {
    let form = [
        ("grant_type", "refresh_token"),
        ("client_id", client),
        ("client_secret", secret),
        ("refresh_token", refresh),
    ];
    token(&form, "access_token")
}

/// One phone or computer that has backed up.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub updated_at: i64,
    /// Its months of listening: the month and the file's id.
    pub months: Vec<(String, String)>,
    manifest_file: String,
    manifest: Value,
}

pub struct Drive {
    pub root: String,
    pub token: String,
}

impl Drive {
    fn get(&self, url: &str) -> Result<Vec<u8>> {
        let bearer = format!("Bearer {}", self.token);
        taken(http().get(url).header("Authorization", &bearer).call())
    }

    fn files(&self) -> Result<Vec<Value>> {
        let (mut files, mut page) = (Vec::new(), String::new());
        loop {
            let url = url::Url::parse_with_params(
                &format!("{}/drive/v3/files", self.root),
                [
                    ("spaces", "appDataFolder"),
                    ("q", "trashed = false"),
                    ("fields", "nextPageToken,files(id,appProperties)"),
                    ("pageSize", "1000"),
                    ("pageToken", page.as_str()),
                ]
                .iter()
                .filter(|(_, value)| !value.is_empty()),
            )?;
            let said: Value = serde_json::from_slice(&self.get(url.as_str())?)?;
            files.extend(said["files"].as_array().into_iter().flatten().cloned());
            match said["nextPageToken"].as_str() {
                Some(next) => page = next.to_owned(),
                None => return Ok(files),
            }
        }
    }

    /// A file's JSON, which is kept gzipped.
    fn download(&self, id: &str) -> Result<Value> {
        let bytes = self.get(&format!("{}/drive/v3/files/{id}?alt=media", self.root))?;
        let mut plain = Vec::new();
        GzDecoder::new(bytes.as_slice()).read_to_end(&mut plain)?;
        Ok(serde_json::from_slice(&plain)?)
    }

    fn put(
        &self,
        name: &str,
        properties: Value,
        data: &Value,
        existing: Option<&str>,
    ) -> Result<()> {
        let mut metadata =
            json!({ "name": name, "mimeType": "application/gzip", "appProperties": properties });
        if existing.is_none() {
            metadata["parents"] = json!(["appDataFolder"]);
        }
        let head = format!(
            "--{BOUNDARY}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n\
             --{BOUNDARY}\r\nContent-Type: application/gzip\r\n\r\n"
        );
        let mut packed = GzEncoder::new(head.into_bytes(), Compression::default());
        // The head is already in the buffer; only what is written from here is packed.
        packed.write_all(&serde_json::to_vec(data)?)?;
        let mut body = packed.finish()?;
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--").as_bytes());

        let request = match existing {
            None => http().post(format!("{}/upload/drive/v3/files", self.root)),
            Some(id) => http().patch(format!("{}/upload/drive/v3/files/{id}", self.root)),
        };
        let request = request
            .query("uploadType", "multipart")
            .header("Authorization", &format!("Bearer {}", self.token))
            .header(
                "Content-Type",
                &format!("multipart/related; boundary={BOUNDARY}"),
            );
        taken(request.send(body.as_slice())).map(drop)
    }

    /// Everything that has backed up, newest first.
    pub fn devices(&self) -> Result<Vec<Device>> {
        let files = self.files()?;
        let of = |file: &Value, key: &str| file["appProperties"][key].as_str().map(str::to_owned);
        let mut devices = Vec::new();
        for file in &files {
            let (Some(file_id), Some(id)) = (file["id"].as_str(), of(file, "deviceId")) else {
                continue;
            };
            if of(file, "kind").as_deref() != Some("device") {
                continue;
            }
            let manifest = self.download(file_id)?;
            let months = files
                .iter()
                .filter(|f| of(f, "kind").as_deref() == Some("replay"))
                .filter(|f| of(f, "deviceId").as_deref() == Some(&id))
                .filter_map(|f| Some((of(f, "month")?, f["id"].as_str()?.to_owned())))
                .filter(|(month, _)| !manifest["months"][month].is_null())
                .collect();
            devices.push(Device {
                name: manifest["name"].as_str().unwrap_or_default().to_owned(),
                updated_at: manifest["updatedAt"].as_i64().unwrap_or(0),
                manifest_file: file_id.to_owned(),
                id,
                months,
                manifest,
            });
        }
        devices.sort_by_key(|device| -device.updated_at);
        Ok(devices)
    }

    /// What `device` holds, in the local backup's shape, for `backup::read`.
    pub fn fetch(&self, device: &Device) -> Result<Value> {
        let months = device.months.iter().map(|(_, file)| self.download(file));
        Ok(json!({
            "app": "ciel",
            "settings": device.manifest["settings"],
            "listening": months.collect::<Result<Vec<_>>>()?,
        }))
    }

    /// Uploads this computer's listening and settings. Nothing in Drive is deleted. Gives
    /// back the id it is now known by, and how many months changed.
    pub fn push(
        &self,
        me: &str,
        name: &str,
        version: &str,
        files: &[(&str, &Value)],
        mut sessions: Vec<Session>,
    ) -> Result<(String, usize)> {
        let devices = self.devices()?;
        let mine = devices.iter().find(|device| device.id == me);
        // A phone that restored as this computer owns that entry now, so start a new one.
        let taken_over = mine.is_some_and(|device| device.manifest["ownerInstall"] != me);
        let me = if taken_over { new_id() } else { me.to_owned() };
        let mine = mine.filter(|_| !taken_over);

        // A play restored here from another device stays that device's, or the phone would
        // count it twice.
        let mut elsewhere = HashSet::new();
        for device in devices.iter().filter(|device| device.id != me) {
            for (_, file) in &device.months {
                let month = self.download(file)?;
                let plays = month["history"].as_array().into_iter().flatten();
                elsewhere.extend(plays.filter_map(|play| play["id"].as_str().map(str::to_owned)));
            }
        }
        sessions.retain(|session| !elsewhere.contains(&session.id));

        let export = super::write(version, files, &sessions);
        let mut held = mine
            .and_then(|device| device.manifest["months"].as_object().cloned())
            .unwrap_or_else(Map::new);
        let mut changed = 0;
        for month in export["listening"].as_array().into_iter().flatten() {
            let Some(at) = month["month"].as_str() else {
                continue;
            };
            let digest = Sha256::digest(serde_json::to_vec(month)?);
            let hash: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
            let file = mine.and_then(|device| device.months.iter().find(|(m, _)| m == at));
            if file.is_some() && held.get(at).and_then(Value::as_str) == Some(&hash) {
                continue;
            }
            self.put(
                &format!("replay-{me}-{at}.json.gz"),
                json!({ "kind": "replay", "deviceId": me, "month": at }),
                month,
                file.map(|(_, id)| id.as_str()),
            )?;
            held.insert(at.to_owned(), json!(hash));
            changed += 1;
        }
        let manifest = json!({
            "schema": 1,
            "deviceId": me,
            "name": name,
            "ownerInstall": me,
            "updatedAt": chrono::Utc::now().timestamp_millis(),
            "versionName": version,
            "months": held,
            "settings": export["settings"],
        });
        self.put(
            &format!("device-{me}.json.gz"),
            json!({ "kind": "device", "deviceId": me }),
            &manifest,
            mine.map(|device| device.manifest_file.as_str()),
        )?;
        Ok((me, changed))
    }
}

#[cfg(test)]
mod tests;
