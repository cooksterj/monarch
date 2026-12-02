//! Monarch's OpenCode plugin as `monarch setup` writes it: the script
//! built into this binary, told which `monarch` to run and which events
//! to pass on.

use std::path::Path;

use crate::HookCommand;

/// The plugin with its two blanks still in it.
const TEMPLATE: &str = include_str!("../../plugins/opencode/monarch.js");

/// The plugin that runs `program` (this binary, as hooks name it).
pub(crate) fn opencode_plugin(program: &Path) -> String {
    let program = program.to_string_lossy();
    let quoted = serde_json::to_string(program.as_ref()).unwrap_or_default();
    let events = serde_json::to_string(HookCommand::OpenCode.events()).unwrap_or_default();
    TEMPLATE
        .replace("\"__MONARCH_PROGRAM__\"", &quoted)
        .replace("__MONARCH_EVENTS__", &events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plugin_names_this_binary_and_every_event() {
        let plugin = opencode_plugin(Path::new("/opt/my \"monarch\"/monarch"));
        assert!(
            plugin.contains(r#"const MONARCH = "/opt/my \"monarch\"/monarch""#),
            "quoted"
        );
        assert!(plugin.contains(r#"const EVENTS = ["session.created","#));
        assert!(!plugin.contains("__MONARCH_"), "no blanks left");
        assert!(plugin.contains("process.argv.includes(\"--stdio\")"));
    }
}
