//! How a slot's process is spawned ([`crate::start`]): a native backend's own argv, the proxy
//! variables, and the allow-listed environment it and the runner get.

use crate::host::Slot;
use papote_core::plugin::manifest::is_bare_program;
use papote_core::plugin::permissions::HostOs;
use papote_core::plugin::program_env::proxy_variables;
use papote_core::plugin::sandbox::ProxyAccess;
use papote_process::Spec;
use std::path::{Path, PathBuf};

/// The process of a native plugin: the backend's argv for this OS, in `dir` (its copy or its
/// folder), with an allow-listed environment ([`environment`]).
pub(crate) fn spec(slot: &Slot, dir: &Path) -> Result<Spec, String> {
    let backend = slot.manifest.backend.as_ref().ok_or("it has no backend")?;
    let (program, args) = backend
        .argv(std::env::consts::OS)
        .split_first()
        .ok_or("backend.run is empty")?;
    let program = if is_bare_program(program) {
        PathBuf::from(program)
    } else {
        dir.join(program)
    };
    Ok(environment(Spec::new(program).args(args).cwd(dir), slot))
}

/// `spec` with the proxy variables pointing at the core proxy with `access`, and `NO_PROXY`
/// removed (the allow-list already drops it; kept so no host is sent around the proxy by the
/// person's own setting should the list grow).
pub(crate) fn with_proxy(spec: Spec, access: &ProxyAccess) -> Spec {
    let mut spec = spec.env_remove("NO_PROXY").env_remove("no_proxy");
    for (key, value) in proxy_variables(HostOs::current(), access) {
        spec = spec.env(key, value);
    }
    spec
}

/// An empty environment plus the allow-list of [`crate::native_env`] and `PAPOTE_WORKSPACE`
/// and `PAPOTE_PLUGIN`: for a native plugin and for the runner alike (the runner gives its
/// component an environment of its own).
pub(crate) fn environment(spec: Spec, slot: &Slot) -> Spec {
    let mut spec = spec.env_clear();
    for (name, value) in crate::native_env::inherited(std::env::vars_os()) {
        spec = spec.env(name, value);
    }
    spec.env("PAPOTE_WORKSPACE", slot.ws.as_str())
        .env("PAPOTE_PLUGIN", slot.manifest.id.as_str())
}
