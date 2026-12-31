//! The parts of a rendered text (wiki: Prepared conversations, Start dialog): which runs of it a
//! value of `env`, `papote`, `fact` or `input` printed, so the dialog colours them by source.
//!
//! The text is rendered once, by the engine as it always renders it; the parts are only read
//! off that render and never change a character of it. Two facts make them exact:
//! - Each value of the context is a string the engine holds by reference (an `Arc<str>`, never
//!   copied inline), so a printed value is known as *that* value by its address, not by its
//!   text: a value someone typed cannot pass for another, whatever characters it holds. A value
//!   a filter or an expression made (`| upper`, `~`) is a new string, so a part with no source.
//! - The final writer is the render's own: a print adds to it only when it is not captured
//!   (`{% set %}…{% endset %}`, `{% filter %}`), so a print counts only where it lands.
//!
//! Joined, the parts' texts are exactly the text, whatever the template.

use super::{InputValue, RenderContext, TemplateError};
use minijinja::{Environment, Value, escape_formatter};
use serde::{Deserialize, Serialize};
use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use ts_rs::TS;

/// Where a printed value came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PartSource {
    /// The machine's environment (`env.NAME`).
    Env,
    /// What Papote knows (`papote.NAME`).
    Papote,
    /// The place's facts (`fact.NAME`).
    Fact,
    /// The person's input (`input.NAME`, or an item of a list input).
    Input,
}

/// One run of a rendered text. The template's own text, and a printed value whose origin
/// cannot be told for certain, have no `from`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RenderPart {
    /// The characters, as they are in the text.
    pub text: String,
    /// The namespace of the value printed here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<PartSource>,
    /// The value's name in its namespace (`GITHUB_USER`, `branch`, `ticket`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    /// An env value the machine lacks, shown where it would be: `text` is empty.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub missing: bool,
}

impl RenderPart {
    /// The template's own text, or a value of no known source.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            from: None,
            name: None,
            missing: false,
        }
    }

    /// The value `name` of namespace `from`.
    pub fn of(from: PartSource, name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            from: Some(from),
            name: Some(name.into()),
            missing: false,
        }
    }

    /// The env value `name` the machine lacks.
    pub fn missing_env(name: impl Into<String>) -> Self {
        Self {
            missing: true,
            ..Self::of(PartSource::Env, name, "")
        }
    }
}

/// A rendered text and its parts, which joined are exactly `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendering {
    /// The text.
    pub text: String,
    /// Its runs, in order, none empty but a missing env value.
    pub parts: Vec<RenderPart>,
}

/// One value of the context, kept alive for the render so its address stays its own.
struct Origin {
    value: Arc<str>,
    from: PartSource,
    name: String,
    missing: bool,
}

#[derive(Default)]
struct Origins(Vec<Origin>);

impl Origins {
    fn add(&mut self, from: PartSource, name: &str, text: &str, missing: bool) -> Value {
        let value: Arc<str> = Arc::from(text);
        self.0.push(Origin {
            value: value.clone(),
            from,
            name: name.to_owned(),
            missing,
        });
        // `From<Arc<str>>` keeps the allocation: the engine's copies share its address.
        Value::from(value)
    }

    /// The origin whose very string `v` is.
    fn find(&self, v: &Value) -> Option<usize> {
        let s = v.as_str()?;
        self.0
            .iter()
            .position(|o| std::ptr::eq(o.value.as_ptr(), s.as_ptr()) && o.value.len() == s.len())
    }

    fn namespace<'a>(
        &mut self,
        from: PartSource,
        values: impl Iterator<Item = (&'a String, &'a String)>,
    ) -> Value {
        let pairs: Vec<(String, Value)> = values
            .map(|(k, v)| (k.clone(), self.add(from, k, v, false)))
            .collect();
        Value::from_pairs(pairs)
    }

    fn context(&mut self, ctx: &RenderContext) -> Value {
        let mut env: Vec<(String, Value)> = ctx
            .env
            .iter()
            .map(|(k, v)| (k.clone(), self.add(PartSource::Env, k, v, false)))
            .collect();
        for name in ctx.missing_env.iter().filter(|n| !ctx.env.contains_key(*n)) {
            env.push((name.clone(), self.add(PartSource::Env, name, "", true)));
        }
        let papote = self.namespace(PartSource::Papote, ctx.papote.iter());
        let fact = self.namespace(PartSource::Fact, ctx.fact.iter());
        let input: Vec<(String, Value)> = ctx
            .input
            .iter()
            .map(|(k, v)| {
                let value = match v {
                    InputValue::Text(s) => self.add(PartSource::Input, k, s, false),
                    InputValue::Flag(b) => Value::from(*b),
                    InputValue::List(items) => Value::from(
                        items
                            .iter()
                            .map(|s| self.add(PartSource::Input, k, s, false))
                            .collect::<Vec<Value>>(),
                    ),
                };
                (k.clone(), value)
            })
            .collect();
        Value::from_pairs([
            ("env", Value::from_pairs(env)),
            ("papote", papote),
            ("fact", fact),
            ("input", Value::from_pairs(input)),
        ])
    }
}

/// A print that landed in the final text: its byte range, or (a missing env value) its place.
struct Landed {
    start: usize,
    end: usize,
    origin: usize,
}

#[derive(Default)]
struct Track {
    out: Vec<u8>,
    landed: Vec<Landed>,
}

fn lock(track: &Mutex<Track>) -> std::sync::MutexGuard<'_, Track> {
    // A panic while holding it leaves no half-written state that matters: read on.
    track.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The render's final writer: what is not captured lands here.
struct Sink(Arc<Mutex<Track>>);

impl io::Write for Sink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        lock(&self.0).out.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Renders `template` from `ctx` with `engine`, and the parts of the text.
pub(super) fn render_parts(
    mut engine: Environment<'static>,
    template: &str,
    ctx: &RenderContext,
) -> Result<Rendering, TemplateError> {
    let mut origins = Origins::default();
    let root = origins.context(ctx);
    let origins = Arc::new(origins);
    let track = Arc::new(Mutex::new(Track::default()));
    {
        let (origins, track) = (origins.clone(), track.clone());
        engine.set_formatter(move |out, state, value| {
            let before = lock(&track).out.len();
            escape_formatter(out, state, value)?;
            let after = lock(&track).out.len();
            if let Some(i) = origins.find(value) {
                let len = origins.0[i].value.len();
                // Grown by exactly the value: it landed. Not grown: it was captured, and a
                // captured print is found again only as a new string, of no source.
                let landed = (after > before && after - before == len) || origins.0[i].missing;
                if landed {
                    lock(&track).landed.push(Landed {
                        start: before,
                        end: after,
                        origin: i,
                    });
                }
            }
            Ok(())
        });
    }
    let parsed = engine
        .template_from_str(template)
        .map_err(|e| TemplateError::from_engine(&e))?;
    parsed
        .render_captured_to(root, Sink(track.clone()))
        .map_err(|e| TemplateError::from_engine(&e))?;
    let track = std::mem::take(&mut *lock(&track));
    let text = String::from_utf8(track.out)
        .map_err(|_| TemplateError::new(None, "the render wrote text that is not UTF-8"))?;
    let parts = split(&text, &track.landed, &origins);
    Ok(Rendering { text, parts })
}

/// The parts of `text`: the landed prints, and the runs between them as plain text. A range
/// that does not fall on the text's characters (never expected) is left plain.
fn split(text: &str, landed: &[Landed], origins: &Origins) -> Vec<RenderPart> {
    let mut parts: Vec<RenderPart> = Vec::new();
    let plain = |parts: &mut Vec<RenderPart>, s: &str| {
        if s.is_empty() {
            return;
        }
        match parts.last_mut() {
            Some(last) if last.from.is_none() => last.text.push_str(s),
            _ => parts.push(RenderPart::plain(s)),
        }
    };
    let mut at = 0;
    for l in landed {
        let Some(printed) = text.get(l.start..l.end).filter(|_| l.start >= at) else {
            continue;
        };
        if let Some(before) = text.get(at..l.start) {
            plain(&mut parts, before);
        }
        let o = &origins.0[l.origin];
        if o.missing {
            parts.push(RenderPart::missing_env(&o.name));
            plain(&mut parts, printed);
        } else {
            parts.push(RenderPart::of(o.from, &o.name, printed));
        }
        at = l.end;
    }
    plain(&mut parts, text.get(at..).unwrap_or_default());
    parts
}

#[cfg(test)]
mod tests;
