//! The server's request for a sign-in (wiki: External MCP servers › OAuth 2.1, Discovery): the
//! `Bearer` challenge of a `401`'s (or a `403`'s) `WWW-Authenticate`, read by the syntax of
//! RFC 7235 with the parameters of RFC 6750 and RFC 9728: `resource_metadata`, `scope` and
//! `error`. Other schemes in the same header are skipped.

use url::Url;

/// What a server's `Bearer` challenge asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SignInChallenge {
    /// Where the server's protected resource metadata is (RFC 9728); `None` when it did not say
    /// (or said something that is not an address), so the well-known addresses are tried.
    pub resource_metadata: Option<Url>,
    /// The scopes it asks for, space-separated as sent.
    pub scope: Option<String>,
    /// `error="insufficient_scope"` (or a `403` for scope): the token lacks access, and the
    /// scopes named are wanted at the next sign-in.
    pub insufficient_scope: bool,
}

impl SignInChallenge {
    /// The scopes of [`SignInChallenge::scope`], one by one.
    pub fn scopes(&self) -> Vec<String> {
        self.scope
            .as_deref()
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_owned)
            .collect()
    }
}

/// What a request with no token found ([`crate::HttpMcpClient::fetch_challenge`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChallengeOutcome {
    /// The server answered without a token: no sign-in is needed.
    NotNeeded,
    /// The server asks for a sign-in, with this challenge (empty when it sent none).
    SignIn(SignInChallenge),
}

/// The `Bearer` challenge of a `WWW-Authenticate` value, or `None` when it has none.
pub fn parse_challenge(header: &str) -> Option<SignInChallenge> {
    let mut reader = Reader {
        text: header.as_bytes(),
        at: 0,
    };
    let mut bearer: Option<SignInChallenge> = None;
    let mut in_bearer = false;
    loop {
        reader.skip(|c| c == b' ' || c == b'\t' || c == b',');
        let Some(word) = reader.token() else {
            if reader.at >= reader.text.len() {
                break;
            }
            // Not a token: skip a character and go on.
            reader.at += 1;
            continue;
        };
        reader.skip(|c| c == b' ' || c == b'\t');
        if reader.peek() == Some(b'=') {
            reader.at += 1;
            reader.skip(|c| c == b' ' || c == b'\t');
            let value = reader.value();
            apply_param(in_bearer, bearer.as_mut(), &word, value);
        } else {
            // A token not followed by `=` starts a challenge (its scheme). Only the first
            // `Bearer` challenge counts.
            in_bearer = word.eq_ignore_ascii_case("bearer") && bearer.is_none();
            if in_bearer {
                bearer = Some(SignInChallenge::default());
            }
        }
    }
    bearer
}

/// Sets the parameter on the Bearer challenge being read, when the reader is inside it.
fn apply_param(
    in_bearer: bool,
    challenge: Option<&mut SignInChallenge>,
    name: &str,
    value: String,
) {
    if let (true, Some(found)) = (in_bearer, challenge) {
        set_param(found, name, value);
    }
}

fn set_param(challenge: &mut SignInChallenge, name: &str, value: String) {
    match name.to_ascii_lowercase().as_str() {
        "resource_metadata" => challenge.resource_metadata = Url::parse(&value).ok(),
        "scope" => challenge.scope = Some(value).filter(|s| !s.trim().is_empty()),
        "error" => challenge.insufficient_scope = value == "insufficient_scope",
        _ => {}
    }
}

/// A cursor over the header's bytes.
struct Reader<'a> {
    text: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    fn skip(&mut self, over: impl Fn(u8) -> bool) {
        while self.peek().is_some_and(&over) {
            self.at += 1;
        }
    }

    /// An RFC 7230 token, when one starts here.
    fn token(&mut self) -> Option<String> {
        let start = self.at;
        self.skip(is_tchar);
        (self.at > start).then(|| String::from_utf8_lossy(&self.text[start..self.at]).into_owned())
    }

    /// A parameter's value: a quoted string (with `\` escapes) or a token. A token68's `=`
    /// padding is taken as part of it.
    fn value(&mut self) -> String {
        if self.peek() != Some(b'"') {
            let start = self.at;
            self.skip(|c| is_tchar(c) || c == b'=' || c == b'/');
            return String::from_utf8_lossy(&self.text[start..self.at]).into_owned();
        }
        self.at += 1;
        let mut value = Vec::new();
        while let Some(c) = self.peek() {
            self.at += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    if let Some(escaped) = self.peek() {
                        value.push(escaped);
                        self.at += 1;
                    }
                }
                other => value.push(other),
            }
        }
        String::from_utf8_lossy(&value).into_owned()
    }
}

fn is_tchar(c: u8) -> bool {
    c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bearer_challenge_is_read_in_its_shapes() {
        let full = parse_challenge(
            r#"Bearer resource_metadata="https://mcp.example/.well-known/oauth-protected-resource", scope="read write""#,
        )
        .unwrap();
        assert_eq!(
            full.resource_metadata.unwrap().as_str(),
            "https://mcp.example/.well-known/oauth-protected-resource"
        );
        assert_eq!(full.scope.as_deref(), Some("read write"));
        assert!(!full.insufficient_scope);

        let bare = parse_challenge("Bearer").unwrap();
        assert_eq!(bare, SignInChallenge::default());
        assert_eq!(parse_challenge("bearer realm=\"x\""), Some(bare.clone()));

        let forbidden = parse_challenge(
            "Bearer error=insufficient_scope,scope=\"files:write\",error_description=\"needs \\\"write\\\"\"",
        )
        .unwrap();
        assert!(forbidden.insufficient_scope);
        assert_eq!(forbidden.scopes(), ["files:write"]);

        let mixed = parse_challenge(
            "Basic realm=\"a, b\", Bearer realm=\"api\", resource_metadata=\"https://x.example/m\"",
        )
        .unwrap();
        assert_eq!(
            mixed.resource_metadata.unwrap().as_str(),
            "https://x.example/m"
        );

        let after = parse_challenge("Bearer realm=\"api\", Basic scope=\"admin\"").unwrap();
        assert_eq!(
            after.scope, None,
            "a parameter of another scheme is not the bearer's"
        );

        assert_eq!(parse_challenge("Basic realm=\"x\""), None);
        assert_eq!(parse_challenge(""), None);
        let junk = parse_challenge("Bearer resource_metadata=\"not an address\"").unwrap();
        assert_eq!(junk.resource_metadata, None);
        assert_eq!(
            parse_challenge("Negotiate abc==, Bearer").map(|c| c.scope),
            Some(None)
        );
    }
}
