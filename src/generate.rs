use base64::{Engine, engine::general_purpose};
use percent_encoding::percent_decode_str;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet, btree_map::Entry};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;

pub(crate) const MAX_FILE_BYTES: u64 = 1024 * 1024;
pub(crate) const MAX_NODES: usize = 1024;
const MAX_SOURCES: usize = 16;
const MAX_BINDINGS: usize = 64;
const MAX_URI_BYTES: usize = 8192;
const BAD_URI: &str = "Invalid or unsupported proxy URI.";
pub(crate) type Result<T> = std::result::Result<T, &'static str>;
type Bindings<'a> = BTreeMap<&'a str, HashSet<&'a str>>;

#[derive(Clone, Copy)]
pub(crate) enum Input<'a> {
    File(&'a Path),
    Https(&'a Path),
}

pub fn run(args: &[OsString]) -> Result<()> {
    let [template, group, output, inputs @ ..] = args else {
        return Err("Invalid generate arguments. Run 'skeen-sub --help' for usage.");
    };
    let request = Request::new(Path::new(template), group, inputs)?;
    let mut nodes = Vec::new();
    let mut count = 0;
    for (id, input) in &request.sources {
        let Input::File(path) = input else {
            return Err("HTTPS sources require the update command.");
        };
        let (_, source) = read_source(id, path)?;
        count += source.len();
        if count > MAX_NODES {
            return Err("Too many proxy nodes.");
        }
        nodes.push(source);
    }
    let config = request.render(nodes)?;
    write_candidate(Path::new(output), &config)
}

pub(crate) struct Request<'a> {
    template: &'a Path,
    pub(crate) sources: Vec<(&'a str, Input<'a>)>,
    pub(crate) ca: Option<&'a Path>,
    bindings: Bindings<'a>,
}

impl<'a> Request<'a> {
    pub(crate) fn new(
        template: &'a Path,
        group: &'a OsString,
        inputs: &'a [OsString],
    ) -> Result<Self> {
        let split = inputs
            .chunks(2)
            .position(|pair| matches!(pair[0].to_str(), Some("--bind" | "--https" | "--ca-file")))
            .map_or(inputs.len(), |index| 2 * index);
        let (sources, mut options) = inputs.split_at(split);
        if !sources.len().is_multiple_of(2) {
            return Err("Expected source ID and file pairs.");
        }
        let group = group
            .to_str()
            .filter(|tag| !tag.is_empty())
            .ok_or("Invalid group tag.")?;
        let mut ids = HashSet::new();
        let mut paths = Vec::new();
        let mut add_source = |id: &'a OsString, input| {
            let id = id
                .to_str()
                .filter(|id| valid_id(id))
                .ok_or("Invalid source ID.")?;
            if !ids.insert(id) {
                return Err("Duplicate source ID.");
            }
            if paths.len() == MAX_SOURCES {
                return Err("Too many sources.");
            }
            paths.push((id, input));
            Ok(())
        };
        for pair in sources.chunks_exact(2) {
            add_source(&pair[0], Input::File(Path::new(&pair[1])))?;
        }
        let mut binding_args = Vec::new();
        let mut ca = None;
        let mut has_https = false;
        while let [flag, rest @ ..] = options {
            options = match (flag.to_str(), rest) {
                (Some("--https"), [id, file, remaining @ ..]) => {
                    add_source(id, Input::Https(Path::new(file)))?;
                    has_https = true;
                    remaining
                }
                (Some("--bind"), [tag, id, remaining @ ..])
                    if binding_args.len() < MAX_BINDINGS =>
                {
                    binding_args.push((tag, id));
                    remaining
                }
                (Some("--ca-file"), [file, remaining @ ..]) if ca.is_none() => {
                    ca = Some(Path::new(file));
                    remaining
                }
                _ => return Err("Invalid source or group option."),
            };
        }
        if paths.is_empty() {
            return Err("Expected at least one source.");
        }
        if ca.is_some() && !has_https {
            return Err("--ca-file requires an HTTPS source.");
        }
        let bindings = parse_bindings(group, &ids, &binding_args)?;
        Ok(Self {
            template,
            sources: paths,
            ca,
            bindings,
        })
    }

    pub(crate) fn render(&self, nodes: Vec<Vec<Value>>) -> Result<Value> {
        if nodes.iter().map(Vec::len).sum::<usize>() > MAX_NODES {
            return Err("Too many proxy nodes.");
        }
        let mut config: Value =
            serde_json::from_slice(&read(self.template)?).map_err(|_| "Invalid template JSON.")?;
        let sources = self.sources.iter().map(|(id, _)| *id).zip(nodes).collect();
        merge(&mut config, &self.bindings, sources)?;
        Ok(config)
    }
}

fn parse_bindings<'a>(
    primary: &'a str,
    ids: &HashSet<&'a str>,
    args: &[(&'a OsString, &'a OsString)],
) -> Result<Bindings<'a>> {
    if args.is_empty() {
        return Ok(BTreeMap::from([(primary, ids.clone())]));
    }
    let mut bindings = Bindings::new();
    let mut assigned = HashSet::new();
    for (tag, id) in args {
        let tag = tag
            .to_str()
            .filter(|tag| !tag.is_empty())
            .ok_or("Invalid group tag.")?;
        let id = id
            .to_str()
            .filter(|id| ids.contains(id))
            .ok_or("Unknown source in binding.")?;
        if !bindings.entry(tag).or_default().insert(id) {
            return Err("Duplicate group binding.");
        }
        assigned.insert(id);
    }
    if !bindings.contains_key(primary) || assigned != *ids {
        return Err("Bind the primary group and every source explicitly.");
    }
    Ok(bindings)
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

pub(crate) fn read(path: &Path) -> Result<Vec<u8>> {
    if !fs::metadata(path).is_ok_and(|info| info.is_file()) {
        return Err("Input must be a readable regular file.");
    }
    let file = File::open(path).map_err(|_| "Could not open input file.")?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read input file.")?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("Input exceeds the size limit.");
    }
    Ok(bytes)
}

pub(crate) fn read_source(id: &str, path: &Path) -> Result<(Vec<u8>, Vec<Value>)> {
    let body = read(path)?;
    let nodes = parse(id, &body, MAX_NODES)?;
    Ok((body, nodes))
}

fn decode_base64(bytes: &[u8]) -> Option<Vec<u8>> {
    use general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
    [STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD]
        .iter()
        .find_map(|engine| engine.decode(bytes).ok())
}

pub(crate) fn parse(id: &str, body: &[u8], remaining: usize) -> Result<Vec<Value>> {
    let text = std::str::from_utf8(body).map_err(|_| "Subscription must be UTF-8.")?;
    let text = text.trim_start_matches('\u{feff}').trim();
    let decoded;
    let text = if text.contains("://") {
        text
    } else {
        let compact: Vec<_> = text.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
        decoded = decode_base64(&compact).ok_or("Invalid Base64 subscription.")?;
        std::str::from_utf8(&decoded).map_err(|_| "Subscription must be UTF-8.")?
    };
    let mut endpoints = BTreeMap::<_, BTreeMap<_, Value>>::new();
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    for (index, line) in lines.enumerate() {
        if index == remaining {
            return Err("Too many proxy nodes.");
        }
        let (tag, node) = parse_uri(id, line)?;
        // Fingerprint the parsed settings so URI spelling and display names do not affect tags.
        let settings = serde_json::to_vec(&node).map_err(|_| "Could not encode proxy settings.")?;
        let fingerprint = general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(settings));
        match endpoints.entry(tag).or_default().entry(fingerprint) {
            Entry::Vacant(entry) => {
                entry.insert(node);
            }
            Entry::Occupied(entry) if entry.get() != &node => {
                return Err("Conflicting proxy profile fingerprints.");
            }
            Entry::Occupied(_) => {}
        }
    }
    if endpoints.is_empty() {
        return Err("Subscription is empty.");
    }
    let mut nodes = Vec::new();
    for (tag, profiles) in endpoints {
        let shared = profiles.len() > 1;
        for (fingerprint, mut node) in profiles {
            if shared {
                node["tag"] = json!(format!("{tag}~{fingerprint}"));
            }
            nodes.push(node);
        }
    }
    Ok(nodes)
}

fn decode_component(value: &str) -> Result<String> {
    let bytes = value.as_bytes();
    for (index, _) in bytes.iter().enumerate().filter(|(_, c)| **c == b'%') {
        if !bytes
            .get(index + 1..index + 3)
            .is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit))
        {
            return Err(BAD_URI);
        }
    }
    percent_decode_str(value)
        .decode_utf8()
        .ok()
        .filter(|value| !value.chars().any(char::is_control))
        .map(|value| value.into_owned())
        .ok_or(BAD_URI)
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

fn endpoint(value: &str) -> Result<(String, u16)> {
    let (host, port) = value.rsplit_once(':').ok_or(BAD_URI)?;
    if !port.bytes().all(|c| c.is_ascii_digit()) {
        return Err(BAD_URI);
    }
    let port = port
        .parse::<u16>()
        .ok()
        .filter(|port| *port > 0)
        .ok_or(BAD_URI)?;
    let host = if let Some(ip) = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
    {
        ip.parse::<Ipv6Addr>().map_err(|_| BAD_URI)?.to_string()
    } else if let Ok(ip) = host.parse::<Ipv4Addr>() {
        ip.to_string()
    } else if valid_host(host) {
        host.to_ascii_lowercase()
    } else {
        return Err(BAD_URI);
    };
    Ok((host, port))
}

fn parse_uri(id: &str, line: &str) -> Result<(String, Value)> {
    if line.len() > MAX_URI_BYTES || line.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(BAD_URI);
    }
    let (scheme, tail) = line.split_once("://").ok_or(BAD_URI)?;
    let (head, _) = tail.split_once('#').unwrap_or((tail, ""));
    let (authority, query) = head.split_once('?').ok_or(BAD_URI)?;
    let (credential, address) = authority.split_once('@').ok_or(BAD_URI)?;
    let (host, port) = endpoint(address.strip_suffix('/').unwrap_or(address))?;
    let tag = if host.contains(':') {
        format!("{id}@[{host}]:{port}")
    } else {
        format!("{id}@{host}:{port}")
    };
    let mut options = BTreeMap::new();
    for field in query.split('&') {
        let (key, value) = field.split_once('=').ok_or(BAD_URI)?;
        if options.insert(key, decode_component(value)?).is_some() {
            return Err(BAD_URI);
        }
    }
    let server_name = options
        .remove("sni")
        .filter(|sni| valid_host(sni))
        .ok_or(BAD_URI)?;
    let mut node = json!({
        "type": scheme, "tag": tag, "server": host, "server_port": port,
        "tls": {"enabled": true, "server_name": server_name}
    });
    match scheme {
        "vless" => add_vless(&mut node, &mut options, credential)?,
        "hysteria2" | "hy2" => {
            let password = decode_component(credential)?;
            if password.is_empty() {
                return Err(BAD_URI);
            }
            node["type"] = json!("hysteria2");
            node["password"] = json!(password);
        }
        _ => return Err(BAD_URI),
    }
    if !options.is_empty() {
        return Err(BAD_URI);
    }
    Ok((tag, node))
}

fn add_vless(
    node: &mut Value,
    options: &mut BTreeMap<&str, String>,
    credential: &str,
) -> Result<()> {
    let uuid = decode_component(credential)?;
    if uuid.len() != 36
        || !uuid.bytes().enumerate().all(|(i, byte)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
        || options
            .remove("encryption")
            .is_some_and(|value| value != "none")
    {
        return Err(BAD_URI);
    }
    node["uuid"] = json!(uuid);
    if let Some(fingerprint) = options.remove("fp") {
        if !matches!(fingerprint.as_str(), "chrome" | "firefox") {
            return Err(BAD_URI);
        }
        node["tls"]["utls"] = json!({"enabled": true, "fingerprint": fingerprint});
    }
    let transport = options.remove("type");
    match (options.remove("security").as_deref(), transport.as_deref()) {
        (Some("tls"), Some("ws")) => {
            let path = options
                .remove("path")
                .filter(|value| value.starts_with('/'))
                .ok_or(BAD_URI)?;
            node["transport"] = json!({"type": "ws", "path": path});
        }
        (Some("tls"), Some("grpc")) => {
            let service = options
                .remove("serviceName")
                .filter(|value| !value.is_empty())
                .ok_or(BAD_URI)?;
            node["transport"] = json!({"type": "grpc", "service_name": service});
        }
        (Some("reality"), Some("tcp" | "raw") | None) => {
            if options
                .remove("headerType")
                .is_some_and(|header_type| header_type != "none")
            {
                return Err(BAD_URI);
            }
            let key = options
                .remove("pbk")
                .filter(|value| {
                    general_purpose::URL_SAFE_NO_PAD
                        .decode(value)
                        .is_ok_and(|bytes| bytes.len() == 32)
                })
                .ok_or(BAD_URI)?;
            let short_id = options
                .remove("sid")
                .filter(|value| {
                    value.len() <= 16
                        && value.len().is_multiple_of(2)
                        && value.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
                .ok_or(BAD_URI)?;
            if node["tls"]["utls"].is_null() {
                return Err(BAD_URI);
            }
            node["tls"]["reality"] =
                json!({"enabled": true, "public_key": key, "short_id": short_id});
            if let Some(flow) = options.remove("flow") {
                if flow != "xtls-rprx-vision" {
                    return Err(BAD_URI);
                }
                node["flow"] = json!(flow);
            }
        }
        _ => return Err(BAD_URI),
    }
    Ok(())
}

fn merge(
    config: &mut Value,
    bindings: &Bindings<'_>,
    sources: Vec<(&str, Vec<Value>)>,
) -> Result<()> {
    let mut tags = HashSet::new();
    if let Some(endpoints) = config.get("endpoints") {
        for endpoint in endpoints.as_array().ok_or("Invalid template endpoints.")? {
            add_tag(&mut tags, endpoint)?;
        }
    }
    let outbounds = config
        .get_mut("outbounds")
        .and_then(Value::as_array_mut)
        .ok_or("Template must contain an outbounds array.")?;
    let mut group_indices = BTreeMap::new();
    for (index, node) in outbounds.iter().enumerate() {
        let tag = add_tag(&mut tags, node)?;
        group_indices.insert(tag.to_owned(), index);
    }
    let mut source_tags = Vec::new();
    for (id, nodes) in &sources {
        let added = nodes
            .iter()
            .map(|node| add_tag(&mut tags, node))
            .collect::<Result<Vec<_>>>()?;
        source_tags.push((*id, added));
    }
    for (&group, ids) in bindings {
        let index = group_indices
            .get(group)
            .ok_or("Group not found in template.")?;
        let added = source_tags
            .iter()
            .filter(|(id, _)| ids.contains(id))
            .flat_map(|(_, tags)| tags.iter().copied());
        populate_group(&mut outbounds[*index], group, &tags, added)?;
    }
    outbounds.extend(sources.into_iter().flat_map(|(_, nodes)| nodes));
    Ok(())
}

fn populate_group<'a>(
    outbound: &mut Value,
    tag: &str,
    tags: &HashSet<String>,
    added: impl Iterator<Item = &'a str>,
) -> Result<()> {
    let default = match outbound["type"].as_str() {
        Some("selector") => outbound.get("default").cloned(),
        Some("urltest") => None,
        _ => return Err("Selected outbound must be a selector or urltest."),
    };
    let members = outbound
        .get_mut("outbounds")
        .and_then(Value::as_array_mut)
        .ok_or("Group must contain an outbounds array.")?;
    let mut seen = HashSet::new();
    for member in members.iter() {
        let member = member.as_str().ok_or("Invalid group member.")?;
        if member == tag || !tags.contains(member) || !seen.insert(member.to_owned()) {
            return Err("Invalid group member.");
        }
    }
    for member in added {
        if seen.insert(member.to_owned()) {
            members.push(json!(member));
        }
    }
    if let Some(default) = default {
        let tag = default.as_str().ok_or("Invalid selector default.")?;
        if !tag.is_empty() && !seen.contains(tag) {
            return Err("Selector default must reference a member.");
        }
    }
    Ok(())
}

fn add_tag<'a>(tags: &mut HashSet<String>, node: &'a Value) -> Result<&'a str> {
    let tag = node
        .get("tag")
        .and_then(Value::as_str)
        .filter(|tag| !tag.is_empty())
        .ok_or("Expected a non-empty outbound or endpoint tag.")?;
    if !tags.insert(tag.to_owned()) {
        return Err("Conflicting outbound or endpoint tag.");
    }
    Ok(tag)
}

fn write_candidate(path: &Path, config: &Value) -> Result<()> {
    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut file =
        tempfile::NamedTempFile::new_in(directory).map_err(|_| "Could not stage candidate.")?;
    let bytes = candidate_bytes(config)?;
    file.write_all(&bytes)
        .and_then(|()| file.as_file().sync_all())
        .map_err(|_| "Could not write candidate.")?;
    file.persist_noclobber(path)
        .map_err(|_| "Could not create candidate. Use a new output path.")?;
    Ok(())
}

pub(crate) fn candidate_bytes(config: &Value) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(config).map_err(|_| "Could not render candidate.")?;
    bytes.push(b'\n');
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_distinct_profiles_at_the_same_endpoint_with_stable_tags() {
        let fixture = include_str!("../tests/fixtures/subscriptions/vless-base64.decoded.txt");
        let first = fixture.trim();
        let second = first.replace("sid=0123abcd", "sid=0123abce");
        let third = first.replace("sid=0123abcd", "sid=0123abcf");
        let renamed = first.replace("#Mock%20Node", "#Another%20label");
        let feed = format!("{first}\n{second}\n{renamed}");
        let nodes = parse("mock", feed.as_bytes(), MAX_NODES).unwrap();
        assert_eq!(nodes.len(), 2);
        assert_ne!(nodes[0]["tag"], nodes[1]["tag"]);
        for node in &nodes {
            let tag = node["tag"].as_str().unwrap();
            assert!(tag.starts_with("mock@raw.example.invalid:443~"));
            assert!(!tag.contains("22222222-2222-4222-8222-222222222222"));
        }

        let reordered = format!("{second}\n{first}");
        assert_eq!(
            parse("mock", reordered.as_bytes(), MAX_NODES),
            Ok(nodes.clone())
        );
        let expanded = format!("{third}\n{reordered}");
        let expanded = parse("mock", expanded.as_bytes(), MAX_NODES).unwrap();
        assert_eq!(expanded.len(), 3);
        assert!(nodes.iter().all(|node| expanded.contains(node)));
        assert_eq!(
            parse("mock", feed.as_bytes(), 2),
            Err("Too many proxy nodes.")
        );
    }

    #[test]
    fn reality_tcp_accepts_the_explicit_default_header_only() {
        let fixture = include_str!("../tests/fixtures/subscriptions/vless-base64.decoded.txt");
        let (head, label) = fixture.trim().split_once('#').unwrap();
        let expected = parse_uri("test", fixture.trim()).unwrap();

        assert_eq!(
            parse_uri("test", &format!("{head}&headerType=none#{label}")).unwrap(),
            expected
        );
        assert_eq!(
            parse_uri("test", &format!("{head}&headerType=http#{label}")),
            Err(BAD_URI)
        );
    }

    #[test]
    fn preserves_firefox_fingerprint_for_reality_and_grpc() {
        let reality = include_str!("../tests/fixtures/subscriptions/vless-base64.decoded.txt");
        let grpc = include_str!("../tests/fixtures/subscriptions/vps-mock.txt")
            .lines()
            .next()
            .unwrap();
        for uri in [reality.trim(), grpc] {
            let uri = uri.replace("fp=chrome", "fp=firefox");
            let (_, node) = parse_uri("test", &uri).unwrap();
            assert_eq!(
                node["tls"]["utls"],
                json!({"enabled": true, "fingerprint": "firefox"})
            );
        }
    }

    #[test]
    fn decodes_password_and_normalizes_ipv6_without_changing_the_port() {
        let (tag, node) = parse_uri(
            "example",
            "hy2://mock%3Apass%2Bword@[2001:0db8::1]:8443?sni=mock.invalid",
        )
        .unwrap();
        assert_eq!(tag, "example@[2001:db8::1]:8443");
        assert_eq!(node["password"], "mock:pass+word");
        assert_eq!(node["server_port"], 8443);
    }

    #[test]
    fn rejects_duplicate_parameters_and_encoded_control_characters() {
        for uri in [
            "hy2://pass@mock.invalid:443?sni=mock.invalid&sni=other.invalid",
            "hy2://pass%0Aword@mock.invalid:443?sni=mock.invalid",
            "hy2://pass%GGword@mock.invalid:443?sni=mock.invalid",
        ] {
            assert_eq!(parse_uri("example", uri), Err(BAD_URI));
        }
    }
}
