//! `monarch doctor`: checks the config, the agents' hooks, git, the
//! terminal and running sessions, and says how to fix what isn't right.

mod doctor_env;
mod doctor_report;
mod finding;
mod install_checks;
mod section;
mod status;
mod system_checks;

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use monarch_core::LoadedConfig;

use crate::paint::Painter;

pub(crate) use doctor_env::DoctorEnv;
pub(crate) use doctor_report::DoctorReport;
pub(crate) use finding::Finding;
pub(crate) use section::Section;
pub(crate) use status::Status;

/// Every finding, in report order, each in its section.
pub(crate) fn findings(
    env: &DoctorEnv,
    config: Result<&LoadedConfig, String>,
    exe: &Path,
) -> Vec<Finding> {
    let monarch = vec![
        system_checks::binary(env, exe),
        install_checks::config(config),
    ];
    let mut agents = install_checks::hooks(env);
    agents.extend(install_checks::skills(env));
    agents.push(system_checks::agents(env));
    let mut environment = vec![system_checks::git(env)];
    environment.extend(system_checks::terminal(env));
    environment.extend(system_checks::colour(env));
    let sessions = vec![system_checks::sessions(env)];
    [
        (Section::Monarch, monarch),
        (Section::Agents, agents),
        (Section::Environment, environment),
        (Section::Sessions, sessions),
    ]
    .into_iter()
    .flat_map(|(section, found)| found.into_iter().map(move |f| f.within(section)))
    .collect()
}

/// Prints the report; fails when anything is broken.
/// `quiet` leaves out the header and everything that's fine.
pub(crate) fn run(
    findings: &[Finding],
    painter: &Painter,
    quiet: bool,
    out: &mut dyn Write,
) -> anyhow::Result<ExitCode> {
    if quiet {
        let shown: Vec<Finding> = findings
            .iter()
            .filter(|f| f.status >= Status::Warn)
            .cloned()
            .collect();
        DoctorReport::new(painter, &shown).write_quiet(findings, out)?;
    } else {
        DoctorReport::new(painter, findings).write(findings, out)?;
    }
    let failed = findings.iter().any(|f| f.status == Status::Fail);
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fails_only_on_problems() {
        let painter = Painter::plain();
        let mut out = Vec::new();
        let broken = [Finding::new(Status::Fail, "git", "not found")];
        assert_eq!(
            run(&broken, &painter, false, &mut out).expect("writes"),
            ExitCode::FAILURE
        );
        let warned = [Finding::new(Status::Warn, "colour", "256")];
        assert_eq!(
            run(&warned, &painter, true, &mut out).expect("writes"),
            ExitCode::SUCCESS
        );
    }
}
