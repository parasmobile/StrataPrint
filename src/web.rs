use crate::{Job, MAX_INPUT, Mesh, Result, SAMPLE, Settings, bambu, nonce, slice};
use serde_json::json;
use std::{io::Read, process::Command};
use tiny_http::{Header, Method, Request, Response, Server};

type Reply = (&'static str, Vec<u8>);
fn header<'a>(r: &'a Request, name: &'static str) -> Option<&'a str> {
    r.headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
}
fn json_reply(v: serde_json::Value) -> Result<Reply> {
    Ok(("application/json", serde_json::to_vec(&v)?))
}
fn api(r: &mut Request, job: &mut Option<Job>) -> Result<Reply> {
    let route = r.url().to_owned();
    match route.as_str() {
        "/status" => {
            return json_reply(
                json!({"bambu":bambu::installation().is_some(),"version":env!("CARGO_PKG_VERSION")}),
            );
        }
        "/sample" => return Ok(("model/stl", SAMPLE.to_vec())),
        "/layer" | "/download" => {
            let j = job
                .as_ref()
                .filter(|j| Some(j.id.as_str()) == header(r, "X-Job"))
                .ok_or("Slice this model again. Only the latest job is retained.")?;
            if route == "/layer" {
                return json_reply(
                    j.layer(header(r, "X-Layer").ok_or("Select a layer")?.parse()?)?,
                );
            }
            return Ok(("application/octet-stream", j.code.as_bytes().to_vec()));
        }
        "/model" | "/slice" | "/project" => {}
        _ => return Err("Unknown request".into()),
    }
    let s: Settings = serde_json::from_str(header(r, "X-Settings").ok_or("Missing settings")?)?;
    if r.body_length().is_none_or(|n| n > MAX_INPUT) {
        return Err("Expected a file up to 32 MiB".into());
    }
    let mut data = vec![];
    r.as_reader()
        .take(MAX_INPUT as u64 + 1)
        .read_to_end(&mut data)?;
    if data.len() > MAX_INPUT {
        return Err("Model too large".into());
    }
    let mesh = Mesh::load(&data, &s)?;
    if route == "/model" {
        return Ok(("model/stl", mesh.binary()));
    }
    if route == "/project" {
        return Ok(("model/3mf", mesh.project()?));
    }
    *job = None;
    let next = slice(&mesh, &s)?;
    let reply = json_reply(next.summary());
    *job = Some(next);
    reply
}
fn open(url: &str) {
    let mut app = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        let mut c = Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        Command::new("xdg-open")
    };
    if let Ok(mut child) = app.arg(url).spawn() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}
pub fn serve(auto: bool) -> Result<()> {
    let server = Server::http("127.0.0.1:0")?;
    let host = server.server_addr().to_string();
    let origin = format!("http://{host}");
    let secret = nonce()?;
    let url = format!("{origin}/#{secret}");
    println!(
        "StrataPrint {}\nOpen {url}\nKeep this local link private. Press Ctrl+C to exit.",
        env!("CARGO_PKG_VERSION")
    );
    if auto {
        open(&url)
    }
    let mut job = None;
    for mut r in server.incoming_requests() {
        let host_ok = header(&r, "Host") == Some(host.as_str());
        let (status, mime, body) = if !host_ok {
            (403, "text/plain", vec![])
        } else if r.method() == &Method::Get {
            match r.url() {
                "/" => (
                    200,
                    "text/html; charset=utf-8",
                    include_bytes!("../ui/index.html").to_vec(),
                ),
                "/ui.css" => (200, "text/css", include_bytes!("../ui/ui.css").to_vec()),
                "/app.js" => (
                    200,
                    "text/javascript",
                    include_bytes!("../ui/app.js").to_vec(),
                ),
                "/viewer.js" => (
                    200,
                    "text/javascript",
                    include_bytes!("../ui/viewer.js").to_vec(),
                ),
                _ => (404, "text/plain", vec![]),
            }
        } else if r.method() == &Method::Post
            && header(&r, "Origin") == Some(origin.as_str())
            && header(&r, "X-Session") == Some(secret.as_str())
        {
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| api(&mut r, &mut job))) {
                Ok(Ok((mime, body))) => (200, mime, body),
                Ok(Err(e)) => (422, "text/plain", e.to_string().into_bytes()),
                Err(_) => (
                    422,
                    "text/plain",
                    b"Unexpected geometry. Try a repaired mesh.".to_vec(),
                ),
            }
        } else {
            (
                403,
                "text/plain",
                b"Open the full session URL shown in the terminal.".to_vec(),
            )
        };
        let mut response = Response::from_data(body).with_status_code(status);
        for (k, v) in [
            ("Content-Type", mime),
            ("Cache-Control", "no-store"),
            ("Referrer-Policy", "no-referrer"),
            ("X-Content-Type-Options", "nosniff"),
            (
                "Content-Security-Policy",
                "default-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
            ),
        ] {
            response.add_header(Header::from_bytes(k, v).unwrap())
        }
        let _ = r.respond(response);
    }
    Ok(())
}
