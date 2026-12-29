//! The proxy's SOCKS5 side (RFC 1928, with RFC 1929 user and password): `CONNECT` only, for
//! the `tcp://host:port` grants. The credential is the password; a client offering no
//! user/password method, or a wrong password, is refused. A name (`ATYP` 3, as `socks5h://`
//! sends it) is checked as granted; an address sent as such matches only a grant that names it.

use crate::io::{Opened, Seat, Target, open, tunnel};
use crate::{Credentials, Report};
use papote_core::plugin::network::Reach;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const VERSION: u8 = 0x05;
const USER_PASSWORD: u8 = 0x02;
const NO_METHOD: u8 = 0xff;
const CONNECT: u8 = 0x01;
/// The version of the user and password sub-negotiation (RFC 1929).
const AUTH_VERSION: u8 = 0x01;

/// Reply codes.
const SUCCEEDED: u8 = 0x00;
const FAILURE: u8 = 0x01;
const NOT_ALLOWED: u8 = 0x02;
const HOST_UNREACHABLE: u8 = 0x04;
const COMMAND_NOT_SUPPORTED: u8 = 0x07;
const ADDRESS_NOT_SUPPORTED: u8 = 0x08;

/// How long the negotiation may take.
const NEGOTIATION_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) async fn serve(
    mut client: TcpStream,
    credentials: &Credentials,
    report: &Report,
    seat: Seat,
) -> std::io::Result<()> {
    let negotiated =
        tokio::time::timeout(NEGOTIATION_TIMEOUT, negotiate(&mut client, credentials)).await;
    let Ok(Some((grant, host, port))) = negotiated.unwrap_or(Ok(None)) else {
        return client.shutdown().await;
    };
    // The credential holds: this connection no longer counts as unauthenticated.
    drop(seat);
    let mut upstream = match open(&grant, Reach::Socket, false, &host, port, report).await {
        Opened::Stream(s) => s,
        Opened::Refused(_) => return answer(&mut client, NOT_ALLOWED).await,
        Opened::Failed(_) => return answer(&mut client, HOST_UNREACHABLE).await,
    };
    client
        .write_all(&[VERSION, SUCCEEDED, 0, 1, 0, 0, 0, 0, 0, 0])
        .await?;
    let target = Target {
        reach: Reach::Socket,
        plain: false,
        host: &host,
        port,
    };
    tunnel(&mut client, &mut upstream, &grant, target, report).await;
    Ok(())
}

/// The greeting, the credential and the request: the grant and the target, or `None` once
/// the client has been told why not.
async fn negotiate(
    client: &mut TcpStream,
    credentials: &Credentials,
) -> std::io::Result<Option<(crate::Grant, String, u16)>> {
    let mut two = [0u8; 2];
    client.read_exact(&mut two).await?;
    let mut methods = vec![0u8; usize::from(two[1])];
    client.read_exact(&mut methods).await?;
    if two[0] != VERSION || !methods.contains(&USER_PASSWORD) {
        client.write_all(&[VERSION, NO_METHOD]).await?;
        crate::refusals::refused("refused a SOCKS client offering no user and password");
        return Ok(None);
    }
    client.write_all(&[VERSION, USER_PASSWORD]).await?;

    // RFC 1929: version 1, user, password.
    client.read_exact(&mut two[..1]).await?;
    if two[0] != AUTH_VERSION {
        // Not the sub-negotiation it agreed to: what follows cannot be read as one.
        client.write_all(&[AUTH_VERSION, FAILURE]).await?;
        crate::refusals::refused("refused a SOCKS client sending no RFC 1929 credential");
        return Ok(None);
    }
    let _user = read_short(client).await?;
    let password = read_short(client).await?;
    let grant = String::from_utf8(password)
        .ok()
        .and_then(|p| credentials.grant(&p));
    let Some(grant) = grant else {
        client.write_all(&[AUTH_VERSION, FAILURE]).await?;
        crate::refusals::refused("refused a SOCKS client without a valid credential");
        return Ok(None);
    };
    client.write_all(&[AUTH_VERSION, SUCCEEDED]).await?;

    let mut request = [0u8; 4];
    client.read_exact(&mut request).await?;
    if request[0] != VERSION || request[1] != CONNECT {
        answer(client, COMMAND_NOT_SUPPORTED).await?;
        return Ok(None);
    }
    let host = match request[3] {
        0x01 => {
            let mut a = [0u8; 4];
            client.read_exact(&mut a).await?;
            Ipv4Addr::from(a).to_string()
        }
        0x03 => {
            let name = read_short(client).await?;
            match String::from_utf8(name) {
                Ok(name) => name,
                Err(_) => {
                    answer(client, ADDRESS_NOT_SUPPORTED).await?;
                    return Ok(None);
                }
            }
        }
        0x04 => {
            let mut a = [0u8; 16];
            client.read_exact(&mut a).await?;
            Ipv6Addr::from(a).to_string()
        }
        _ => {
            answer(client, ADDRESS_NOT_SUPPORTED).await?;
            return Ok(None);
        }
    };
    let mut port = [0u8; 2];
    client.read_exact(&mut port).await?;
    Ok(Some((grant, host, u16::from_be_bytes(port))))
}

/// A length byte, then that many bytes.
async fn read_short(client: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut len = [0u8; 1];
    client.read_exact(&mut len).await?;
    let mut bytes = vec![0u8; usize::from(len[0])];
    client.read_exact(&mut bytes).await?;
    Ok(bytes)
}

/// A reply with `code` and no bound address, then the end of the connection.
async fn answer(client: &mut TcpStream, code: u8) -> std::io::Result<()> {
    client
        .write_all(&[VERSION, code, 0, 1, 0, 0, 0, 0, 0, 0])
        .await?;
    client.shutdown().await
}
