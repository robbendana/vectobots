//! `botctl guide`: read the built-in VectoBots guide. Fixed text, no server call.

use super::Api;

#[path = "../guide.rs"]
mod text;

pub const HELP: &str = "  botctl guide [<topic>]                           How VectoBots works: list the topics, or read one";

pub fn run(_bot: &str, args: &[&str], _api: Api) -> Option<Result<String, String>> {
    match args {
        ["guide"] => Some(text::read(None)),
        ["guide", topic] => Some(text::read(Some(topic))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn botctl_guide_lists_and_reads() {
        let api = |_: &str, _: &str, _: Option<String>| -> Result<String, String> { Err("no server".into()) };
        assert!(run("b", &["guide"], &api).unwrap().unwrap().contains("- chats [live]"));
        assert!(run("b", &["guide", "costs"], &api).unwrap().unwrap().starts_with("costs [live]"));
        assert!(run("b", &["guide", "nope"], &api).unwrap().is_err());
        assert!(run("b", &["routines"], &api).is_none());
    }
}
