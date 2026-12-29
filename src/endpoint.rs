// Copyright 2026 opendal-contrib authors
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use std::fmt::{self, Debug};

use opendal_core::{Error, ErrorKind, Result};
use url::Url;

/// Formats an unvalidated endpoint in a service configuration's `Debug` output.
///
/// Plain values pass through without allocation. For URLs, hides userinfo,
/// the query string, and the fragment. Ambiguous inputs are redacted in full.
pub(crate) struct RedactedEndpoint<'a>(pub &'a str);

impl Debug for RedactedEndpoint<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let input = self.0;
        if input.contains(|c: char| c.is_control() || c.is_whitespace()) {
            return Debug::fmt("[REDACTED]", f);
        }
        if !input.contains(['?', '#', '@']) {
            return Debug::fmt(input, f);
        }
        Debug::fmt(&redact_url(input).unwrap_or_else(|| "[REDACTED]".into()), f)
    }
}

fn redact_url(input: &str) -> Option<String> {
    let (base, fragment) = input
        .split_once('#')
        .map_or((input, ""), |(s, _)| (s, "#[REDACTED]"));
    let (base, query) = base
        .split_once('?')
        .map_or((base, ""), |(s, _)| (s, "?[REDACTED]"));
    let (prefix, rest, url) = if let Some(rest) = base.strip_prefix("//") {
        ("//", rest, Url::parse(&format!("http:{input}")))
    } else if let Some((scheme, rest)) = base.split_once("://") {
        (&base[..scheme.len() + 3], rest, Url::parse(input))
    } else {
        ("", base, Url::parse(&format!("http://{input}")))
    };
    let url = url.ok()?;
    let authority = rest.split('/').next()?;
    if !url.has_host()
        || authority.is_empty()
        || rest.contains([',', '\\'])
        || rest.contains("://")
        || input[prefix.len() + authority.len()..].contains('@')
    {
        return None;
    }
    let credentials = if authority.contains('@') {
        "[REDACTED]@"
    } else {
        ""
    };
    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    let path = if rest.contains('/') { url.path() } else { "" };
    Some(format!(
        "{prefix}{credentials}{}{port}{path}{query}{fragment}",
        url.host_str()?
    ))
}

/// Validates an absolute HTTP(S) base URL without changing its spelling.
///
/// Rejects missing or non-HTTP schemes, userinfo, queries, fragments,
/// whitespace, control characters, backslashes, and percent-encoded authority
/// characters with `ConfigInvalid`. Errors never echo the raw input.
pub(crate) fn parse_http_endpoint(endpoint: &str) -> Result<http::Uri> {
    checked_http_url(endpoint)?;
    let invalid = || Error::new(ErrorKind::ConfigInvalid, "invalid HTTP endpoint");
    let uri = endpoint.parse::<http::Uri>().map_err(|_| invalid())?;
    if uri
        .authority()
        .is_some_and(|authority| authority.as_str().contains('%'))
    {
        return Err(invalid());
    }
    Ok(uri)
}

fn checked_http_url(endpoint: &str) -> Result<Url> {
    let invalid = || Error::new(ErrorKind::ConfigInvalid, "invalid HTTP endpoint");
    let (scheme, rest) = endpoint.split_once("://").ok_or_else(invalid)?;
    let authority = rest.split('/').next().unwrap_or_default();
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        || endpoint.contains(['?', '#', '\\'])
        || endpoint.contains(|c: char| c.is_control() || c.is_whitespace())
        || authority.is_empty()
        || authority.ends_with(':')
        || authority.contains(['@', ','])
    {
        return Err(invalid());
    }
    for escape in authority.split('%').skip(1) {
        let hex = escape.get(..2).ok_or_else(invalid)?;
        let byte = u8::from_str_radix(hex, 16).map_err(|_| invalid())?;
        if byte.is_ascii()
            && !byte.is_ascii_alphanumeric()
            && !matches!(byte, b'-' | b'.' | b'_' | b'~')
        {
            return Err(invalid());
        }
    }
    let url = Url::parse(endpoint).map_err(|_| invalid())?;
    if !url.has_host() {
        return Err(invalid());
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_http_and_https_endpoints() {
        for input in [
            "http://127.0.0.1:8080",
            "https://ais.example.com:8443",
            "http://[::1]:51080",
            "https://ais.example.com/prefix/",
        ] {
            parse_http_endpoint(input).unwrap();
        }
        assert_eq!(
            parse_http_endpoint("https://ais.example.com:8443/prefix/")
                .unwrap()
                .to_string(),
            "https://ais.example.com:8443/prefix/"
        );
    }

    #[test]
    fn rejects_invalid_endpoints_without_echoing_input() {
        for input in [
            "",
            "127.0.0.1:8080",
            "ftp://ais.example.com",
            "http://user:secret@127.0.0.1:8080",
            "http://127.0.0.1:8080?token=secret",
            "http://127.0.0.1:8080#secret",
            "http://127.0.0.1:8080\\secret",
            "http://127.0.0.1:8080\n",
            " http://127.0.0.1:8080",
            "http://127.0.0.1:65536",
            "http://127.0.0.1:",
            "http:///secret",
            "https://",
            "https://bad%20host.example",
            "https://%61.example",
            "https://例子.example",
        ] {
            let err = parse_http_endpoint(input).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::ConfigInvalid, "input={input:?}");
            assert!(
                !format!("{err} {err:?}").contains("secret"),
                "error leaked input for {input:?}: {err:?}"
            );
        }
    }

    #[test]
    fn redacts_userinfo_query_and_fragment_in_debug() {
        assert_eq!(
            format!(
                "{:?}",
                RedactedEndpoint("https://user:secret@ais.example.com:8443/base?token=s#frag")
            ),
            r#""https://[REDACTED]@ais.example.com:8443/base?[REDACTED]#[REDACTED]""#
        );
        assert_eq!(
            format!("{:?}", RedactedEndpoint("http://127.0.0.1:8080")),
            r#""http://127.0.0.1:8080""#
        );
    }
}
