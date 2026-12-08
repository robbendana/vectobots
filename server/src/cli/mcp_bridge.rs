//! Stdio-to-HTTP bridge for MCP servers behind `botd`'s `/api/mcp/{bot}/{plugin}` proxy.
//!
//! Harnesses like Antigravity and Codex launch stdio MCP commands instead of calling HTTP URLs
//! with custom header helpers directly. Running `botctl mcp-bridge <url>` lets those harnesses
//! talk to VectoBots' gated proxy while keeping `BOT_TOKEN` solely in memory.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const IO_TIMEOUT: Duration = Duration::from_secs(180);
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug)]
struct HttpResponse {
    status: u16,
    content_type: String,
    session_id: Option<String>,
    body: Vec<u8>,
}

/// Validates and runs the stdio-to-HTTP MCP bridge using `BOT_API`, `BOT_ID`, and `BOT_TOKEN`.
pub fn run(url: &str) -> Result<(), String> {
    let api = std::env::var("BOT_API").map_err(|_| "BOT_API is missing".to_string())?;
    let bot = std::env::var("BOT_ID").map_err(|_| "BOT_ID is missing".to_string())?;
    let token = std::env::var("BOT_TOKEN").map_err(|_| "BOT_TOKEN is missing".to_string())?;

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());
    run_with_io(url, &api, &bot, &token, &mut reader, &mut writer)
}

/// Testable entry point operating on explicit credentials and buffered streams.
pub fn run_with_io<R: BufRead, W: Write>(
    url: &str,
    api: &str,
    bot_id: &str,
    token: &str,
    stdin: &mut R,
    stdout: &mut W,
) -> Result<(), String> {
    validate_target(url, api, bot_id)?;
    let target = parse_http_url(url)?;
    validate_header_value(bot_id, "BOT_ID")?;
    validate_header_value(token, "BOT_TOKEN")?;

    let mut session_id: Option<String> = None;
    let mut line = String::new();
    loop {
        line.clear();
        let n = stdin.read_line(&mut line).map_err(|e| format!("Failed reading MCP input: {e}"))?;
        if n == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = jsonrpc_error(None, -32700, &format!("Invalid JSON-RPC input: {e}"));
                write_json_line(stdout, &err_resp)?;
                continue;
            }
        };
        let req_id = req.get("id").filter(|id| !id.is_null()).cloned();

        match post_json_rpc(&target, bot_id, token, session_id.as_deref(), trimmed) {
            Ok(resp) => {
                if let Some(sid) = resp.session_id.filter(|s| !s.is_empty())
                    && validate_header_value(&sid, "Mcp-Session-Id").is_ok() {
                        session_id = Some(sid);
                    }
                if resp.status >= 400 {
                    if let Some(id) = req_id {
                        let msg = extract_error_message(resp.status, &resp.body);
                        write_json_line(stdout, &jsonrpc_error(Some(id), -32000, &msg))?;
                    }
                    continue;
                }
                if resp.status == 202 || resp.status == 204 {
                    if let Some(id) = req_id {
                        write_json_line(stdout, &jsonrpc_error(Some(id), -32603, "Unexpected empty response from MCP server"))?;
                    }
                    continue;
                }
                let lines = decode_rpc_messages(&resp.content_type, &resp.body);
                if lines.is_empty() {
                    if let Some(id) = req_id {
                        write_json_line(stdout, &jsonrpc_error(Some(id), -32603, "Empty response from MCP server"))?;
                    }
                    continue;
                }
                for msg in lines {
                    writeln!(stdout, "{msg}").map_err(|e| format!("Failed writing MCP output: {e}"))?;
                }
                stdout.flush().map_err(|e| format!("Failed flushing MCP output: {e}"))?;
            }
            Err(e) => {
                if let Some(id) = req_id {
                    write_json_line(stdout, &jsonrpc_error(Some(id), -32000, &e))?;
                }
            }
        }
    }
    Ok(())
}

/// Enforces that `url` targets `botd`'s `/api/mcp/{bot_id}/{plugin}` proxy for this Bot only.
fn validate_target(url: &str, api: &str, bot_id: &str) -> Result<(), String> {
    if bot_id.trim().is_empty() {
        return Err("BOT_ID is empty".into());
    }
    let clean_api = api.trim().trim_end_matches('/');
    if clean_api.is_empty() {
        return Err("BOT_API is empty".into());
    }
    if url.bytes().any(|b| b < 0x20 || b == b' ' || b == 0x7f) {
        return Err("Target MCP URL contains invalid control characters".into());
    }
    let prefix = format!("{clean_api}/api/mcp/{bot_id}/");
    let Some(plugin) = url.strip_prefix(&prefix) else {
        return Err("MCP bridge URL must match BOT_API/api/mcp/BOT_ID/<plugin>".into());
    };
    if plugin.is_empty()
        || plugin.contains("..")
        || !plugin.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err("Invalid plugin name in MCP bridge URL".into());
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedUrl {
    connect_host: String,
    port: u16,
    host_header: String,
    path: String,
}

fn parse_http_url(url: &str) -> Result<ParsedUrl, String> {
    let rest = url.strip_prefix("http://").ok_or_else(|| "MCP bridge only accepts http:// BOT_API URLs".to_string())?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => return Err("MCP bridge URL is missing a path".into()),
    };
    if authority.is_empty() || authority.contains('@') || path.contains(['?', '#']) {
        return Err("MCP bridge URL format is invalid".into());
    }
    let (connect_host, port) = if let Some(after_bracket) = authority.strip_prefix('[') {
        let end = after_bracket.find(']').ok_or_else(|| "Invalid IPv6 host in URL".to_string())?;
        let host = &after_bracket[..end];
        let rem = &after_bracket[end + 1..];
        let port = if let Some(p) = rem.strip_prefix(':') {
            p.parse::<u16>().map_err(|_| "Invalid port in URL".to_string())?
        } else if rem.is_empty() {
            80
        } else {
            return Err("Invalid IPv6 authority in URL".into());
        };
        (host.to_string(), port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        let port = p.parse::<u16>().map_err(|_| "Invalid port in URL".to_string())?;
        (h.to_string(), port)
    } else {
        (authority.to_string(), 80)
    };
    if connect_host.is_empty() {
        return Err("MCP bridge URL host is empty".into());
    }
    Ok(ParsedUrl {
        connect_host,
        port,
        host_header: authority.to_string(),
        path: path.to_string(),
    })
}

fn validate_header_value(val: &str, name: &str) -> Result<(), String> {
    if val.is_empty() || val.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
        return Err(format!("{name} contains invalid header characters"));
    }
    Ok(())
}

fn connect_with_timeout(host: &str, port: u16) -> Result<TcpStream, String> {
    let addrs: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("Could not resolve MCP server {host}:{port}: {e}"))?
        .collect();
    let mut last_err = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(stream) => {
                let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                return Ok(stream);
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(format!(
        "Could not connect to MCP server: {}",
        last_err.map_or_else(|| "no address resolved".to_string(), |e| e.to_string())
    ))
}

fn post_json_rpc(
    target: &ParsedUrl,
    bot_id: &str,
    token: &str,
    session_id: Option<&str>,
    body: &str,
) -> Result<HttpResponse, String> {
    let mut stream = connect_with_timeout(&target.connect_host, target.port)?;
    let mut req = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nAuthorization: Bearer {}\r\nX-Bot-Id: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        target.path,
        target.host_header,
        token,
        bot_id,
        body.len(),
    );
    if let Some(sid) = session_id {
        req.push_str(&format!("Mcp-Session-Id: {sid}\r\n"));
    }
    req.push_str("\r\n");

    stream.write_all(req.as_bytes()).and_then(|_| stream.write_all(body.as_bytes())).map_err(|e| format!("Failed sending MCP request: {e}"))?;
    let _ = stream.flush();

    let mut reader = BufReader::new(stream);
    read_http_response(&mut reader)
}

fn read_line_capped<R: BufRead>(reader: &mut R, total_read: &mut usize) -> Result<String, String> {
    let mut line = String::new();
    let n = reader.read_line(&mut line).map_err(|e| format!("Failed reading MCP response headers: {e}"))?;
    *total_read = total_read.saturating_add(n);
    if *total_read > MAX_HEADER_BYTES {
        return Err("MCP response headers exceeded size limit".into());
    }
    Ok(line)
}

fn read_http_response<R: BufRead>(reader: &mut R) -> Result<HttpResponse, String> {
    let mut total_hdr = 0usize;
    let status_line = read_line_capped(reader, &mut total_hdr)?;
    if status_line.is_empty() {
        return Err("MCP server closed connection before responding".into());
    }
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| format!("Invalid HTTP status line from MCP server: {}", status_line.trim()))?;

    let mut content_length: Option<usize> = None;
    let mut chunked = false;
    let mut content_type = String::new();
    let mut session_id: Option<String> = None;

    loop {
        let line = read_line_capped(reader, &mut total_hdr)?;
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("content-length") {
                if let Ok(len) = val.parse::<usize>() {
                    content_length = Some(len.min(MAX_BODY_BYTES));
                }
            } else if key.eq_ignore_ascii_case("transfer-encoding") {
                if val.to_ascii_lowercase().contains("chunked") {
                    chunked = true;
                }
            } else if key.eq_ignore_ascii_case("content-type") {
                content_type = val.to_ascii_lowercase();
            } else if key.eq_ignore_ascii_case("mcp-session-id") && !val.is_empty() {
                session_id = Some(val.to_string());
            }
        }
    }

    let body = if chunked {
        read_chunked_body(reader)?
    } else if let Some(len) = content_length {
        let mut buf = vec![0u8; len];
        reader.read_exact(&mut buf).map_err(|e| format!("Failed reading MCP response body: {e}"))?;
        buf
    } else if status == 204 || status == 304 {
        Vec::new()
    } else {
        let mut buf = Vec::new();
        reader.take(MAX_BODY_BYTES as u64).read_to_end(&mut buf).map_err(|e| format!("Failed reading MCP response body: {e}"))?;
        buf
    };

    Ok(HttpResponse {
        status,
        content_type,
        session_id,
        body,
    })
}

fn read_chunked_body<R: BufRead>(reader: &mut R) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut hdr_bytes = 0usize;
    loop {
        let size_line = read_line_capped(reader, &mut hdr_bytes)?;
        if size_line.is_empty() {
            return Err("Unexpected EOF in chunked MCP response".into());
        }
        let hex_part = size_line.trim_end_matches(['\r', '\n']).split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(hex_part, 16).map_err(|_| format!("Invalid chunk size '{hex_part}'"))?;
        if size == 0 {
            // Drain optional trailer headers until empty line.
            loop {
                let trailer = read_line_capped(reader, &mut hdr_bytes)?;
                if trailer.is_empty() || trailer == "\r\n" || trailer == "\n" {
                    break;
                }
            }
            break;
        }
        if out.len().saturating_add(size) > MAX_BODY_BYTES {
            return Err("Chunked MCP response exceeded size limit".into());
        }
        let start = out.len();
        out.resize(start + size, 0);
        reader.read_exact(&mut out[start..]).map_err(|e| format!("Failed reading chunk data: {e}"))?;
        let mut crlf = String::new();
        reader.read_line(&mut crlf).map_err(|e| format!("Failed reading chunk terminator: {e}"))?;
    }
    Ok(out)
}

fn decode_rpc_messages(content_type: &str, body: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(body);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if content_type.contains("text/event-stream") || trimmed.starts_with("event:") || trimmed.starts_with("data:") {
        return extract_sse_messages(trimmed);
    }
    if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
        return serde_json::to_string(&val).into_iter().collect();
    }
    trimmed
        .lines()
        .filter_map(|line| {
            let l = line.trim();
            if l.is_empty() {
                return None;
            }
            serde_json::from_str::<Value>(l).ok().and_then(|v| serde_json::to_string(&v).ok())
        })
        .collect()
}

fn extract_sse_messages(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut data_lines: Vec<&str> = Vec::new();
    let flush = |lines: &mut Vec<&str>, out: &mut Vec<String>| {
        if lines.is_empty() {
            return;
        }
        let payload = lines.join("\n");
        lines.clear();
        let trimmed = payload.trim();
        if trimmed.is_empty() || trimmed == "[DONE]" {
            return;
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed)
            && let Ok(compact) = serde_json::to_string(&val) {
                out.push(compact);
            }
    };
    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            flush(&mut data_lines, &mut out);
            continue;
        }
        if let Some(rest) = line.strip_prefix("data:") {
            data_lines.push(rest.strip_prefix(' ').unwrap_or(rest));
        }
    }
    flush(&mut data_lines, &mut out);
    out
}

fn extract_error_message(status: u16, body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let trimmed = text.trim();
    if let Ok(val) = serde_json::from_str::<Value>(trimmed)
        && let Some(msg) = val.pointer("/error/message").and_then(|v| v.as_str()).or_else(|| val["error"].as_str()) {
            return format!("MCP server returned {status}: {msg}");
        }
    if trimmed.is_empty() {
        format!("MCP server returned HTTP {status}")
    } else {
        let short: String = trimmed.chars().take(240).collect();
        format!("MCP server returned HTTP {status}: {short}")
    }
}

fn jsonrpc_error(id: Option<Value>, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id.unwrap_or(Value::Null),
        "error": {
            "code": code,
            "message": message,
        }
    })
}

fn write_json_line<W: Write>(stdout: &mut W, val: &Value) -> Result<(), String> {
    let line = serde_json::to_string(val).map_err(|e| format!("Failed encoding JSON-RPC message: {e}"))?;
    writeln!(stdout, "{line}").map_err(|e| format!("Failed writing MCP output: {e}"))?;
    stdout.flush().map_err(|e| format!("Failed flushing MCP output: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::net::TcpListener;

    #[test]
    fn validates_same_bot_prefix_and_rejects_ssrf() {
        assert!(validate_target("http://127.0.0.1:3000/api/mcp/b1/notion", "http://127.0.0.1:3000", "b1").is_ok());
        assert!(validate_target("http://127.0.0.1:3000/api/mcp/b1/notion/", "http://127.0.0.1:3000/", "b1").is_err());
        assert!(validate_target("http://127.0.0.1:3000/api/mcp/b2/notion", "http://127.0.0.1:3000", "b1").is_err());
        assert!(validate_target("https://evil.example/api/mcp/b1/notion", "http://127.0.0.1:3000", "b1").is_err());
        assert!(validate_target("http://127.0.0.1:3000/api/mcp/b1/../other", "http://127.0.0.1:3000", "b1").is_err());
        assert!(validate_target("http://127.0.0.1:3000/api/mcp/b1/notion?foo=1", "http://127.0.0.1:3000", "b1").is_err());
        assert!(validate_target("http://127.0.0.1:3000/api/mcp/b1/not\rion", "http://127.0.0.1:3000", "b1").is_err());
    }

    #[test]
    fn parses_sse_and_chunked_responses_and_persists_session_id() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let api = format!("http://{addr}");
        let target_url = format!("{api}/api/mcp/bot1/notion");

        let server = std::thread::spawn(move || {
            let mut saw_sessions = Vec::new();
            for req_idx in 0..3 {
                let (mut sock, _) = listener.accept().unwrap();
                let mut r = BufReader::new(sock.try_clone().unwrap());
                let mut headers = String::new();
                let mut content_len = 0usize;
                loop {
                    let mut l = String::new();
                    r.read_line(&mut l).unwrap();
                    if let Some((k, v)) = l.trim_end().split_once(':') {
                        if k.eq_ignore_ascii_case("content-length") {
                            content_len = v.trim().parse().unwrap_or(0);
                        } else if k.eq_ignore_ascii_case("mcp-session-id") {
                            saw_sessions.push(v.trim().to_string());
                        }
                    }
                    headers.push_str(&l);
                    if l == "\r\n" || l == "\n" || l.is_empty() {
                        break;
                    }
                }
                assert!(headers.contains("Authorization: Bearer secret-tok\r\n"));
                assert!(headers.contains("X-Bot-Id: bot1\r\n"));
                let mut body = vec![0u8; content_len];
                r.read_exact(&mut body).unwrap();

                match req_idx {
                    0 => {
                        let json_resp = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26"}}"#;
                        let reply = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nMcp-Session-Id: sess-42\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            json_resp.len(),
                            json_resp
                        );
                        sock.write_all(reply.as_bytes()).unwrap();
                    }
                    1 => {
                        let reply = "HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        sock.write_all(reply.as_bytes()).unwrap();
                    }
                    _ => {
                        let sse = ": keepalive\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\ndata: \"result\":{\"tools\":[\"notion-search\"]}}\n\n";
                        let reply = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
                            sse.len(),
                            sse
                        );
                        sock.write_all(reply.as_bytes()).unwrap();
                    }
                }
            }
            saw_sessions
        });

        let input = concat!(
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n",
            "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n"
        );
        let mut stdin = Cursor::new(input.as_bytes());
        let mut stdout = Vec::new();
        run_with_io(&target_url, &api, "bot1", "secret-tok", &mut stdin, &mut stdout).unwrap();

        let saw_sessions = server.join().unwrap();
        assert_eq!(saw_sessions, vec!["sess-42", "sess-42"]);

        let out_str = String::from_utf8(stdout).unwrap();
        let lines: Vec<Value> = out_str.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["id"], 1);
        assert_eq!(lines[0]["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(lines[1]["id"], 2);
        assert_eq!(lines[1]["result"]["tools"][0], "notion-search");
    }

    #[test]
    fn emits_jsonrpc_error_when_server_returns_http_500() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let api = format!("http://{addr}");
        let target_url = format!("{api}/api/mcp/bot1/drive");

        std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut r = BufReader::new(sock.try_clone().unwrap());
            let mut len = 0usize;
            loop {
                let mut l = String::new();
                r.read_line(&mut l).unwrap();
                if let Some((k, v)) = l.trim_end().split_once(':')
                    && k.eq_ignore_ascii_case("content-length") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                if l == "\r\n" || l == "\n" || l.is_empty() {
                    break;
                }
            }
            let mut body = vec![0u8; len];
            r.read_exact(&mut body).unwrap();
            let err_body = r#"{"error":"This Bot is not allowed to use drive."}"#;
            let reply = format!(
                "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                err_body.len(),
                err_body
            );
            sock.write_all(reply.as_bytes()).unwrap();
        });

        let mut stdin = Cursor::new(b"{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"tools/list\"}\n");
        let mut stdout = Vec::new();
        run_with_io(&target_url, &api, "bot1", "tok", &mut stdin, &mut stdout).unwrap();

        let resp: Value = serde_json::from_str(String::from_utf8(stdout).unwrap().trim()).unwrap();
        assert_eq!(resp["id"], 9);
        assert!(resp["error"]["message"].as_str().unwrap().contains("403"));
    }
}
