use anyhow::{Context, Result, bail, ensure};
use std::net::Ipv6Addr;
use url::{Host, Url};

use crate::MAX_ADDRESS_LEN;
use crate::text::{js_space, utf16_len};

fn strip_scheme(address: &str) -> Option<&str> {
    ["wss://", "ws://"].into_iter().find_map(|scheme| {
        let head = address.get(..scheme.len())?;
        head.eq_ignore_ascii_case(scheme)
            .then(|| &address[scheme.len()..])
    })
}

/// Canonical form of a gateway address (section 2): lowercase scheme and host,
/// no default port, no trailing slash. Userinfo, path, query and fragment are
/// rejected rather than dropped.
pub fn canonical_address(address: &str) -> Result<String> {
    ensure!(!address.is_empty(), "address is empty");
    ensure!(
        utf16_len(address) <= MAX_ADDRESS_LEN,
        "address is longer than {MAX_ADDRESS_LEN} characters"
    );
    ensure!(
        !address.chars().any(|c| js_space(c) || c == '\\'),
        "address contains whitespace or a backslash"
    );
    let rest = strip_scheme(address).context("address must start with ws:// or wss://")?;
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    ensure!(
        !authority.is_empty() && !authority.contains(['/', '?', '#']),
        "address must be a host and optional port with no path, query or fragment"
    );
    let url = Url::parse(address).context("address is not a valid URL")?;
    ensure!(
        matches!(url.scheme(), "ws" | "wss"),
        "address scheme must be ws or wss"
    );
    ensure!(
        url.username().is_empty() && url.password().is_none(),
        "address must not contain userinfo"
    );
    ensure!(
        matches!(url.path(), "" | "/"),
        "address must not have a path"
    );
    ensure!(
        url.query().is_none() && url.fragment().is_none(),
        "address must not have a query or fragment"
    );
    let host = match url.host_str() {
        Some(host) if !host.is_empty() => host,
        _ => bail!("address has no host"),
    };
    Ok(match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    })
}

/// Section 9: dial immediately. True for RFC 1918, `100.64.0.0/10`, loopback,
/// `localhost` and `*.local`; false for everything else, including invalid input.
pub fn private_address(address: &str) -> bool {
    let Some(url) = canonical_address(address)
        .ok()
        .and_then(|a| Url::parse(&a).ok())
    else {
        return false;
    };
    match url.host() {
        Some(Host::Domain(domain)) => domain == "localhost" || domain.ends_with(".local"),
        Some(Host::Ipv4(ip)) => {
            let [a, b, ..] = ip.octets();
            ip.is_private() || ip.is_loopback() || (a == 100 && b & 0xc0 == 64)
        }
        Some(Host::Ipv6(ip)) => ip == Ipv6Addr::LOCALHOST,
        None => false,
    }
}
