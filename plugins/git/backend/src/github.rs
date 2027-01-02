//! GitHub's REST API, as `create_pull_request` uses it (`pull_request.rs`): which repository a
//! remote's URLs name, the three requests (the repository, for its default branch; the new pull
//! request; the open pull request of a branch into the base, when GitHub says there is one already) and what an
//! answer means, in plain words. Pure: the host sends the requests (`host.rs`) over `wasi:http`,
//! to the one origin of the plugin's grant for it, `https://api.github.com`.
//!
//! The Git token is never here: the `Authorization` header holds the runner's reference to it
//! (`Bearer secret:git/token`), which the runner resolves as it sends the request. What GitHub
//! says is text from outside: it is cut and its control characters dropped before it reaches an
//! answer, and a page's address is taken only when it is one of github.com's.

use serde_json::{Value, json};

use crate::edit::TRAILER;
use crate::gutter::conversation_id;
use crate::host::{HttpRequest, HttpResponse};
use crate::network::{TOKEN_REF, is_github};
use crate::paths::redact;
use crate::switch::refusal;

/// The API's origin, the host of the grant `network:https://api.github.com`.
#[cfg(not(feature = "smoke-api"))]
pub const API: &str = "https://api.github.com";
/// For `scripts/pr-smoke.mjs` alone: the address of the local server that stands in for
/// GitHub's API there, fixed when the component is compiled (`PAPOTE_GIT_SMOKE_API`). `pnpm
/// build` never sets the feature: the component Papote ships asks api.github.com and nothing else.
#[cfg(feature = "smoke-api")]
pub const API: &str = match option_env!("PAPOTE_GIT_SMOKE_API") {
    Some(address) => address,
    None => "https://api.github.com",
};
/// Who asks, as GitHub requires every client to say: the plugin, never the person.
pub const USER_AGENT: &str = "papote-git";
/// How long a read (the repository, the open pull request) may take in all.
pub const READ_MS: u32 = 10_000;
/// How long opening the pull request may take in all.
pub const CREATE_MS: u32 = 15_000;
/// The most characters of GitHub's own words an answer repeats.
const MAX_SAID: usize = 300;

/// A repository on github.com.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    pub owner: String,
    pub name: String,
}

impl Repository {
    /// `owner/name`.
    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    /// GitHub takes names in any case.
    fn same(&self, other: &Repository) -> bool {
        self.owner.eq_ignore_ascii_case(&other.owner) && self.name.eq_ignore_ascii_case(&other.name)
    }
}

/// An owner's or a repository's name as GitHub writes them: nothing a URL's path could read as
/// something else.
fn is_name(part: &str) -> bool {
    !part.is_empty() && part.len() <= 100 && part != "." && part != ".." && part.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// The repository `url` names: `https://github.com/<owner>/<name>`, with or without `.git` or a
/// last `/`. None for another host, another transport, or a path that is not exactly those two.
pub fn repository(url: &str) -> Option<Repository> {
    if !is_github(url) {
        return None;
    }
    let rest = &url[8..];
    let path = rest[rest.find(['/', '?', '#'])?..].strip_prefix('/')?;
    let (owner, name) = path.trim_end_matches('/').split_once('/')?;
    let name = name.strip_suffix(".git").unwrap_or(name);
    (is_name(owner) && is_name(name)).then(|| Repository { owner: owner.to_owned(), name: name.to_owned() })
}

/// The one repository every URL of `remote` names (the ones it fetches from and the ones it
/// pushes to), or the refusal: a URL that is not an https one on github.com, or two repositories.
pub fn repository_of(urls: &[String], remote: &str) -> Result<Repository, Value> {
    let mut found: Option<Repository> = None;
    for url in urls {
        let Some(named) = repository(url) else {
            let shown: String = redact(url).chars().filter(|c| !c.is_control()).take(MAX_SAID).collect();
            let mut answer = refusal(
                "not-github",
                format!(
                    "Git opens pull requests only on github.com, for a remote reached over https, and {remote} has the URL {shown}: open the pull request on that host's own site"
                ),
            );
            answer["remote"] = json!(remote);
            return Err(answer);
        };
        match &found {
            Some(first) if !first.same(&named) => {
                let mut answer = refusal(
                    "two-repositories",
                    format!(
                        "{remote} fetches from one GitHub repository and pushes to another ({} and {}): Git opens a pull request only inside one repository. Open it on github.com",
                        first.slug(),
                        named.slug()
                    ),
                );
                answer["remote"] = json!(remote);
                return Err(answer);
            }
            Some(_) => {}
            None => found = Some(named),
        }
    }
    found.ok_or_else(|| refusal("no-remote", format!("the remote {remote} has no URL")))
}

/// A branch's name as an argument or an answer may carry it; GitHub decides whether it exists.
pub fn is_branch(name: &str) -> bool {
    !name.is_empty() && name.len() <= 250 && !name.starts_with('-') && !name.chars().any(|c| c.is_control() || c.is_whitespace())
}

pub(crate) fn request(url: String, json: Option<Value>, timeout_ms: u32) -> HttpRequest {
    let header = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    HttpRequest {
        url,
        headers: vec![
            header("Accept", "application/vnd.github+json"),
            header("X-GitHub-Api-Version", "2022-11-28"),
            header("User-Agent", USER_AGENT),
            header("Authorization", &format!("Bearer {TOKEN_REF}")),
        ],
        json,
        timeout_ms,
    }
}

/// `text` as one part of a URL's query.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `GET /repos/{owner}/{repo}`: the repository, for its default branch.
pub fn repository_request(repository: &Repository) -> HttpRequest {
    request(format!("{API}/repos/{}/{}", repository.owner, repository.name), None, READ_MS)
}

/// `GET /repos/{owner}/{repo}/pulls?head=…&base=…&state=open`: the open pull request of the branch
/// `head` into `base`.
pub fn open_request(repository: &Repository, head: &str, base: &str) -> HttpRequest {
    let (head, base) = (encoded(&format!("{}:{head}", repository.owner)), encoded(base));
    request(format!("{API}/repos/{}/{}/pulls?head={head}&base={base}&state=open&per_page=1", repository.owner, repository.name), None, READ_MS)
}

/// The pull request to open.
#[derive(Debug, Clone, Copy)]
pub struct Pull<'a> {
    pub title: &'a str,
    /// Markdown; None for none.
    pub body: Option<&'a str>,
    pub base: &'a str,
    /// The branch on the remote.
    pub head: &'a str,
    pub draft: bool,
    /// The id of the conversation whose agent opens it, when the call knows it.
    pub conversation: Option<&'a str>,
}

/// The pull request's body: the text given, then the reference a commit carries as a trailer
/// (`Papote-Conversation: <id>`) as its last line, written once. None when there is neither.
pub fn body_of(body: Option<&str>, conversation: Option<&str>) -> Option<String> {
    let reference = conversation.and_then(conversation_id).map(|id| format!("{TRAILER}: {id}"));
    let text = body.map(str::trim_end).filter(|text| !text.trim().is_empty());
    match (text, reference) {
        (Some(text), Some(reference)) if text.lines().last().map(str::trim) == Some(reference.as_str()) => Some(text.to_owned()),
        (Some(text), Some(reference)) => Some(format!("{text}\n\n{reference}")),
        (Some(text), None) => Some(text.to_owned()),
        (None, reference) => reference,
    }
}

/// `POST /repos/{owner}/{repo}/pulls`.
pub fn create_request(repository: &Repository, pull: &Pull) -> HttpRequest {
    let mut json = json!({ "title": pull.title, "head": pull.head, "base": pull.base, "draft": pull.draft });
    if let Some(body) = body_of(pull.body, pull.conversation) {
        json["body"] = json!(body);
    }
    request(format!("{API}/repos/{}/{}/pulls", repository.owner, repository.name), Some(json), CREATE_MS)
}

/// Text from GitHub as an answer repeats it: one line, cut.
pub(crate) fn said(text: &str) -> String {
    let line: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(MAX_SAID) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

fn parsed(response: &HttpResponse) -> Value {
    serde_json::from_slice(&response.body).unwrap_or(Value::Null)
}

/// GitHub's own words in an error's body: its `message`, then each of its `errors`' messages.
fn words(body: &Value) -> String {
    let mut all: Vec<&str> = body["message"].as_str().into_iter().collect();
    for error in body["errors"].as_array().into_iter().flatten() {
        all.extend(error["message"].as_str().or_else(|| error.as_str()));
    }
    said(&all.join("; "))
}

/// Whether one of the body's `errors` is about `field`.
fn names_field(body: &Value, field: &str) -> bool {
    body["errors"].as_array().into_iter().flatten().any(|error| error["field"] == json!(field))
}

/// A pull request's page: the address GitHub gave when it is one of github.com's, else the one
/// its number makes.
pub(crate) fn page(given: &Value, repository: &Repository, number: u64) -> String {
    match given.as_str() {
        Some(url) if url.starts_with("https://github.com/") && url.len() <= 500 && !url.chars().any(|c| c.is_control() || c.is_whitespace()) => url.to_owned(),
        _ => format!("https://github.com/{}/pull/{number}", repository.slug()),
    }
}

/// The repository's default branch, from the answer to [`repository_request`].
pub fn default_branch(response: &HttpResponse, repository: &Repository) -> Result<String, Value> {
    if response.status != 200 {
        return Err(failure(response, repository));
    }
    match parsed(response)["default_branch"].as_str() {
        Some(branch) if is_branch(branch) => Ok(branch.to_owned()),
        _ => Err(refusal("unexpected-answer", format!("GitHub's answer names no default branch for {}: give the base branch (base)", repository.slug()))),
    }
}

/// Whether `text` is a commit's full hash (SHA-1 or SHA-256).
fn is_hash(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The pull request GitHub opened, from the answer to [`create_request`]: its number, its page,
/// and the base, the head and the draft state as GitHub has them (as sent when it says none).
/// `commit` is the local commit the branch was pushed at or found at on the remote: when GitHub's
/// head is at another one, or it does not say, the answer stays a success (the pull request is
/// open for the branch) with a `warning` that names both.
pub fn created(response: &HttpResponse, repository: &Repository, sent: &Pull, commit: &str) -> Result<Value, Value> {
    if response.status != 201 {
        return Err(failure(response, repository));
    }
    let body = parsed(response);
    let Some(number) = body["number"].as_u64() else {
        return Err(refusal(
            "unexpected-answer",
            format!(
                "GitHub answered that it opened the pull request but not which one: look at the pull requests of {} before trying again",
                repository.slug()
            ),
        ));
    };
    let branch = |given: &Value, sent: &str| given.as_str().filter(|name| is_branch(name)).unwrap_or(sent).to_owned();
    let head = branch(&body["head"]["ref"], sent.head);
    let mut answer = json!({
        "ok": true,
        "number": number,
        "url": page(&body["html_url"], repository, number),
        "repository": repository.slug(),
        "base": branch(&body["base"]["ref"], sent.base),
        "head": head,
        "draft": body["draft"].as_bool().unwrap_or(sent.draft),
        "commit": commit,
    });
    let theirs = body["head"]["sha"].as_str().filter(|sha| is_hash(sha)).map(str::to_ascii_lowercase);
    if theirs.as_deref() != Some(commit) {
        let warning = match &theirs {
            Some(sha) => format!(
                "the pull request is open for the branch {head}, but GitHub has its head at commit {sha}, not at {commit}, the local commit Git pushed or found on the remote: look at its commits before relying on it"
            ),
            None => format!(
                "the pull request is open for the branch {head}, but GitHub's answer does not say which commit its head is at, so Git could not check that it holds {commit}: look at its commits before relying on it"
            ),
        };
        answer["headCommit"] = json!(theirs);
        answer["warning"] = json!(warning);
    }
    Ok(answer)
}

/// The open pull request the answer to [`open_request`] lists first, when it is from `head` into
/// `base` of this repository: its number and its page.
pub fn open_pull(response: &HttpResponse, repository: &Repository, head: &str, base: &str) -> Option<(u64, String)> {
    open_pull_full(response, repository, head, base).map(|pull| (pull.number, pull.url))
}

/// An open pull request as [`open_pull_full`] reads it.
pub struct OpenPull {
    pub number: u64,
    pub url: String,
    pub title: String,
    pub draft: bool,
}

/// [`open_pull`] with the pull request's title and draft state too.
pub fn open_pull_full(response: &HttpResponse, repository: &Repository, head: &str, base: &str) -> Option<OpenPull> {
    if response.status != 200 {
        return None;
    }
    let body = parsed(response);
    let first = body.as_array()?.first()?;
    let label = format!("{}:{head}", repository.owner);
    let same = first["head"]["ref"].as_str() == Some(head)
        && first["base"]["ref"].as_str() == Some(base)
        && first["head"]["label"].as_str().is_none_or(|given| given.eq_ignore_ascii_case(&label));
    if !same {
        return None;
    }
    let number = first["number"].as_u64()?;
    Some(OpenPull {
        number,
        url: page(&first["html_url"], repository, number),
        title: first["title"].as_str().unwrap_or_default().to_owned(),
        draft: first["draft"].as_bool().unwrap_or(false),
    })
}

/// What an answer that is not the one hoped for means: a reason and a sentence that says what to
/// do. `exists` is for [`open_pull`] to complete with the pull request's page.
pub fn failure(response: &HttpResponse, repository: &Repository) -> Value {
    let body = parsed(response);
    let (status, slug, words) = (response.status, repository.slug(), words(&body));
    let github_said = if words.is_empty() { String::new() } else { format!(" GitHub said: {words}") };
    let rate = words.to_ascii_lowercase().contains("rate limit");
    let mut answer = match status {
        401 => refusal(
            "credentials",
            format!(
                "GitHub did not accept the Git token: set the Git token in the Git plugin's settings, with the pull requests: write permission.{github_said}"
            ),
        ),
        403 | 429 if rate || status == 429 => refusal("rate-limited", format!("GitHub's rate limit is reached: wait before trying again.{github_said}")),
        403 => refusal(
            "credentials",
            format!(
                "the Git token may not open a pull request on {slug}: set the Git token in the Git plugin's settings, with the pull requests: write permission on this repository.{github_said}"
            ),
        ),
        404 => refusal(
            "not-found",
            format!("GitHub has no repository {slug}, or the Git token has no access to it: check the remote's URL and the repositories the token reaches"),
        ),
        422 => invalid(&body, &slug, &words),
        300..=399 => refusal(
            "moved",
            format!("GitHub answered with a redirect ({status}): {slug} was renamed or moved. Set the remote's URL to the repository's new address"),
        ),
        500..=599 => refusal("github-error", format!("GitHub could not answer ({status}): try again later.{github_said}")),
        _ => refusal("failed", format!("GitHub answered {status}.{github_said}")),
    };
    answer["status"] = json!(status);
    answer
}

/// The most open pull requests one listing asks for (one page).
pub const PULLS_PAGE: usize = 100;

/// `GET /repos/{owner}/{repo}/pulls?state=open`: the open pull requests, newest first.
pub fn pulls_request(repository: &Repository) -> HttpRequest {
    request(format!("{API}/repos/{}/{}/pulls?state=open&sort=created&direction=desc&per_page={PULLS_PAGE}", repository.owner, repository.name), None, READ_MS)
}

/// `GET /repos/{owner}/{repo}/pulls/{number}`: one pull request.
pub fn pull_request(repository: &Repository, number: u64) -> HttpRequest {
    request(format!("{API}/repos/{}/{}/pulls/{number}", repository.owner, repository.name), None, READ_MS)
}

/// A pull request as the Review panel lists it: GitHub's words are cut, its page is github.com's.
fn pull_row(item: &Value, repository: &Repository) -> Option<Value> {
    let number = item["number"].as_u64()?;
    let head = item["head"]["ref"].as_str().filter(|name| is_branch(name))?;
    let base = item["base"]["ref"].as_str().filter(|name| is_branch(name))?;
    Some(json!({
        "number": number,
        "title": said(item["title"].as_str().unwrap_or_default()),
        "author": said(item["user"]["login"].as_str().unwrap_or_default()),
        "head": head,
        "base": base,
        "draft": item["draft"].as_bool().unwrap_or(false),
        "url": page(&item["html_url"], repository, number),
    }))
}

/// The open pull requests of the answer to [`pulls_request`], each `{ number, title, author, head,
/// base, draft, url }`; Err is the refusal of an answer that is not a list.
pub fn pulls(response: &HttpResponse, repository: &Repository) -> Result<Vec<Value>, Value> {
    if response.status != 200 {
        return Err(failure(response, repository));
    }
    let body = parsed(response);
    let Some(list) = body.as_array() else {
        return Err(refusal("unexpected-answer", format!("GitHub's answer is not a list of the pull requests of {}", repository.slug())));
    };
    Ok(list.iter().filter_map(|item| pull_row(item, repository)).collect())
}

/// One pull request, from the answer to [`pull_request`]: the row of [`pulls`] for it.
pub fn pull(response: &HttpResponse, repository: &Repository, number: u64) -> Result<Value, Value> {
    if response.status == 404 {
        return Err(refusal("not-found", format!("{} has no pull request {number}, or the Git token has no access to it", repository.slug())));
    }
    if response.status != 200 {
        return Err(failure(response, repository));
    }
    pull_row(&parsed(response), repository)
        .ok_or_else(|| refusal("unexpected-answer", format!("GitHub's answer for pull request {number} of {} names no branches", repository.slug())))
}

/// A 422: what GitHub found wrong with the pull request.
fn invalid(body: &Value, slug: &str, words: &str) -> Value {
    let lower = words.to_ascii_lowercase();
    if lower.contains("pull request already exists") {
        refusal("exists", format!("a pull request is already open for this branch on {slug}"))
    } else if lower.contains("no commits between") {
        refusal("no-changes", format!("there is no commit between the base and the head ({words}): nothing to open a pull request for"))
    } else if names_field(body, "base") {
        refusal("invalid-base", format!("{slug} has no branch of the base's name: give a branch that is on GitHub (base)"))
    } else if names_field(body, "head") {
        refusal("invalid-head", format!("{slug} has no branch of the head's name: the branch is not on GitHub; push it (git.push), then try again"))
    } else {
        refusal("invalid", format!("GitHub refused the pull request: {}", if words.is_empty() { "it did not say why" } else { words }))
    }
}

/// What a request that got no answer means, from the host's words (the SDK's, or the runner's
/// refusal as it wrote it). `create` says whether it was the one that opens the pull request.
pub fn unanswered(error: &str, create: bool) -> Value {
    let has = |needle: &str| error.contains(needle);
    let shown = said(error);
    if has("has no value") {
        refusal("credentials", "the Git token is not set: set it in the Git plugin's settings (Git token), with the pull requests: write permission")
    } else if has("secret store is locked") {
        refusal("credentials", "the Git token cannot be read: Papote's secret store is locked. Unlock it, then try again")
    } else if has("not in the plugin's network grant") {
        refusal("host-not-granted", "Git may not reach api.github.com: allow network:https://api.github.com in the Git plugin's permissions, then try again")
    } else if has("refused by the Papote sandbox") && has("secret") {
        refusal("credentials", format!("the Git token could not be used: {shown}"))
    } else if has("refused by the Papote sandbox") {
        refusal("refused", format!("Papote did not let Git reach api.github.com: {shown}"))
    } else if has(crate::git::HTTP_NOT_SENT) {
        refusal("timeout", format!("GitHub was not asked: the call's git commands left no time for it. Nothing was sent: try again. ({shown})"))
    } else if has("did not finish within") || has("did not answer within") {
        let after = if create {
            ", so the pull request may have been opened or not: look at the repository's pull requests before trying again"
        } else {
            ": try again"
        };
        refusal("timeout", format!("GitHub did not answer in time{after}. ({shown})"))
    } else if create && !never_sent(error) {
        refusal(
            "outcome-unknown",
            format!(
                "the request that opens the pull request may have reached GitHub, but its answer broke off, so the pull request may have been opened or not: look at the repository's pull requests before trying again. ({shown})"
            ),
        )
    } else {
        refusal("unreachable", format!("GitHub's API could not be reached: check the network. ({shown})"))
    }
}

/// Whether the host's words say the request never left: the name did not resolve, the
/// connection was refused, or the request could not be built. Any other failure of the request
/// that opens the pull request may have come after GitHub had it.
fn never_sent(error: &str) -> bool {
    [
        "did not resolve",
        "the connection was refused",
        "could not build the request",
        "not an http or https address",
        "no host in the address",
        "no request body",
    ]
    .iter()
    .any(|words| error.contains(words))
        || (error.starts_with("the header ") && error.contains(" was refused ("))
}
