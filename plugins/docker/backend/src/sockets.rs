//! From the socket tables of a compose project's containers (`/proc/<pid>/net/tcp` and `tcp6`) to
//! the links between its services. Pure. A link is a connection from container A to an address of
//! container B on a port B listens on.

use std::collections::{BTreeMap, BTreeSet};

/// A container a scan reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub id: String,
    pub service: String,
    /// Its process id on the engine's host, for `method: pid`.
    pub pid: u32,
    /// Its addresses on its networks.
    pub addresses: Vec<String>,
}

/// One container's sockets in one pass.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Table {
    pub listening: BTreeSet<u16>,
    /// Established: (local address, local port, remote address, remote port).
    pub established: Vec<(String, u16, String, u16)>,
}

/// Reads the lines of `/proc/net/tcp` and `tcp6`, mixed, headers skipped. IPv6 addresses other
/// than IPv4-mapped ones are skipped: compose networks give IPv4 addresses.
pub fn parse_table(text: &str) -> Table {
    let mut table = Table::default();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 4 || !fields[0].ends_with(':') {
            continue;
        }
        // Listening: only the port matters, whatever the address (`::` included).
        if fields[3] == "0A" {
            if let Some(port) = fields[1].rsplit_once(':').and_then(|(_, port)| u16::from_str_radix(port, 16).ok()) {
                table.listening.insert(port);
            }
            continue;
        }
        let (Some(local), Some(remote)) = (endpoint(fields[1]), endpoint(fields[2])) else { continue };
        if fields[3] == "01" {
            table.established.push((local.0, local.1, remote.0, remote.1));
        }
    }
    table
}

/// `0100007F:1F90` → (`127.0.0.1`, 8080); a 32-digit IPv6 address only when IPv4-mapped.
fn endpoint(text: &str) -> Option<(String, u16)> {
    let (address, port) = text.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    let v4 = match address.len() {
        8 => address,
        // ::ffff:a.b.c.d is 0000…0000 FFFF0000 <a.b.c.d little-endian>
        32 if address[..16].chars().all(|c| c == '0') && address[16..24].eq_ignore_ascii_case("FFFF0000") => &address[24..],
        _ => return None,
    };
    let word = u32::from_str_radix(v4, 16).ok()?;
    let [a, b, c, d] = word.to_le_bytes();
    Some((format!("{a}.{b}.{c}.{d}"), port))
}

/// The output of the helper reading many pids: sections starting `== <pid>`.
pub fn split_by_pid(text: &str) -> BTreeMap<u32, String> {
    let mut sections: BTreeMap<u32, String> = BTreeMap::new();
    let mut current = None;
    for line in text.lines() {
        if let Some(pid) = line.strip_prefix("== ") {
            current = pid.trim().parse().ok();
            continue;
        }
        if let Some(pid) = current {
            let section = sections.entry(pid).or_default();
            section.push_str(line);
            section.push('\n');
        }
    }
    sections
}

/// The links one pass shows: `(from service, to service, port)`.
pub fn links(targets: &[Target], tables: &BTreeMap<String, Table>) -> BTreeSet<(String, String, u16)> {
    let mut found = BTreeSet::new();
    for from in targets {
        let Some(table) = tables.get(&from.id) else { continue };
        for (_, _, remote, port) in &table.established {
            let callee = targets.iter().find(|to| to.id != from.id && to.addresses.iter().any(|address| address == remote));
            let Some(to) = callee else { continue };
            let listens = tables.get(&to.id).is_some_and(|table| table.listening.contains(port));
            if listens && to.service != from.service {
                found.insert((from.service.clone(), to.service.clone(), *port));
            }
        }
    }
    found
}

/// The shell the helper runs, reading every pid given after it.
pub const HELPER_SCRIPT: &str = r#"for p in "$@"; do echo "== $p"; cat /proc/$p/net/tcp /proc/$p/net/tcp6 2>/dev/null; done"#;
