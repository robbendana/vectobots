//! The laptop helper: lets the Bots a user chose see and use this computer, under the user's eye.
//! See docs/laptop.md. Nothing here listens on the network: it asks the server for work.
//!
//!   laptop-helper pair <server address> <code>   Pair once, with the code from Settings > Laptop
//!   laptop-helper run                            Run (shows a banner while a Bot is in control)
//!   laptop-helper run --demo                     Run against a pretend computer (tests, no control)
//!   laptop-helper add-app "<name>"              Let Bots open an app installed for this user (folder name under Programs)
//!   laptop-helper forget                         Forget the pairing on this computer
//!   laptop-helper see-all on|off                 Let Bots see everything (passwords, banking) or block private windows again
//!   laptop-helper capture-test                   Save a picture of the screen (no blocking) to Downloads, to see if capture works
//!   laptop-helper check                          List the open windows and which ones are protected, and why
//!   laptop-helper config                         Print where the settings file is

mod client;
mod config;
mod exec;
mod fake;
mod guard;
mod image;
mod install;
mod keys;
mod platform;
mod update;
#[cfg(windows)]
mod win;

use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["pair", server, code] => {
            let name = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "Laptop".into());
            if !client::server_ok(server) {
                fail("The server address must start with https://");
            }
            match client::pair(server, code, &name) {
                Ok(token) => {
                    let mut c = config::load();
                    c.server = server.trim_end_matches('/').to_string();
                    c.token = token;
                    match config::save(&c) {
                        Ok(()) => println!("Paired. Now run: laptop-helper run"),
                        Err(e) => fail(&format!("Paired, but couldn't save the settings: {e}")),
                    }
                }
                Err(e) => fail(&e),
            }
        }
        ["setup", server, code] => setup_now(server, code, false),
        ["uninstall"] => {
            #[cfg(windows)]
            println!("{}", install::remove());
            #[cfg(not(windows))]
            fail("This command works on Windows only.");
        }
        ["version"] | ["--version"] => println!("{} ({})", update::current(), std::hint::black_box(update::VERSION_MARKER)),
        ["add-app", name] => {
            let programs = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).map(|p| p.join("Programs")).unwrap_or_default();
            match config::find_app(&programs, name) {
                Ok(exe) => {
                    let mut c = config::load();
                    c.apps.insert(name.trim().to_lowercase(), exe.display().to_string());
                    match config::save(&c) {
                        Ok(()) => println!("Added \"{}\" ({}). Restart the helper to use it.", name.to_lowercase(), exe.display()),
                        Err(e) => fail(&e),
                    }
                }
                Err(e) => fail(&e),
            }
        }
        ["see-all", mode @ ("on" | "off")] => {
            let mut c = config::load();
            c.see_all = *mode == "on";
            match config::save(&c) {
                Ok(()) if c.see_all => println!("On. Bots you allow will see EVERYTHING on screen, including passwords and banking. Only the taskbar, Run box, shells and Windows security prompts stay blocked. Restart the helper. Turn off: laptop-helper see-all off"),
                Ok(()) => println!("Off. Private windows are blocked again. Restart the helper."),
                Err(e) => fail(&e),
            }
        }
        ["capture-test"] => {
            #[cfg(windows)]
            {
                use platform::Platform;
                let dir = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).unwrap_or_default().join("Downloads");
                match win::Real.capture().and_then(|f| f.png()) {
                    Ok(png) => {
                        let file = dir.join("laptop-capture-test.png");
                        match std::fs::write(&file, png) {
                            Ok(()) => println!("Saved {}. Open it: it should show your screen. If it is black, the capture itself fails on this computer.", file.display()),
                            Err(e) => fail(&format!("Couldn't save: {e}")),
                        }
                    }
                    Err(e) => fail(&e),
                }
            }
            #[cfg(not(windows))]
            fail("This command works on Windows only.");
        }
        ["forget"] => {
            let mut c = config::load();
            c.token.clear();
            let _ = config::save(&c);
            println!("Forgotten. Also choose Unpair in Settings > Laptop.");
        }
        ["config"] => println!("{}", config::path().display()),
        ["check"] => {
            #[cfg(windows)]
            {
                use platform::Platform;
                let cfg = config::load();
                println!("Open windows, top first. PROTECTED means a Bot cannot see or touch it, and why.\n");
                for w in win::Real.windows() {
                    let why = guard::why(&w.title, &w.exe, &w.class, &cfg.protected, cfg.see_all);
                    println!("{} | program {} | class {} | {}x{} at {},{}{}", if w.title.is_empty() { "(no title)" } else { &w.title }, w.exe, w.class, w.rect.2 - w.rect.0, w.rect.3 - w.rect.1, w.rect.0, w.rect.1, if w.foreground { " | IN FRONT" } else { "" });
                    if let Some(why) = why {
                        println!("    PROTECTED: {why}");
                    }
                }
            }
            #[cfg(not(windows))]
            fail("This command works on Windows only.");
        }
        [] if install::embedded_setup().is_some() => {
            // Opened from the app's "Set up" button: the server's address and a fresh code are inside this file.
            let (server, code) = install::embedded_setup().unwrap();
            setup_now(&server, &code, true);
        }
        [] | ["run"] | ["run", "--demo"] | ["run", "--background"] => {
            // Started by Windows at sign-in: no window of its own, so let go of the console it was given.
            #[cfg(windows)]
            if a.contains(&"--background") {
                win::hide_console();
            }
            let mut cfg = config::load();
            if cfg.token.is_empty() && a.is_empty() {
                // Double-clicked for the first time: ask for the two things pairing needs.
                cfg = ask_and_pair();
            }
            if cfg.token.is_empty() || cfg.server.is_empty() {
                fail("Not paired yet. Run: laptop-helper pair <server address> <code>");
            }
            if !client::server_ok(&cfg.server) {
                fail("The saved server address is not https. Pair again with an https:// address.");
            }
            let shared = Arc::new(client::Shared::default());
            let demo = a.contains(&"--demo");
            #[cfg(windows)]
            if !demo {
                win::run(cfg, shared);
                return;
            }
            if !demo {
                fail("The real helper runs on Windows only. Use --demo to try it against a pretend computer.");
            }
            let p = fake::Fake::new(Vec::new());
            println!("Demo mode: nothing real is controlled.");
            client::run(&p, &cfg, &shared);
        }
        _ => println!("{}", include_str!("main.rs").lines().skip(3).take(10).map(|l| l.trim_start_matches("//! ").trim_start_matches("//!")).collect::<Vec<_>>().join("\n")),
    }
}

/// Pairs with the server, then (on Windows) installs, registers the startup task and starts. `wait` keeps the window open a few seconds.
fn setup_now(server: &str, code: &str, wait: bool) {
    println!("Setting up the VectoBots helper...");
    let done = |ok: bool, msg: &str| {
        if ok {
            println!("{msg}");
            if wait {
                std::thread::sleep(std::time::Duration::from_secs(6));
            }
        } else {
            eprintln!("{msg}");
            if wait {
                eprintln!("Go back to VectoBots, press Set up again, and open the new file. Press Enter to close.");
                let _ = std::io::stdin().read_line(&mut String::new());
            }
            std::process::exit(1);
        }
    };
    let name = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "Laptop".into());
    if !client::server_ok(server) {
        return done(false, "The server address must start with https://");
    }
    let token = match client::pair(server, code, &name) {
        Ok(t) => t,
        Err(e) => return done(false, &e),
    };
    let mut c = config::load();
    c.server = server.trim_end_matches('/').to_string();
    c.token = token;
    if let Err(e) = config::save(&c) {
        return done(false, &format!("Paired, but couldn't save the settings: {e}"));
    }
    #[cfg(windows)]
    match install::setup() {
        Ok(msg) => done(true, &format!("Paired. {msg} You can go back to VectoBots.")),
        Err(e) => done(false, &format!("Paired, but: {e}")),
    }
    #[cfg(not(windows))]
    done(true, "Paired. Starting by itself at sign-in works on Windows only. Run: laptop-helper run");
}

fn ask(question: &str) -> String {
    use std::io::Write;
    print!("{question} ");
    let _ = std::io::stdout().flush();
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
    s.trim().to_string()
}

/// First start: asks for the server address and the code from Settings > Laptop, pairs, and saves.
fn ask_and_pair() -> config::Config {
    println!("First start. In the web app, open Settings > Laptop and press \"Make a pairing code\".");
    let server = ask("Server address (like https://your-server.example):");
    if !client::server_ok(&server) {
        fail("The server address must start with https://");
    }
    let code = ask("Pairing code:");
    let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Laptop".into());
    match client::pair(&server, &code, &name) {
        Ok(token) => {
            let mut c = config::load();
            c.server = server.trim_end_matches('/').to_string();
            c.token = token;
            if let Err(e) = config::save(&c) {
                fail(&format!("Paired, but couldn't save the settings: {e}"));
            }
            println!("Paired.");
            c
        }
        Err(e) => fail(&e),
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(1);
}
