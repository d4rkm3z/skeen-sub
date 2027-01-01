use crate::generate::MAX_FILE_BYTES;
use serde::{Deserialize, Serialize};
use std::fs::{File, symlink_metadata};
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::{Command, Stdio};

const MAX_URL_BYTES: usize = 8192;
const STATUS_BYTES: usize = 4;
const CONNECT_SECONDS: &str = "5";
const TRANSFER_SECONDS: &str = "15";
const USER_AGENT: &str = concat!("skeen-sub/", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Failure {
    LocalFile,
    InvalidFeed,
    HttpsUrl,
    HttpsTimeout,
    HttpsTls,
    HttpsRedirect,
    HttpsHttp,
    HttpsSize,
    HttpsTransport,
}

impl Failure {
    pub(crate) fn without_snapshot(self) -> &'static str {
        match self {
            Self::LocalFile => "Could not read the local feed. No accepted snapshot is available.",
            Self::InvalidFeed => {
                "The response is not a supported subscription. No accepted snapshot is available."
            }
            Self::HttpsUrl => {
                "Expected an owner-only file with one HTTPS URL. No accepted snapshot is available."
            }
            Self::HttpsTimeout => "HTTPS request timed out. No accepted snapshot is available.",
            Self::HttpsTls => {
                "HTTPS TLS verification or handshake failed. No accepted snapshot is available."
            }
            Self::HttpsRedirect => "HTTPS redirect was refused. No accepted snapshot is available.",
            Self::HttpsHttp => {
                "HTTPS request did not return HTTP 200. No accepted snapshot is available."
            }
            Self::HttpsSize => {
                "HTTPS response exceeded the size limit. No accepted snapshot is available."
            }
            Self::HttpsTransport => {
                "Could not complete the HTTPS transfer. No accepted snapshot is available."
            }
        }
    }
}

pub(crate) fn download(secret: &Path, ca: Option<&Path>) -> Result<Vec<u8>, Failure> {
    let url = read_url(secret)?;
    let mut command = Command::new("curl");
    command
        .args([
            "--disable",
            "--silent",
            "--globoff",
            "--proto",
            "=https",
            "--noproxy",
            "*",
            "--proxy",
            "",
            "--tlsv1.2",
            "--connect-timeout",
            CONNECT_SECONDS,
            "--max-time",
            TRANSFER_SECONDS,
            "--user-agent",
            USER_AGENT,
            "--header",
            "Accept-Encoding: identity",
            "--max-filesize",
            &MAX_FILE_BYTES.to_string(),
            "--write-out",
            "\n%{http_code}",
        ])
        .env_remove("SSLKEYLOGFILE");
    if let Some(ca) = ca {
        command.arg("--cacert").arg(ca);
    }
    let mut child = command
        .args(["--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Failure::HttpsTransport)?;
    // URL syntax is checked before it is embedded in a curl configuration line.
    let written = writeln!(child.stdin.take().expect("piped stdin"), "url = \"{url}\"");
    let limit = MAX_FILE_BYTES + STATUS_BYTES as u64;
    let mut response = Vec::new();
    let read = if written.is_ok() {
        child
            .stdout
            .take()
            .expect("piped stdout")
            .take(limit + 1)
            .read_to_end(&mut response)
    } else {
        written.map(|_| 0)
    };
    if read.is_err() || response.len() as u64 > limit {
        let _ = child.kill();
        let _ = child.wait();
        return Err(if read.is_err() {
            Failure::HttpsTransport
        } else {
            Failure::HttpsSize
        });
    }
    let status = child.wait().map_err(|_| Failure::HttpsTransport)?;
    if !status.success() {
        return Err(match status.code() {
            Some(28) => Failure::HttpsTimeout,
            Some(35 | 51 | 58 | 60 | 77) => Failure::HttpsTls,
            Some(63) => Failure::HttpsSize,
            _ => Failure::HttpsTransport,
        });
    }
    let (body, code) = response
        .split_at_checked(response.len().saturating_sub(STATUS_BYTES))
        .filter(|(_, suffix)| {
            suffix.len() == STATUS_BYTES
                && suffix[0] == b'\n'
                && suffix[1..].iter().all(u8::is_ascii_digit)
        })
        .ok_or(Failure::HttpsTransport)?;
    match code {
        b"\n200" => {
            response.truncate(body.len());
            Ok(response)
        }
        [b'\n', b'3', _, _] => Err(Failure::HttpsRedirect),
        _ => Err(Failure::HttpsHttp),
    }
}

fn read_url(path: &Path) -> Result<String, Failure> {
    let metadata = symlink_metadata(path).map_err(|_| Failure::HttpsUrl)?;
    if !metadata.is_file() || metadata.mode() & 0o077 != 0 || metadata.nlink() != 1 {
        return Err(Failure::HttpsUrl);
    }
    let mut text = String::new();
    File::open(path)
        .map_err(|_| Failure::HttpsUrl)?
        .take((MAX_URL_BYTES + 3) as u64)
        .read_to_string(&mut text)
        .map_err(|_| Failure::HttpsUrl)?;
    let url = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(&text);
    let authority = url
        .strip_prefix("https://")
        .and_then(|tail| tail.split(['/', '?']).next());
    if url.len() > MAX_URL_BYTES
        || !authority.is_some_and(|host| !host.is_empty() && !host.contains('@'))
        || !url
            .bytes()
            .all(|byte| matches!(byte, 0x21..=0x7e) && !matches!(byte, b'"' | b'\\' | b'#'))
    {
        return Err(Failure::HttpsUrl);
    }
    Ok(url.to_owned())
}
