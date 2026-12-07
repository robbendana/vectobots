//! The wall behind a project's "Network access" setting (None / Limited / Full), for the project's terminals.
//! Plain words: docs/vectocode-env.md ("Network access").
//!
//! How it works, and what it covers:
//! - **None**: the shell starts in a new, empty network room (a Linux user + network namespace) that has only the loopback
//!   (127.0.0.1, inside that room). No interface, no route: nothing leaves the room. Needs no admin rights.
//! - **Limited**: the same empty room, plus one door: a small program inside the room listens on 127.0.0.1:3128 and hands every
//!   connection over a file socket to the allow-list proxy below, which runs in the server. The proxy lets through only the
//!   listed sites (the site itself and its sub-sites), only ports 80 and 443, and never a private, loopback or Tailscale address.
//!   `HTTP_PROXY` and `HTTPS_PROXY` point at that door, but the wall does not depend on a program obeying them: with no other
//!   route, a program that ignores them simply cannot connect.
//! - **Full**: nothing is changed.
//! - **Fail closed**: the wall is built by a small helper (this same program started with `__netwall`, see `netwall_init`)
//!   that never starts the shell unless the room is in place. If the room cannot be made, the terminal does not start.
//!
//! Not covered: files and unix sockets the app's own Linux user can open (the room only closes the network), and Bots.

use super::code_env;
use crate::runner::App;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UnixListener, UnixStream};

/// The marker the helper is started with.
pub const MARK: &str = "__netwall";
/// The helper exits with this when it could not build the room (and so did not start anything).
pub const FAILED: i32 = 125;
/// The proxy door inside the room.
pub const DOOR_PORT: u16 = 3128;

#[derive(Clone, Debug, PartialEq)]
pub enum Policy {
    Full,
    None,
    Limited(Vec<String>),
}

/// What the project's setting says. A project whose person never chose a Network access (older projects keep the
/// default) is Full, as before: nothing is walled until they pick None or Limited.
pub fn policy_of(app: &App, id: &str) -> Policy {
    // A setting that cannot be read is not "never chosen": the wall stays shut (None) instead of opening to Full.
    match code_env::saved_settings_checked(app, id) {
        Some(s) => policy_from(&s),
        None => Policy::None,
    }
}

pub fn policy_from(settings: &serde_json::Value) -> Policy {
    let e = &settings["environment"];
    if e["network_set"].as_bool() != Some(true) {
        return Policy::Full;
    }
    match e["network"].as_str() {
        Some("none") => Policy::None,
        Some("limited") => Policy::Limited(e["allow"].as_array().map(|a| a.iter().filter_map(|h| h.as_str()).map(|h| h.trim().trim_end_matches('.').to_ascii_lowercase()).filter(|h| !h.is_empty()).collect()).unwrap_or_default()),
        _ => Policy::Full,
    }
}

/// True when `host` is one of the listed sites or one of their sub-sites.
pub fn host_allowed(allow: &[String], host: &str) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    !h.is_empty() && allow.iter().any(|a| &h == a || h.ends_with(&format!(".{a}")))
}

/// An address a person's own sites could never be: this machine, the local network, Tailscale, link-local, and so on.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            !(v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified() || v.is_broadcast() || v.is_multicast() || v.is_documentation() || o[0] == 0 || (o[0] == 100 && (64..128).contains(&o[1])) || (o[0] == 198 && (o[1] == 18 || o[1] == 19)) || (o[0] == 192 && o[1] == 0 && o[2] == 0) || o[0] >= 240)
        }
        IpAddr::V6(v) => {
            if let Some(m) = v.to_ipv4_mapped() {
                return is_public(IpAddr::V4(m));
            }
            let s = v.segments();
            !(v.is_loopback() || v.is_unspecified() || v.is_multicast() || (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80 || (s[0] == 0x64 && s[1] == 0xff9b))
        }
    }
}

// ---------------------------------------------------------------- The helper (runs before main, in a fresh process)

#[used]
#[unsafe(link_section = ".init_array")]
static NETWALL_INIT: extern "C" fn() = netwall_init;

extern "C" fn netwall_init() {
    let Ok(raw) = std::fs::read("/proc/self/cmdline") else { return };
    let args: Vec<String> = raw.split(|b| *b == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).to_string()).collect();
    if args.len() < 6 || args[1] != MARK || args[4] != "--" {
        return;
    }
    helper(&args[2], &args[3], &args[5..]);
}

fn die(why: &str) -> ! {
    eprintln!("NETWALL: {why}");
    std::process::exit(FAILED)
}

fn os_err(what: &str) -> String {
    format!("{what}: {}", std::io::Error::last_os_error())
}

/// Builds the empty room and then starts the program in it. Never returns.
fn helper(mode: &str, sock: &str, prog: &[String]) -> ! {
    use std::os::unix::process::CommandExt;
    if mode != "none" && !(mode == "limited" && sock != "-") {
        die("unknown wall");
    }
    unsafe {
        let (uid, gid) = (libc::geteuid(), libc::getegid());
        if libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNET) != 0 {
            die(&os_err("the server could not make a private network"));
        }
        // Only our own user and group are mapped, so nothing is gained and the shell stays the same user.
        let w = |f: &str, s: String| std::fs::write(format!("/proc/self/{f}"), s);
        if w("setgroups", "deny".into()).is_err() || w("uid_map", format!("{uid} {uid} 1\n")).is_err() || w("gid_map", format!("{gid} {gid} 1\n")).is_err() {
            die("the server could not set up its private user");
        }
        // The loopback only (127.0.0.1, inside this room).
        let s = libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0);
        if s < 0 {
            die(&os_err("no socket in the private network"));
        }
        let mut ifr: libc::ifreq = std::mem::zeroed();
        for (i, b) in b"lo\0".iter().enumerate() {
            ifr.ifr_name[i] = *b as libc::c_char;
        }
        if libc::ioctl(s, libc::SIOCGIFFLAGS as _, &mut ifr) != 0 {
            die(&os_err("could not read the loopback"));
        }
        ifr.ifr_ifru.ifru_flags |= (libc::IFF_UP | libc::IFF_RUNNING) as libc::c_short;
        if libc::ioctl(s, libc::SIOCSIFFLAGS as _, &mut ifr) != 0 {
            die(&os_err("could not turn on the loopback"));
        }
        libc::close(s);
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    }
    let run = |prog: &[String]| -> ! {
        let e = std::process::Command::new(&prog[0]).args(&prog[1..]).exec();
        eprintln!("NETWALL: could not start {}: {e}", prog[0]);
        std::process::exit(127)
    };
    if mode == "none" {
        run(prog);
    }
    // Limited: the one door. Listen first, so it is there before the shell can look for it.
    let listener = match std::net::TcpListener::bind(("127.0.0.1", DOOR_PORT)) {
        Ok(l) => l,
        Err(e) => die(&format!("could not open the door inside the wall: {e}")),
    };
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        die(&os_err("could not start the shell"));
    }
    if pid == 0 {
        drop(listener);
        unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) };
        run(prog);
    }
    let sock = sock.to_string();
    std::thread::spawn(move || {
        for c in listener.incoming().flatten() {
            let sock = sock.clone();
            std::thread::spawn(move || {
                let Ok(u) = std::os::unix::net::UnixStream::connect(&sock) else { return };
                let (Ok(mut c2), Ok(mut u2)) = (c.try_clone(), u.try_clone()) else { return };
                let (mut c, mut u) = (c, u);
                let t = std::thread::spawn(move || {
                    let _ = std::io::copy(&mut u2, &mut c2);
                    let _ = c2.shutdown(std::net::Shutdown::Both);
                });
                let _ = std::io::copy(&mut c, &mut u);
                let _ = u.shutdown(std::net::Shutdown::Both);
                let _ = t.join();
            });
        }
    });
    let mut status = 0;
    loop {
        let r = unsafe { libc::waitpid(pid, &mut status, 0) };
        if r == pid {
            break;
        }
        if r < 0 && std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            break;
        }
    }
    let code = if libc::WIFEXITED(status) { libc::WEXITSTATUS(status) } else { 128 + libc::WTERMSIG(status) };
    std::process::exit(code)
}

// ---------------------------------------------------------------- The plan for one terminal

/// What a terminal needs to start inside the wall. Dropping it takes the allow-list door away.
pub struct Plan {
    /// Words to put in front of the program (the helper). Empty for Full.
    pub prefix: Vec<String>,
    /// Extra environment (the proxy words for Limited).
    pub env: Vec<(String, String)>,
    pub policy: Policy,
    _door: Option<Door>,
}

impl Plan {
    pub fn full() -> Plan {
        Plan { prefix: vec![], env: vec![], policy: Policy::Full, _door: None }
    }
    /// The note that says what is true, in plain words.
    pub fn note(&self) -> String {
        match &self.policy {
            Policy::Full => "Network access is Full: this command can reach anything the app can reach.".into(),
            Policy::None => "Network access is None: this command ran with no network, so nothing leaves it (only its own 127.0.0.1).".into(),
            Policy::Limited(a) => format!("Network access is Limited: this command can reach only {} (web, ports 80 and 443).", if a.is_empty() { "no sites".to_string() } else { a.join(", ") }),
        }
    }
}

struct Door {
    path: PathBuf,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Door {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_file(&self.path);
    }
}

fn helper_exe() -> Result<String, String> {
    std::env::current_exe().map(|p| p.to_string_lossy().to_string()).map_err(|e| format!("the server cannot find itself ({e})"))
}

/// Tries to build a room and run a tiny program in it. `Ok` means the wall works on this machine.
pub fn probe() -> Result<(), String> {
    let exe = helper_exe()?;
    let o = std::process::Command::new(exe)
        .args([MARK, "none", "-", "--", "/bin/sh", "-c", "exit 0"])
        .env_clear()
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("the helper could not start ({e})"))?;
    if o.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&o.stderr);
    let line = err.lines().find_map(|l| l.strip_prefix("NETWALL: ")).unwrap_or("the helper stopped");
    Err(line.to_string())
}

/// The plain sentence for a project whose setting cannot be made real here.
pub fn refusal(p: &Policy, why: &str) -> String {
    format!("This project's Network access is {}, and this server cannot build the wall that makes it real ({why}). The terminal was not started, so nothing ran with open network. Set Network access to Full, or ask whoever runs the server to allow user namespaces.", if matches!(p, Policy::None) { "None" } else { "Limited" })
}

/// Plans a terminal for `policy`. For None and Limited it first proves the wall works; if it does not, it says why and
/// the caller must not start anything. Must be called inside the server's runtime (Limited starts the door).
pub fn plan(policy: &Policy) -> Result<Plan, String> {
    plan_with(policy, false, if *policy == Policy::Full { Ok(()) } else { probe() })
}

/// `probed` is what `probe()` said (a test can pass a failure).
fn plan_with(policy: &Policy, open_for_test: bool, probed: Result<(), String>) -> Result<Plan, String> {
    if *policy == Policy::Full {
        return Ok(Plan::full());
    }
    probed.map_err(|why| refusal(policy, &why))?;
    let exe = helper_exe().map_err(|why| refusal(policy, &why))?;
    match policy {
        Policy::Full => unreachable!(),
        Policy::None => Ok(Plan { prefix: vec![exe, MARK.into(), "none".into(), "-".into(), "--".into()], env: vec![], policy: policy.clone(), _door: None }),
        Policy::Limited(allow) => {
            let path = std::env::temp_dir().join(format!("botd-wall-{}-{:x}.sock", std::process::id(), rand_u64()));
            let _ = std::fs::remove_file(&path);
            let l = UnixListener::bind(&path).map_err(|e| refusal(policy, &format!("the door could not be opened: {e}")))?;
            let (allow, perms) = (Arc::new(allow.clone()), Arc::new(tokio::sync::Semaphore::new(64)));
            let task = tokio::spawn(async move {
                loop {
                    let Ok((c, _)) = l.accept().await else { break };
                    let (allow, permit) = (allow.clone(), perms.clone().acquire_owned().await);
                    tokio::spawn(async move {
                        let _p = permit;
                        serve_one(c, &allow, open_for_test).await;
                    });
                }
            });
            let url = format!("http://127.0.0.1:{DOOR_PORT}");
            let mut env: Vec<(String, String)> = Vec::new();
            for k in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"] {
                env.push((k.into(), url.clone()));
            }
            env.push(("NO_PROXY".into(), "localhost,127.0.0.1".into()));
            env.push(("no_proxy".into(), "localhost,127.0.0.1".into()));
            Ok(Plan { prefix: vec![exe, MARK.into(), "limited".into(), path.to_string_lossy().to_string(), "--".into()], env, policy: policy.clone(), _door: Some(Door { path, task }) })
        }
    }
}

fn rand_u64() -> u64 {
    let mut b = [0u8; 8];
    let _ = std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b));
    u64::from_le_bytes(b)
}

// ---------------------------------------------------------------- The allow-list proxy

const HEAD_MAX: usize = 16 * 1024;

async fn reply(c: &mut UnixStream, code: u16, text: &str) {
    let body = format!("{text}\n");
    let _ = c.write_all(format!("HTTP/1.1 {code} {}\r\nContent-Type: text/plain\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", if code == 403 { "Forbidden" } else { "Bad Request" }, body.len()).as_bytes()).await;
}

/// One connection from the room: read the request line, check the site, then pass bytes both ways.
async fn serve_one(mut c: UnixStream, allow: &[String], open_for_test: bool) {
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 2048];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > HEAD_MAX {
            return reply(&mut c, 400, "That request is too big.").await;
        }
        match tokio::time::timeout(Duration::from_secs(10), c.read(&mut tmp)).await {
            Ok(Ok(n)) if n > 0 => buf.extend_from_slice(&tmp[..n]),
            _ => return,
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut w = first.split_whitespace();
    let (method, target, version) = (w.next().unwrap_or(""), w.next().unwrap_or(""), w.next().unwrap_or("HTTP/1.1"));
    let connect = method.eq_ignore_ascii_case("CONNECT");
    let (host, port, path) = if connect {
        match target.rsplit_once(':').and_then(|(h, p)| Some((h.to_string(), p.parse::<u16>().ok()?))) {
            Some((h, p)) => (h, p, String::new()),
            None => return reply(&mut c, 400, "Say which site and port.").await,
        }
    } else if let Some(rest) = target.strip_prefix("http://") {
        let (auth, path) = rest.split_once('/').map(|(a, p)| (a, format!("/{p}"))).unwrap_or((rest, "/".into()));
        let auth = auth.rsplit('@').next().unwrap_or(auth);
        let (h, p) = match auth.rsplit_once(':') {
            Some((h, p)) => match p.parse::<u16>() {
                Ok(p) => (h.to_string(), p),
                Err(_) => return reply(&mut c, 400, "Bad port.").await,
            },
            None => (auth.to_string(), 80),
        };
        (h, p, path)
    } else {
        return reply(&mut c, 400, "Only web addresses can go through here.").await;
    };
    let host = host.trim_matches(|ch| ch == '[' || ch == ']').to_ascii_lowercase();
    if !host_allowed(allow, &host) {
        return reply(&mut c, 403, &format!("Blocked: {host} is not on this project's list of allowed sites.")).await;
    }
    if !open_for_test && port != 80 && port != 443 {
        return reply(&mut c, 403, "Blocked: only the web ports 80 and 443 are allowed.").await;
    }
    // The server looks the name up itself and connects to the address it got, so a name cannot lead somewhere private.
    let addrs: Vec<std::net::SocketAddr> = match host.parse::<IpAddr>() {
        Ok(ip) => vec![(ip, port).into()],
        Err(_) => match tokio::time::timeout(Duration::from_secs(10), tokio::net::lookup_host((host.as_str(), port))).await {
            Ok(Ok(a)) => a.collect(),
            _ => return reply(&mut c, 403, &format!("Blocked: the server could not find {host}.")).await,
        },
    };
    let addrs: Vec<_> = addrs.into_iter().filter(|a| open_for_test || is_public(a.ip())).collect();
    if addrs.is_empty() {
        return reply(&mut c, 403, &format!("Blocked: {host} points at a private address.")).await;
    }
    let mut up = None;
    for a in addrs {
        if let Ok(Ok(s)) = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(a)).await {
            up = Some(s);
            break;
        }
    }
    let Some(mut up) = up else { return reply(&mut c, 403, &format!("Blocked: could not connect to {host}.")).await };
    if connect {
        if c.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await.is_err() {
            return;
        }
        // Anything the room sent after the head already belongs to the tunnel.
        if buf.len() > head_end && up.write_all(&buf[head_end..]).await.is_err() {
            return;
        }
    } else {
        // A plain request: forward it in the normal form, one request per connection.
        let mut out = format!("{method} {path} {version}\r\n");
        for l in lines {
            let name = l.split(':').next().unwrap_or("").trim().to_ascii_lowercase();
            if l.is_empty() || ["connection", "proxy-connection", "proxy-authorization", "keep-alive"].contains(&name.as_str()) {
                continue;
            }
            out.push_str(l);
            out.push_str("\r\n");
        }
        out.push_str("Connection: close\r\n\r\n");
        let mut bytes = out.into_bytes();
        bytes.extend_from_slice(&buf[head_end..]);
        if up.write_all(&bytes).await.is_err() {
            return;
        }
    }
    let _ = tokio::io::copy_bidirectional(&mut c, &mut up).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_setting_is_full_until_a_person_chooses_and_the_list_is_read_whole() {
        assert_eq!(policy_from(&json!({ "environment": { "network": "limited", "allow": ["a.com"] } })), Policy::Full, "never chosen");
        assert_eq!(policy_from(&json!({ "environment": { "network": "none", "network_set": true } })), Policy::None);
        assert_eq!(policy_from(&json!({ "environment": { "network": "limited", "network_set": true, "allow": ["Api.Example.com.", "x.org"] } })), Policy::Limited(vec!["api.example.com".into(), "x.org".into()]));
        assert_eq!(policy_from(&json!({ "environment": { "network": "limited", "network_set": true } })), Policy::Limited(vec![]), "limited with an empty list lets nothing through");
        assert_eq!(policy_from(&json!({ "environment": { "network": "full", "network_set": true } })), Policy::Full);
    }

    #[test]
    fn a_site_matches_itself_and_its_sub_sites_only() {
        let a = vec!["example.com".to_string()];
        assert!(host_allowed(&a, "example.com") && host_allowed(&a, "API.example.com") && host_allowed(&a, "example.com."));
        assert!(!host_allowed(&a, "notexample.com") && !host_allowed(&a, "example.com.evil.org") && !host_allowed(&a, "") && !host_allowed(&[], "example.com"));
    }

    #[test]
    fn private_and_local_addresses_are_never_public() {
        for s in ["127.0.0.1", "10.1.2.3", "192.168.0.9", "172.16.5.5", "169.254.169.254", "100.64.1.1", "100.100.100.100", "0.0.0.0", "224.0.0.1", "::1", "fe80::1", "fd00::1", "::ffff:127.0.0.1", "::ffff:10.0.0.1"] {
            assert!(!is_public(s.parse().unwrap()), "{s}");
        }
        for s in ["8.8.8.8", "1.1.1.1", "93.184.216.34", "2606:4700:4700::1111"] {
            assert!(is_public(s.parse().unwrap()), "{s}");
        }
    }

    /// Asks the server's own proxy something directly (no room), over a file socket.
    async fn ask(allow: &[&str], open: bool, req: &str) -> String {
        let path = std::env::temp_dir().join(format!("nw-test-{:x}.sock", rand_u64()));
        let l = UnixListener::bind(&path).unwrap();
        let allow: Vec<String> = allow.iter().map(|s| s.to_string()).collect();
        let srv = tokio::spawn(async move {
            let (c, _) = l.accept().await.unwrap();
            serve_one(c, &allow, open).await;
        });
        let mut c = UnixStream::connect(&path).await.unwrap();
        c.write_all(req.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(5), async {
            let mut b = [0u8; 4096];
            while let Ok(n) = c.read(&mut b).await {
                if n == 0 {
                    break;
                }
                out.extend_from_slice(&b[..n]);
                let s = String::from_utf8_lossy(&out);
                if s.contains("hello-from-upstream") || s.contains("Blocked") || s.starts_with("HTTP/1.1 400") {
                    break;
                }
            }
        })
        .await;
        srv.abort();
        let _ = std::fs::remove_file(&path);
        String::from_utf8_lossy(&out).to_string()
    }

    async fn upstream() -> u16 {
        let up = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = up.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = up.accept().await else { break };
                tokio::spawn(async move {
                    let mut b = [0u8; 2048];
                    let n = s.read(&mut b).await.unwrap_or(0);
                    let got = String::from_utf8_lossy(&b[..n]).to_string();
                    let _ = s.write_all(format!("hello-from-upstream [{}]", got.lines().next().unwrap_or("")).as_bytes()).await;
                });
            }
        });
        port
    }

    #[tokio::test]
    async fn the_proxy_lets_listed_sites_through_and_refuses_the_rest() {
        let port = upstream().await;
        // Tunnel (CONNECT) to a listed site: 200, then the upstream's own words.
        let r = ask(&["127.0.0.1"], true, &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: x\r\n\r\nping\r\n")).await;
        assert!(r.starts_with("HTTP/1.1 200") && r.contains("hello-from-upstream"), "{r}");
        // A plain request is passed on in the normal form (path only), with Connection: close.
        let r = ask(&["127.0.0.1"], true, &format!("GET http://127.0.0.1:{port}/x?y=1 HTTP/1.1\r\nHost: 127.0.0.1\r\nProxy-Connection: keep-alive\r\n\r\n")).await;
        assert!(r.contains("hello-from-upstream [GET /x?y=1 HTTP/1.1]"), "{r}");
        // A site that is not listed is refused.
        let r = ask(&["example.com"], true, &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\n")).await;
        assert!(r.starts_with("HTTP/1.1 403") && r.contains("not on this project's list"), "{r}");
        let r = ask(&["example.com"], false, "CONNECT evil.org:443 HTTP/1.1\r\n\r\n").await;
        assert!(r.starts_with("HTTP/1.1 403"), "{r}");
        // Listed, but the address is this machine: refused (the real rules, not the test ones).
        let r = ask(&["127.0.0.1", "localhost"], false, "CONNECT 127.0.0.1:443 HTTP/1.1\r\n\r\n").await;
        assert!(r.contains("private address"), "{r}");
        let r = ask(&["localhost"], false, "CONNECT localhost:443 HTTP/1.1\r\n\r\n").await;
        assert!(r.contains("private address") || r.contains("could not find"), "{r}");
        // Listed, but not a web port.
        let r = ask(&["example.com"], false, "CONNECT example.com:22 HTTP/1.1\r\n\r\n").await;
        assert!(r.contains("only the web ports"), "{r}");
        // Not a proxy request at all.
        let r = ask(&["example.com"], false, "GET /secret HTTP/1.1\r\n\r\n").await;
        assert!(r.starts_with("HTTP/1.1 400"), "{r}");
    }

    /// The real wall needs private network rooms. If this machine does not allow them, say so and skip.
    fn wall_here() -> bool {
        match probe() {
            Ok(()) => true,
            Err(why) => {
                eprintln!("SKIPPED: this machine cannot build private network rooms ({why}), so the wall tests cannot run here.");
                false
            }
        }
    }

    /// Runs `script` with bash inside the plan's room and returns (what it printed, exit code).
    async fn run_in(plan: &Plan, script: &str) -> (String, Option<i32>) {
        let mut all = plan.prefix.clone();
        all.extend(["/bin/bash".to_string(), "-c".to_string(), script.to_string()]);
        let mut cmd = tokio::process::Command::new(&all[0]);
        cmd.args(&all[1..]).env_clear().env("PATH", std::env::var("PATH").unwrap_or_default());
        for (k, v) in &plan.env {
            cmd.env(k, v);
        }
        let o = tokio::time::timeout(Duration::from_secs(20), cmd.output()).await.expect("finished").unwrap();
        (format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)), o.status.code())
    }

    #[tokio::test]
    async fn none_is_a_room_with_no_way_out_and_full_is_not() {
        if !wall_here() {
            return;
        }
        let host = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = host.local_addr().unwrap().port();
        let try_it = format!("(exec 3<>/dev/tcp/127.0.0.1/{port}) 2>/dev/null && echo REACHED || echo BLOCKED");
        // Without the wall the program reaches the server's own port (the control).
        assert!(run_in(&Plan::full(), &try_it).await.0.contains("REACHED"));
        let none = plan(&Policy::None).unwrap();
        let out = run_in(&none, &try_it).await.0;
        assert!(out.contains("BLOCKED") && !out.contains("REACHED"), "{out}");
        // It is a different network room, and has no interface but the loopback.
        let host_ns = std::fs::read_link("/proc/self/ns/net").unwrap().to_string_lossy().to_string();
        let out = run_in(&none, "readlink /proc/self/ns/net; cat /proc/net/dev | tail -n +3 | cut -d: -f1 | tr -d ' ' | tr '\\n' ','").await.0;
        assert!(!out.contains(&host_ns) && out.trim_end().ends_with("lo,"), "{out}");
        // The shell cannot walk back out to the server's room.
        let out = run_in(&none, "nsenter --net=/proc/1/ns/net true 2>&1 && echo ESCAPED || echo STAYED").await.0;
        assert!(!out.contains("ESCAPED"), "{out}");
        // The exit code of the command comes back through the helper.
        assert_eq!(run_in(&none, "exit 7").await.1, Some(7));
    }

    #[tokio::test]
    async fn limited_reaches_only_the_door_and_the_door_only_the_listed_sites() {
        if !wall_here() {
            return;
        }
        let port = upstream().await;
        let p = plan_with(&Policy::Limited(vec!["127.0.0.1".into()]), true, Ok(())).unwrap();
        assert!(p.env.iter().any(|(k, v)| k == "HTTPS_PROXY" && v == "http://127.0.0.1:3128"));
        // Straight to the server's port: not reachable (no route out of the room).
        let out = run_in(&p, &format!("(exec 3<>/dev/tcp/127.0.0.1/{port}) 2>/dev/null && echo REACHED || echo BLOCKED")).await.0;
        assert!(out.contains("BLOCKED"), "{out}");
        // Through the door to a listed site: works.
        let out = run_in(&p, &format!("exec 3<>/dev/tcp/127.0.0.1/3128; printf 'CONNECT 127.0.0.1:{port} HTTP/1.1\\r\\n\\r\\nhi\\r\\n' >&3; timeout 5 cat <&3")).await.0;
        assert!(out.contains("200 Connection Established") && out.contains("hello-from-upstream"), "{out}");
        // Through the door to a site that is not listed: refused.
        let out = run_in(&p, "exec 3<>/dev/tcp/127.0.0.1/3128; printf 'CONNECT evil.example.org:443 HTTP/1.1\\r\\n\\r\\n' >&3; timeout 5 cat <&3").await.0;
        assert!(out.contains("403") && out.contains("not on this project's list"), "{out}");
        // The exit code comes back through the helper, and the door is gone when the plan is dropped.
        assert_eq!(run_in(&p, "exit 5").await.1, Some(5));
        let sock = p.prefix[3].clone();
        drop(p);
        assert!(!std::path::Path::new(&sock).exists());
    }

    #[test]
    fn if_the_room_cannot_be_made_nothing_starts() {
        // A helper told to build a wall it does not know stops with the failure code and runs nothing.
        let exe = helper_exe().unwrap();
        let marker = std::env::temp_dir().join(format!("nw-ran-{}", rand_u64()));
        let o = std::process::Command::new(&exe).args([MARK, "bogus", "-", "--", "/bin/sh", "-c", &format!("touch {}", marker.display())]).output().unwrap();
        assert_eq!(o.status.code(), Some(FAILED));
        assert!(!marker.exists(), "the program must not run when the wall is not in place");
        assert!(String::from_utf8_lossy(&o.stderr).contains("NETWALL:"));
        // The refusal is a plain sentence and names the setting.
        let m = refusal(&Policy::None, "x");
        assert!(m.contains("Network access is None") && m.contains("was not started"), "{m}");
        // Fail closed: when the wall cannot be proven, None and Limited give no plan at all (so no terminal), and Full still does.
        let broken = || Err("user namespaces are switched off".to_string());
        let e = plan_with(&Policy::None, false, broken()).err().expect("None must refuse");
        assert!(e.contains("user namespaces are switched off") && e.contains("Network access is None") && e.contains("Set Network access to Full"), "{e}");
        let e = plan_with(&Policy::Limited(vec!["a.com".into()]), false, broken()).err().expect("Limited must refuse");
        assert!(e.contains("Network access is Limited"), "{e}");
        assert!(plan_with(&Policy::Full, false, broken()).is_ok());
    }
}
