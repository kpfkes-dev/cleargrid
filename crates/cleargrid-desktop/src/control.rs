#![forbid(unsafe_code)]

//! Localhost-only JSON-lines TCP control channel (`--control <port>`) for automated
//! vision-driven UI inspection and testing: `ui.screenshot`, `ui.click`, `ui.key`,
//! `ui.text`, `ui.state`, `cmd.exec`.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[derive(Debug)]
pub enum ControlRequest {
    Screenshot { path: String },
    Click { x: f32, y: f32 },
    Key { key: String, ctrl: bool },
    Text { text: String },
    State,
    Exec { command: String, arg: String },
}

pub struct ControlEnvelope {
    pub req: ControlRequest,
    pub reply: Sender<String>,
}

pub struct ControlServer {
    pub rx: Receiver<ControlEnvelope>,
}

impl ControlServer {
    /// Starts a localhost-only control listener on `127.0.0.1:<port>`.
    pub fn start(port: u16) -> Result<Self, String> {
        let listener = TcpListener::bind(("127.0.0.1", port))
            .map_err(|e| format!("control bind 127.0.0.1:{port}: {e}"))?;
        let (tx, rx) = mpsc::channel::<ControlEnvelope>();

        thread::Builder::new()
            .name("cleargrid-control".to_owned())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let tx = tx.clone();
                    let _ = thread::Builder::new()
                        .name("cleargrid-control-conn".to_owned())
                        .spawn(move || {
                            let Ok(reader_stream) = stream.try_clone() else {
                                return;
                            };
                            let mut reader = BufReader::new(reader_stream);
                            let mut writer = stream;
                            let mut line = String::new();
                            while reader.read_line(&mut line).ok().filter(|&n| n > 0).is_some() {
                                let trimmed = line.trim();
                                if trimmed.is_empty() {
                                    line.clear();
                                    continue;
                                }
                                let resp = match parse_request(trimmed) {
                                    Some(req) => {
                                        let (rtx, rrx) = mpsc::channel();
                                        if tx.send(ControlEnvelope { req, reply: rtx }).is_err() {
                                            "{\"ok\":false,\"error\":\"APP_CLOSED\"}".to_owned()
                                        } else {
                                            rrx.recv().unwrap_or_else(|_| {
                                                "{\"ok\":false,\"error\":\"NO_REPLY\"}".to_owned()
                                            })
                                        }
                                    }
                                    None => "{\"ok\":false,\"error\":\"INVALID_REQUEST\"}".to_owned(),
                                };
                                let _ = writeln!(writer, "{resp}");
                                let _ = writer.flush();
                                line.clear();
                            }
                        });
                }
            })
            .map_err(|e| format!("control thread: {e}"))?;

        Ok(Self { rx })
    }
}

pub fn parse_request(json: &str) -> Option<ControlRequest> {
    let method = extract_str(json, "method")?;
    match method.as_str() {
        "ui.screenshot" => {
            let path = extract_str(json, "path").unwrap_or_else(|| "snapshot.png".to_owned());
            Some(ControlRequest::Screenshot { path })
        }
        "ui.click" => {
            let x = extract_f32(json, "x")?;
            let y = extract_f32(json, "y")?;
            Some(ControlRequest::Click { x, y })
        }
        "ui.key" => {
            let key = extract_str(json, "key")?;
            let ctrl = extract_bool(json, "ctrl").unwrap_or(false);
            Some(ControlRequest::Key { key, ctrl })
        }
        "ui.text" => {
            let text = extract_str(json, "text")?;
            Some(ControlRequest::Text { text })
        }
        "ui.state" => Some(ControlRequest::State),
        "cmd.exec" => {
            let command = extract_str(json, "command")?;
            let arg = extract_str(json, "arg").unwrap_or_default();
            Some(ControlRequest::Exec { command, arg })
        }
        _ => None,
    }
}

fn find_val(json: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let mut from = 0;
    while let Some(pos) = json[from..].find(&needle) {
        let abs = from + pos + needle.len();
        let rest = &json[abs..];
        let trimmed = rest.trim_start();
        if let Some(after) = trimmed.strip_prefix(':') {
            return Some(
                abs + (rest.len() - trimmed.len())
                    + 1
                    + (after.len() - after.trim_start().len()),
            );
        }
        from = abs;
    }
    None
}

fn extract_str(json: &str, key: &str) -> Option<String> {
    let start = find_val(json, key)?;
    let bytes = json.as_bytes();
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut i = start + 1;
    let mut out = String::new();
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 1;
                let esc = *bytes.get(i)?;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    _ => out.push(esc as char),
                }
                i += 1;
            }
            b'"' => return Some(out),
            _ => {
                let ch = json[i..].chars().next()?;
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    None
}

fn extract_f32(json: &str, key: &str) -> Option<f32> {
    let start = find_val(json, key)?;
    let rest = &json[start..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    rest[..end].parse::<f32>().ok()
}

fn extract_bool(json: &str, key: &str) -> Option<bool> {
    let start = find_val(json, key)?;
    let rest = &json[start..];
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_control_requests() {
        assert!(matches!(
            parse_request("{\"method\":\"ui.screenshot\",\"path\":\"out.png\"}"),
            Some(ControlRequest::Screenshot { path }) if path == "out.png"
        ));
        assert!(matches!(
            parse_request("{\"method\":\"ui.click\",\"x\":120.5,\"y\":40}"),
            Some(ControlRequest::Click { x, y }) if (x - 120.5).abs() < 1e-4 && (y - 40.0).abs() < 1e-4
        ));
        assert!(matches!(
            parse_request("{\"method\":\"ui.key\",\"key\":\"z\",\"ctrl\":true}"),
            Some(ControlRequest::Key { key, ctrl: true }) if key == "z"
        ));
        assert!(matches!(
            parse_request("{\"method\":\"cmd.exec\",\"command\":\"view.theme_toggle\"}"),
            Some(ControlRequest::Exec { command, .. }) if command == "view.theme_toggle"
        ));
        assert!(parse_request("{\"method\":\"unknown\"}").is_none());
    }
}
