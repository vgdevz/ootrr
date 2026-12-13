use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use ootrr_core::error::Res;
use ootrr_web::req::{Limits, read_req};
use ootrr_web::resp::reason;

use crate::api::{Answer, Api};

pub const PORT: u16 = 47822;
pub const HELLO: &str = "OOTRR stdio";
pub const TOKEN_ENV: &str = "OOTRR_STDIO_TOKEN";
const CSP: &str = "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'self'";
const WAIT: Duration = Duration::from_secs(10);
const MAX: usize = 32;

fn bytes(a: &Answer) -> Vec<u8> {
    let open: &str = if a.open {
        "Access-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET\r\nAccess-Control-Allow-Headers: *\r\nAccess-Control-Allow-Private-Network: true\r\n"
    } else {
        ""
    };
    let mut out: Vec<u8> = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nContent-Security-Policy: {CSP}\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{open}Connection: close\r\n\r\n",
        a.status,
        reason(a.status),
        a.kind,
        a.body.len()
    )
    .into_bytes();
    out.extend_from_slice(&a.body);
    out
}

fn one<R: Read>(inp: &mut R, api: &Api) -> Vec<u8> {
    match read_req(inp, &Limits::DEFAULT) {
        Ok(r) => bytes(&api.answer(&r)),
        Err(f) => bytes(&Answer::fail(&f)),
    }
}

fn client(mut s: TcpStream, api: &Api) -> Res<()> {
    s.set_read_timeout(Some(WAIT))?;
    s.set_write_timeout(Some(WAIT))?;
    let out: Vec<u8> = one(&mut s.try_clone()?, api);
    s.write_all(&out)?;
    s.flush()?;
    Ok(())
}

pub fn listen(port: u16) -> Res<TcpListener> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, port))?)
}

pub fn run(l: TcpListener, api: Arc<Api>) -> Res<()> {
    let busy: Arc<AtomicUsize> = Arc::new(AtomicUsize::new(0));
    for s in l.incoming().flatten() {
        if busy.load(Ordering::SeqCst) >= MAX {
            continue;
        }
        let (api, busy): (Arc<Api>, Arc<AtomicUsize>) = (Arc::clone(&api), Arc::clone(&busy));
        busy.fetch_add(1, Ordering::SeqCst);
        thread::spawn(move || {
            let _ = client(s, &api);
            busy.fetch_sub(1, Ordering::SeqCst);
        });
    }
    Ok(())
}

pub fn stdio<R: Read, W: Write>(inp: R, out: &mut W, api: &Api, token: &str) -> Res<()> {
    let mut r: BufReader<R> = BufReader::new(inp);
    out.write_all(format!("{HELLO} {token}\r\n").as_bytes())?;
    out.flush()?;
    while !r.fill_buf()?.is_empty() {
        let b: Vec<u8> = one(&mut r, api);
        out.write_all(&b)?;
        out.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GET: &str = "GET /api/info HTTP/1.1\r\nHost: 127.0.0.1:1\r\n\r\n";

    #[test]
    fn a_request_on_stdin_is_answered_on_stdout() {
        let api: Api = Api::new(false, false);
        let mut out: Vec<u8> = Vec::new();
        stdio(GET.as_bytes(), &mut out, &api, "t").unwrap();
        let t: String = String::from_utf8(out).unwrap();
        assert!(t.starts_with("OOTRR stdio t\r\nHTTP/1.1 200 "), "{t}");
        assert!(!t.contains("Access-Control"));
    }

    #[test]
    fn only_an_open_answer_names_other_sites() {
        let a = |open: bool| String::from_utf8(bytes(&Answer { status: 200, kind: "text/plain", body: b"x".to_vec(), open })).unwrap();
        assert!(a(true).contains("Access-Control-Allow-Origin: *\r\n"));
        assert!(a(true).contains("Access-Control-Allow-Private-Network: true\r\n"));
        assert!(!a(false).contains("Access-Control"));
        assert!(a(false).ends_with("\r\n\r\nx"));
    }

    #[test]
    fn every_page_file_is_sent_uncacheable() {
        let api: Api = Api::new(false, false);
        for p in ["/", "/index.html", "/app.js", "/graph/node-graph.css", "/graph/logic-graphs.html"] {
            let req: String = format!("GET {p} HTTP/1.1\r\nHost: 127.0.0.1:1\r\n\r\n");
            let t: String = String::from_utf8(one(&mut req.as_bytes(), &api)).unwrap();
            assert!(t.starts_with("HTTP/1.1 200 "), "{p}: {t}");
            assert!(t.contains("\r\nCache-Control: no-store\r\n"), "{p}");
        }
    }

    #[test]
    fn the_server_answers_on_this_computer() {
        let l: TcpListener = listen(0).unwrap();
        let port: u16 = l.local_addr().unwrap().port();
        assert!(l.local_addr().unwrap().ip().is_loopback());
        let api: Arc<Api> = Arc::new(Api::new(false, false));
        thread::spawn(move || run(l, api));
        let mut s: TcpStream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.write_all(GET.as_bytes()).unwrap();
        let mut t: String = String::new();
        s.read_to_string(&mut t).unwrap();
        assert!(t.starts_with("HTTP/1.1 200 "), "{t}");
    }
}
