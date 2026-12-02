//! Every agent Monarch knows: the definitions bundled into the binary,
//! changed and added to by the user's `[agents.<id>]` tables.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use crate::{AgentDef, AgentId, AgentOverride, CoreError};

/// The bundled definitions, in the order help text lists them.
const BUNDLED: [(&str, &str); 7] = [
    ("claude", include_str!("../agents/claude.toml")),
    ("codex", include_str!("../agents/codex.toml")),
    ("gemini", include_str!("../agents/gemini.toml")),
    ("opencode", include_str!("../agents/opencode.toml")),
    ("cursor", include_str!("../agents/cursor.toml")),
    ("copilot", include_str!("../agents/copilot.toml")),
    ("amp", include_str!("../agents/amp.toml")),
];

/// The agents in effect in this process: the bundled ones until the
/// user's config is read. Icons and names are looked up here.
static CURRENT: OnceLock<RwLock<Arc<AgentRegistry>>> = OnceLock::new();

/// The agents Monarch can launch, resume and show. Pure data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentRegistry {
    defs: Vec<AgentDef>,
    /// The agents installed where the server runs, once it has said;
    /// until then every agent counts as installed.
    installed: Option<BTreeSet<AgentId>>,
}

impl AgentRegistry {
    /// The bundled agents, parsed once.
    #[must_use]
    pub fn builtin() -> &'static Self {
        static BUILTIN: OnceLock<AgentRegistry> = OnceLock::new();
        BUILTIN.get_or_init(Self::bundled)
    }

    /// The agents in effect: the bundled ones, or what
    /// [`set_current`](Self::set_current) last installed.
    #[must_use]
    pub fn current() -> Arc<Self> {
        Arc::clone(&Self::slot().read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Makes `registry` the agents in effect, once the config is read.
    pub fn set_current(registry: Self) {
        *Self::slot().write().unwrap_or_else(PoisonError::into_inner) = Arc::new(registry);
    }

    fn slot() -> &'static RwLock<Arc<Self>> {
        CURRENT.get_or_init(|| RwLock::new(Arc::new(Self::builtin().clone())))
    }

    /// The bundled agents with the user's `[agents.<id>]` tables laid over
    /// them (new ids after the bundled, alphabetically), and what in the
    /// tables was ignored.
    #[must_use]
    pub fn with_overrides(overrides: &BTreeMap<String, AgentOverride>) -> (Self, Vec<String>) {
        let mut defs = Self::builtin().defs.clone();
        let mut warnings = Vec::new();
        for (id, table) in overrides {
            let at = defs.iter().position(|d| d.id.as_str() == id);
            match table.apply(id, at.map(|i| &defs[i])) {
                Ok((def, ignored)) => {
                    warnings.extend(ignored);
                    match at {
                        Some(i) => defs[i] = def,
                        None => defs.push(def),
                    }
                }
                Err(why) => warnings.push(why),
            }
        }
        let registry = Self {
            defs,
            installed: None,
        };
        (registry, warnings)
    }

    fn bundled() -> Self {
        let defs = BUNDLED
            .iter()
            .map(|(_, text)| {
                AgentDef::parse(text).expect("invariant: bundled agents parse (a test checks)")
            })
            .collect();
        Self {
            defs,
            installed: None,
        }
    }

    /// Every definition, in help order.
    #[must_use]
    pub fn defs(&self) -> &[AgentDef] {
        &self.defs
    }

    /// The agents pickers offer: every one not turned off and installed.
    pub fn launchable(&self) -> impl Iterator<Item = &AgentDef> {
        let installed = |d: &AgentDef| self.installed.as_ref().is_none_or(|i| i.contains(&d.id));
        self.defs.iter().filter(move |d| d.enabled && installed(d))
    }

    /// The same agents, of which only `ids` are installed.
    #[must_use]
    pub fn with_installed(mut self, ids: impl IntoIterator<Item = AgentId>) -> Self {
        self.installed = Some(ids.into_iter().collect());
        self
    }

    /// The agents installed where the server runs, once it has said.
    #[must_use]
    pub fn installed(&self) -> Option<&BTreeSet<AgentId>> {
        self.installed.as_ref()
    }

    /// The agents whose command can be run with `path` as `PATH`.
    #[must_use]
    pub fn installed_in(&self, path: &[PathBuf]) -> Vec<AgentId> {
        self.defs
            .iter()
            .filter(|d| d.launch.installed_in(path))
            .map(|d| d.id.clone())
            .collect()
    }

    /// Every id, in help order.
    pub fn ids(&self) -> impl Iterator<Item = &AgentId> {
        self.defs.iter().map(|d| &d.id)
    }

    /// The definition of `id`, if known.
    #[must_use]
    pub fn get(&self, id: &AgentId) -> Option<&AgentDef> {
        self.defs.iter().find(|d| d.id == *id)
    }

    /// The agent named `name`, in any case.
    ///
    /// # Errors
    /// [`CoreError::UnknownAgent`] naming the choices.
    pub fn find(&self, name: &str) -> Result<&AgentDef, CoreError> {
        self.defs
            .iter()
            .find(|d| d.id.as_str().eq_ignore_ascii_case(name))
            .ok_or_else(|| CoreError::UnknownAgent {
                name: name.to_owned(),
                choices: self.choices(),
            })
    }

    /// The agent whose built-in program is `program`, if any.
    #[must_use]
    pub fn for_program(&self, program: &str) -> Option<&AgentDef> {
        self.defs
            .iter()
            .find(|d| d.launch.program_name() == program)
    }

    /// The program `id` runs out of the box, as a process list names it;
    /// the id itself for an agent the registry doesn't know.
    #[must_use]
    pub fn program<'a>(&'a self, id: &'a AgentId) -> &'a str {
        self.get(id)
            .map_or(id.as_str(), |def| def.launch.program_name())
    }

    /// Which agent each built-in program is.
    #[must_use]
    pub fn programs(&self) -> BTreeMap<String, AgentId> {
        self.defs
            .iter()
            .map(|d| (d.launch.program_name().to_owned(), d.id.clone()))
            .collect()
    }

    /// Every id, comma-separated, for help and errors.
    #[must_use]
    pub fn choices(&self) -> String {
        let ids: Vec<&str> = self.ids().map(AgentId::as_str).collect();
        ids.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_agent_parses_under_its_file_name() {
        for (file, text) in BUNDLED {
            let def = AgentDef::parse(text).unwrap_or_else(|e| panic!("{file}: {e}"));
            assert_eq!(def.id.as_str(), file);
            assert!(!def.icon.is_ascii(), "{file}: never confused with text");
            assert!(!def.launch.command.is_empty(), "{file}: runs something");
        }
    }

    #[test]
    fn ids_and_icons_are_unique() {
        let defs = AgentRegistry::builtin().defs();
        for (i, a) in defs.iter().enumerate() {
            for b in &defs[i + 1..] {
                assert_ne!(a.id, b.id);
                assert_ne!(a.icon, b.icon, "{} and {}", a.id, b.id);
            }
        }
    }

    #[test]
    fn agents_are_found_by_name_and_program() {
        let registry = AgentRegistry::builtin();
        assert_eq!(
            registry.choices(),
            "claude, codex, gemini, opencode, cursor, copilot, amp"
        );
        assert_eq!(registry.find("CODEX").expect("known").name, "Codex");
        assert_eq!(registry.programs()["claude"], AgentId::new("claude"));
        assert_eq!(registry.program(&AgentId::new("codex")), "codex");
        assert_eq!(registry.program(&AgentId::new("aider")), "aider", "its id");
        let codex = registry.for_program("codex").expect("codex runs codex");
        assert_eq!(codex.id, AgentId::new("codex"));
        assert!(registry.for_program("zsh").is_none());
        let err = registry.find("nope").expect_err("unknown");
        assert!(err.to_string().contains("\"nope\""), "{err}");
    }

    #[test]
    fn the_builtins_launch_and_resume_as_before() {
        let registry = AgentRegistry::builtin();
        let claude = &registry.find("claude").expect("known").launch;
        assert_eq!(
            claude.launch_argv(Some("abc")),
            ["claude", "--session-id", "abc"]
        );
        assert_eq!(claude.quick_answer('n'), Some("\x1b"));
        let codex = &registry.find("codex").expect("known").launch;
        assert_eq!(
            codex.resume_argv(None).expect("resumable"),
            ["codex", "resume"]
        );
        assert_eq!(codex.quick_answer('y'), Some("y"));
    }

    #[test]
    fn user_tables_change_add_and_turn_off_agents() {
        let tables: BTreeMap<String, AgentOverride> = toml::from_str(
            "[gemini]\nenabled = false\n[aider]\ncommand = \"aider\"\nicon = \"◇\"\n\
             [claude]\ncommand = \"my-claude\"\n[nope]\nname = \"Nope\"\n",
        )
        .expect("tables");
        let (registry, warnings) = AgentRegistry::with_overrides(&tables);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("agents.nope"), "{warnings:?}");
        assert_eq!(
            registry.ids().last(),
            Some(&AgentId::new("aider")),
            "added last"
        );
        assert_eq!(registry.find("aider").expect("added").icon, '◇');
        assert!(registry.find("gemini").is_ok(), "still recognised");
        let offered: Vec<&str> = registry.launchable().map(|d| d.id.as_str()).collect();
        assert!(!offered.contains(&"gemini"), "{offered:?}");
        assert!(offered.contains(&"aider"), "{offered:?}");
        assert_eq!(registry.programs()["my-claude"], AgentId::new("claude"));
        let (plain, none) = AgentRegistry::with_overrides(&BTreeMap::new());
        assert_eq!((&plain, none.len()), (AgentRegistry::builtin(), 0));
    }

    #[test]
    fn only_installed_agents_are_offered_once_known() {
        let all = AgentRegistry::builtin().clone();
        assert_eq!(all.launchable().count(), all.defs().len(), "until told");
        let two = all.with_installed([AgentId::new("claude"), AgentId::new("amp")]);
        let offered: Vec<&str> = two.launchable().map(|d| d.id.as_str()).collect();
        assert_eq!(offered, ["claude", "amp"]);
        assert!(two.find("codex").is_ok(), "still known");
        assert_eq!(two.installed().map(BTreeSet::len), Some(2));
        assert!(AgentRegistry::builtin().installed_in(&[]).is_empty());
    }

    #[test]
    fn each_agent_is_handed_its_prompt_its_own_way() {
        let registry = AgentRegistry::builtin();
        let prompt = |id: &str| registry.find(id).expect("known").launch.prompt_argv("hi");
        assert_eq!(prompt("claude"), ["hi"]);
        assert_eq!(prompt("gemini"), ["-i", "hi"]);
        assert_eq!(
            prompt("opencode"),
            ["--prompt", "hi"],
            "not its project path"
        );
        assert_eq!(prompt("copilot"), ["-i", "hi"]);
        assert_eq!(prompt("cursor"), ["hi"]);
        assert!(prompt("amp").is_empty(), "amp takes none");
        let cursor = registry
            .for_program("cursor-agent")
            .expect("cursor's binary");
        assert_eq!(cursor.id, AgentId::new("cursor"));
    }
}
