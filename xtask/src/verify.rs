//! `cargo xtask verify --tier N`: runs a tier of the verification ladder and
//! every tier below it, then writes `target/verify/report.json`.
//!
//! Every step runs, also after a failure, so that one report shows all
//! failures. The report is written on every run that gets past the argument
//! check.

mod report;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use crate::load::{self, LoadError, LoadPolicy};
use crate::os;
use crate::repo::{self, Repo, RepoError};
use crate::{doctests, rules};

use report::Outcome;

/// An error that stops `verify` before its steps run.
#[derive(Debug, thiserror::Error)]
pub enum VerifyError {
    /// The arguments are wrong.
    #[error("usage: cargo xtask verify --tier <N>")]
    Usage,
    /// The tier is higher than this xtask can run.
    #[error("tier {tier} does not exist yet: this xtask runs tiers 0 to {max}")]
    UnknownTier {
        /// The tier that was asked for.
        tier: u8,
        /// The highest tier that exists.
        max: u8,
    },
    /// The checkout cannot be found.
    #[error(transparent)]
    Repo(#[from] RepoError),
    /// The load policy or the build slot failed.
    #[error(transparent)]
    Load(#[from] LoadError),
    /// The report cannot be written.
    #[error("cannot write {path}: {source}")]
    WriteReport {
        /// Path of the report.
        path: PathBuf,
        /// The error of the operating system.
        source: std::io::Error,
    },
}

/// Runs `verify` with the given arguments.
pub fn run(args: &[&str]) -> Result<ExitCode, VerifyError> {
    let tier = parse_tier(args)?;
    let steps = plan(tier)?;
    let started = Instant::now();
    let root = Repo::discover().map(|r| r.root);
    let outcome = run_steps(&steps);
    let policy = LoadPolicy::from_env().ok();
    let path = report_path(root.as_deref().ok());
    let report = match &outcome {
        Ok(outcomes) => report::build(tier, outcomes, &TIER_BUDGET_SECONDS, policy.as_ref(), None),
        Err(e) => {
            let setup = Outcome {
                name: "setup",
                tier: 0,
                builds: false,
                ok: false,
                seconds: started.elapsed().as_secs_f64(),
            };
            let error = e.to_string();
            report::build(
                tier,
                &[setup],
                &TIER_BUDGET_SECONDS,
                policy.as_ref(),
                Some(&error),
            )
        }
    };
    report::write(&path, &report).map_err(|source| VerifyError::WriteReport {
        path: path.clone(),
        source,
    })?;
    print!("{}", report::summary(&report));
    println!("report: {}", path.display());
    outcome?;
    Ok(if report["result"] == "pass" {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Highest tier that this version of xtask can run.
const MAX_TIER: u8 = 2;

/// Time budget of each tier in seconds, from the verification ladder. The
/// length follows `MAX_TIER`, so every tier that `plan` accepts has a budget.
const TIER_BUDGET_SECONDS: [f64; MAX_TIER as usize + 1] = [60.0, 120.0, 300.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Cargo(&'static [&'static str]),
    Rules,
    /// `cargo check` of every target of each package and hardware feature
    /// set that only the guest builds, from [`os::guest_feature_sets`].
    GuestTargets,
    /// `cargo clippy` of every target of each package and hardware feature
    /// set of [`HOST_FEATURE_SETS`] that builds on this host.
    HostTargets,
    /// `cargo test --doc` for the libraries that [`doctests::packages`]
    /// selects.
    Doctest,
}

/// A package and a hardware feature set whose own targets (tests, examples)
/// no other step compiles.
struct HostSet {
    package: &'static str,
    features: &'static str,
    /// The feature brings code that builds only on Linux.
    linux_only: bool,
}

/// The sets of the `host-targets` step. A build of the frontend with
/// `kms` or `window` compiles these libraries with the feature, but not
/// their own tests and examples. Without the `build-from-source` feature,
/// `sdl3-sys` only names the library to link, so a check needs no SDL3 on
/// the host. The evdev code is behind `target_os = "linux"`.
const HOST_FEATURE_SETS: &[HostSet] = &[
    HostSet {
        package: "neptron-input",
        features: "sdl3",
        linux_only: false,
    },
    HostSet {
        package: "neptron-audio",
        features: "sdl3",
        linux_only: false,
    },
    HostSet {
        package: "neptron-window",
        features: "sdl3",
        linux_only: false,
    },
    HostSet {
        package: "neptron-input",
        features: "sdl3,evdev",
        linux_only: true,
    },
];

#[derive(Debug, Clone, Copy)]
struct Step {
    name: &'static str,
    tier: u8,
    action: Action,
    /// The step compiles code, so its time counts as build time.
    builds: bool,
    /// The step runs only on a Linux host: the hardware features build
    /// only there.
    linux_only: bool,
}

/// The steps of every tier. The headless feature set is the default one, so
/// no cargo step passes `--features` or `--all-features`. Only the
/// `guest-targets` step (on a Linux host) and the `host-targets` step turn
/// on hardware features, each in a cargo run of its own.
const STEPS: &[Step] = &[
    Step {
        name: "fmt",
        tier: 0,
        action: Action::Cargo(&["fmt", "--all", "--check"]),
        builds: false,
        linux_only: false,
    },
    Step {
        name: "rules",
        tier: 0,
        action: Action::Rules,
        builds: false,
        linux_only: false,
    },
    Step {
        name: "deny",
        tier: 0,
        action: Action::Cargo(&["deny", "check", "licenses", "bans", "sources"]),
        builds: false,
        linux_only: false,
    },
    Step {
        name: "clippy",
        tier: 0,
        action: Action::Cargo(&[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]),
        builds: true,
        linux_only: false,
    },
    Step {
        name: "guest-targets",
        tier: 0,
        action: Action::GuestTargets,
        builds: true,
        linux_only: true,
    },
    Step {
        name: "host-targets",
        tier: 0,
        action: Action::HostTargets,
        builds: true,
        linux_only: false,
    },
    Step {
        name: "build-tests",
        tier: 1,
        action: Action::Cargo(&["nextest", "run", "--workspace", "--no-run"]),
        builds: true,
        linux_only: false,
    },
    Step {
        name: "test",
        tier: 1,
        // A stub crate has no tests yet; that is not a failure.
        action: Action::Cargo(&["nextest", "run", "--workspace", "--no-tests=warn"]),
        builds: false,
        linux_only: false,
    },
    Step {
        name: "doctest",
        tier: 1,
        action: Action::Doctest,
        builds: true,
        linux_only: false,
    },
    Step {
        name: "app",
        tier: 2,
        // The frontend on the fakes: the end-to-end runs and the UI
        // crawler. They are the ignored tests of the app, so tier 1 skips
        // them; the test binary is built in tier 1.
        action: Action::Cargo(&["nextest", "run", "-p", "neptron", "--run-ignored", "only"]),
        builds: false,
        linux_only: false,
    },
];

fn parse_tier(args: &[&str]) -> Result<u8, VerifyError> {
    match args {
        ["--tier", n] => n.parse().map_err(|_| VerifyError::Usage),
        _ => Err(VerifyError::Usage),
    }
}

fn plan(tier: u8) -> Result<Vec<Step>, VerifyError> {
    plan_for(tier, cfg!(target_os = "linux"))
}

fn plan_for(tier: u8, linux: bool) -> Result<Vec<Step>, VerifyError> {
    if tier > MAX_TIER {
        return Err(VerifyError::UnknownTier {
            tier,
            max: MAX_TIER,
        });
    }
    Ok(STEPS
        .iter()
        .filter(|s| s.tier <= tier && (linux || !s.linux_only))
        .copied()
        .collect())
}

/// The `cargo` arguments of the `guest-targets` step: one `cargo check` of
/// every target for each set of [`os::guest_feature_sets`]. The guest
/// builds deny warnings; `build.warnings` denies them here too, and it
/// changes no build flag, so the step shares the compiled dependencies of
/// the other steps.
fn guest_target_commands() -> Vec<Vec<String>> {
    os::guest_feature_sets()
        .into_iter()
        .map(|(package, features)| {
            [
                "check",
                "--package",
                package,
                "--features",
                features,
                "--all-targets",
                "--config",
                "build.warnings=\"deny\"",
            ]
            .map(str::to_owned)
            .to_vec()
        })
        .collect()
}

/// The `cargo` arguments of the `host-targets` step: one `cargo clippy` of
/// every target, warnings denied as in the `clippy` step, for each set of
/// [`HOST_FEATURE_SETS`] that builds on this host.
fn host_target_commands(linux: bool) -> Vec<Vec<String>> {
    HOST_FEATURE_SETS
        .iter()
        .filter(|set| linux || !set.linux_only)
        .map(|set| {
            [
                "clippy",
                "--package",
                set.package,
                "--features",
                set.features,
                "--all-targets",
                "--config",
                "build.warnings=\"deny\"",
                "--",
                "-D",
                "warnings",
            ]
            .map(str::to_owned)
            .to_vec()
        })
        .collect()
}

/// Runs every step under one build slot. Only a failure to find the checkout
/// or to get a slot stops the run; a failed step does not.
fn run_steps(steps: &[Step]) -> Result<Vec<Outcome>, VerifyError> {
    let repo = Repo::discover()?;
    let policy = LoadPolicy::from_env()?;
    let slot = policy.acquire(&load::lock_dir(&repo.git_common_dir))?;
    if let Some(slot) = &slot {
        eprintln!("xtask: holding build slot {}", slot.slot);
    }
    Ok(steps
        .iter()
        .map(|step| run_step(step, &repo, &policy))
        .collect())
}

fn run_step(step: &Step, repo: &Repo, policy: &LoadPolicy) -> Outcome {
    eprintln!("xtask: verify step {} (tier {})", step.name, step.tier);
    let start = Instant::now();
    let ok = match step.action {
        Action::Cargo(args) => match repo::status(policy.cargo(args).current_dir(&repo.root)) {
            Ok(status) => status.success(),
            Err(e) => {
                eprintln!("xtask: step {}: {e}", step.name);
                false
            }
        },
        Action::GuestTargets => all_pass(step, repo, policy, &guest_target_commands()),
        Action::HostTargets => all_pass(
            step,
            repo,
            policy,
            &host_target_commands(cfg!(target_os = "linux")),
        ),
        Action::Doctest => doctest(step, repo, policy),
        Action::Rules => match rules::run(repo, policy) {
            Ok(violations) => violations == 0,
            Err(e) => {
                eprintln!("xtask: step {}: {e}", step.name);
                false
            }
        },
    };
    Outcome {
        name: step.name,
        tier: step.tier,
        builds: step.builds,
        ok,
        seconds: start.elapsed().as_secs_f64(),
    }
}

/// Runs `cargo test --doc` for the libraries that can hold a doctest. With
/// none, the step passes and runs no cargo command.
fn doctest(step: &Step, repo: &Repo, policy: &LoadPolicy) -> bool {
    match doctests::packages(&repo.root, policy) {
        Ok(packages) if packages.is_empty() => {
            eprintln!("xtask: step {}: no library holds a doctest", step.name);
            true
        }
        Ok(packages) => {
            eprintln!("xtask: step {}: {}", step.name, packages.join(" "));
            all_pass(step, repo, policy, &[doctest_args(&packages)])
        }
        Err(e) => {
            eprintln!("xtask: step {}: {e}", step.name);
            false
        }
    }
}

/// The cargo arguments of the doctest step for `packages`.
fn doctest_args(packages: &[String]) -> Vec<String> {
    let mut args = vec!["test".to_owned(), "--doc".to_owned()];
    for p in packages {
        args.extend(["-p".to_owned(), p.clone()]);
    }
    args
}

/// Runs each cargo command until one fails, and returns true when all pass.
fn all_pass(step: &Step, repo: &Repo, policy: &LoadPolicy, commands: &[Vec<String>]) -> bool {
    commands.iter().all(|args| {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match repo::status(policy.cargo(&args).current_dir(&repo.root)) {
            Ok(status) => status.success(),
            Err(e) => {
                eprintln!("xtask: step {}: {e}", step.name);
                false
            }
        }
    })
}

fn report_path(root: Option<&Path>) -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.unwrap_or(Path::new(".")).join("target"));
    target.join("verify").join("report.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(steps: &[Step]) -> Vec<&str> {
        steps.iter().map(|s| s.name).collect()
    }

    #[test]
    fn tier_zero_is_static_checks_only() {
        assert_eq!(
            names(&plan_for(0, false).unwrap()),
            ["fmt", "rules", "deny", "clippy", "host-targets"]
        );
    }

    #[test]
    fn tier_zero_on_linux_checks_the_guest_targets() {
        assert_eq!(
            names(&plan_for(0, true).unwrap()),
            [
                "fmt",
                "rules",
                "deny",
                "clippy",
                "guest-targets",
                "host-targets"
            ]
        );
        assert!(names(&plan_for(2, true).unwrap()).contains(&"guest-targets"));
        assert!(!names(&plan_for(2, false).unwrap()).contains(&"guest-targets"));
    }

    #[test]
    fn the_guest_targets_are_every_feature_set_of_the_guest_builds() {
        let lines: Vec<String> = guest_target_commands()
            .iter()
            .map(|args| args.join(" "))
            .collect();
        let check = |package: &str, features: &str| {
            format!(
                "check --package {package} --features {features} --all-targets \
                 --config build.warnings=\"deny\""
            )
        };
        assert_eq!(
            lines,
            [
                check("neptron-kms", "kms"),
                check("neptron-gfx", "gles"),
                check("neptronctl", "kms"),
                check("neptron", "kms"),
                check("neptron", "kms,control"),
            ]
        );
    }

    #[test]
    fn the_host_targets_lint_the_hardware_features_with_their_tests() {
        let lines = |linux| -> Vec<String> {
            host_target_commands(linux)
                .iter()
                .map(|args| args.join(" "))
                .collect()
        };
        let clippy = |package: &str, features: &str| {
            format!(
                "clippy --package {package} --features {features} --all-targets \
                 --config build.warnings=\"deny\" -- -D warnings"
            )
        };
        let every_host = [
            clippy("neptron-input", "sdl3"),
            clippy("neptron-audio", "sdl3"),
            clippy("neptron-window", "sdl3"),
        ];
        assert_eq!(lines(false), every_host);
        let mut linux = every_host.to_vec();
        linux.push(clippy("neptron-input", "sdl3,evdev"));
        assert_eq!(lines(true), linux);
    }

    #[test]
    fn tier_one_includes_tier_zero() {
        let steps = plan(1).unwrap();
        assert_eq!(&names(&steps)[..4], ["fmt", "rules", "deny", "clippy"]);
        assert!(names(&steps).contains(&"host-targets"));
        assert_eq!(
            names(&plan_for(1, false).unwrap())[4..6],
            ["host-targets", "build-tests"]
        );
        assert!(names(&steps).contains(&"test"));
    }

    #[test]
    fn tier_two_runs_the_app_on_the_fakes_after_tier_one() {
        let steps = plan(2).unwrap();
        assert_eq!(names(&steps).last(), Some(&"app"));
        assert!(names(&steps).contains(&"test"));
        let app = steps.iter().find(|s| s.name == "app").unwrap();
        let Action::Cargo(args) = app.action else {
            panic!("app is a cargo step");
        };
        assert_eq!(args[..2], ["nextest", "run"]);
        assert!(args.contains(&"neptron") && args.contains(&"only"));
    }

    #[test]
    fn missing_tiers_are_an_error() {
        assert!(matches!(
            plan(3),
            Err(VerifyError::UnknownTier { tier: 3, max: 2 })
        ));
    }

    #[test]
    fn every_step_has_a_budget() {
        for s in STEPS {
            assert!(
                usize::from(s.tier) < TIER_BUDGET_SECONDS.len(),
                "{}",
                s.name
            );
        }
    }

    #[test]
    fn tests_run_through_nextest() {
        let test = STEPS.iter().find(|s| s.name == "test").unwrap();
        let Action::Cargo(args) = test.action else {
            panic!("test is a cargo step");
        };
        assert_eq!(args[..2], ["nextest", "run"]);
    }

    #[test]
    fn no_step_turns_on_hardware_features() {
        for s in STEPS {
            if let Action::Cargo(args) = s.action {
                assert!(
                    !args.iter().any(|a| a.contains("features")),
                    "{} changes the feature set",
                    s.name
                );
            }
        }
    }

    #[test]
    fn the_doctest_step_names_each_selected_package() {
        let packages = ["neptron-safety".to_owned(), "neptron-settings".to_owned()];
        assert_eq!(
            doctest_args(&packages),
            [
                "test",
                "--doc",
                "-p",
                "neptron-safety",
                "-p",
                "neptron-settings"
            ]
        );
        let step = STEPS.iter().find(|s| s.name == "doctest").unwrap();
        assert_eq!(step.action, Action::Doctest);
    }

    #[test]
    fn tier_argument_is_required() {
        assert_eq!(parse_tier(&["--tier", "1"]).unwrap(), 1);
        assert!(parse_tier(&[]).is_err());
        assert!(parse_tier(&["--tier", "x"]).is_err());
    }

    #[test]
    fn a_failed_cargo_step_does_not_stop_the_run() {
        let repo = Repo::discover().unwrap();
        let policy = LoadPolicy::resolve(false, None, None).unwrap();
        let step = Step {
            name: "missing",
            tier: 0,
            action: Action::Cargo(&["no-such-subcommand-xyz"]),
            builds: false,
            linux_only: false,
        };
        let outcome = run_step(&step, &repo, &policy);
        assert!(!outcome.ok);
    }
}
