//! Exercise the maintained shell selector with real changed Git paths.
#![cfg(unix)]

use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Repository(PathBuf);

impl Repository {
    fn new(paths: &[&str]) -> (Self, String, String) {
        let root = std::env::temp_dir().join(format!(
            "udpstp-check-selection-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let this = Self(root);
        this.git(&["init", "--quiet"]);
        this.git(&["config", "user.name", "Check selection fixture"]);
        this.git(&["config", "user.email", "fixture@localhost"]);
        fs::write(this.0.join("baseline"), "baseline\n").unwrap();
        this.git(&["add", "."]);
        this.git(&["commit", "--quiet", "-m", "baseline"]);
        let base = this.git(&["rev-parse", "HEAD"]);
        for path in paths {
            let path = this.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "changed\n").unwrap();
        }
        this.git(&["add", "."]);
        this.git(&["commit", "--quiet", "-m", "changed"]);
        let head = this.git(&["rev-parse", "HEAD"]);
        (this, base, head)
    }

    fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn docs_only(&self, base: &str, head: &str) -> bool {
        self.plan(base, head).contains("full=false")
    }

    fn plan(&self, base: &str, head: &str) -> String {
        let output = Command::new("bash")
            .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/check-plan.sh"))
            .arg(&self.0)
            .args([base, head])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }
}

impl Drop for Repository {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn independent_documentation_selects_documentation_checks() {
    for path in [
        "README.md",
        "docs/guides/results.md",
        "website/pages/index.md",
    ] {
        let (repo, base, head) = Repository::new(&[path]);
        assert!(repo.docs_only(&base, &head), "{path}");
        assert!(!repo.docs_only("", &head), "missing base: {path}");
        assert!(
            !repo.docs_only("not-a-commit", &head),
            "invalid base: {path}"
        );
        assert!(!repo.docs_only(&head, &head), "empty change: {path}");
    }
    for path in [
        "src/main.rs",
        "tests/fixtures/model.md",
        "scripts/check.sh",
        "xtask/fixtures/README.md",
        "fuzz/README.md",
        "tools/example/README.md",
        "tests/fixtures/model.md",
        "fixtures/model.md",
        "examples/README.md",
        "contrib/package-repository/publish.sh",
        "contrib/container/Release.Containerfile",
        "contrib/homebrew/udpstp.rb",
        "contrib/windows/udpstp-server.ps1",
        "contrib/systemd/udpstp-server.service",
        "contrib/README.md",
        ".github/workflows/ci.yml",
        ".github/workflows/release.yml",
        ".github/workflows/release-plz.yml",
        ".github/workflows/release-qualify.yml",
        ".github/workflows/distribution-new.yml",
        "docs/adr/example.md",
        "docs/conformance/records/example.md",
        "docs/rfc/rfc9946.txt",
        "docs/guides/windows.md",
        "Cargo.lock",
        "unknown-input",
    ] {
        let (repo, base, head) = Repository::new(&[path]);
        assert!(!repo.docs_only(&base, &head), "{path}");
        let (repo, base, head) = Repository::new(&["README.md", path]);
        assert!(!repo.docs_only(&base, &head), "mixed change: {path}");
    }
}

#[test]
fn repository_metadata_keeps_other_inputs_and_fallback_coverage() {
    for path in [
        "renovate.json",
        ".github/ISSUE_TEMPLATE/bug_report.yml",
        ".github/PULL_REQUEST_TEMPLATE.md",
        ".github/workflows/distribution.yml",
        ".github/workflows/distribution-alerts.yml",
    ] {
        let (repo, base, head) = Repository::new(&[path]);
        assert_eq!(
            repo.plan(&base, &head),
            "full=false\nwebsite=false\n",
            "{path}"
        );
        assert_eq!(repo.plan("", &head), "full=true\nwebsite=true\n");
        let (repo, base, head) = Repository::new(&["docs/releasing.md", path]);
        assert_eq!(
            repo.plan(&base, &head),
            "full=false\nwebsite=true\n",
            "{path}"
        );
        let (repo, base, head) = Repository::new(&[path, "src/main.rs"]);
        assert_eq!(
            repo.plan(&base, &head),
            "full=true\nwebsite=true\n",
            "{path}"
        );
    }
}

#[test]
fn renaming_a_release_workflow_to_a_monitor_keeps_full_checks() {
    let (repo, _, base) = Repository::new(&[".github/workflows/release.yml"]);
    repo.git(&[
        "mv",
        ".github/workflows/release.yml",
        ".github/workflows/distribution.yml",
    ]);
    repo.git(&["commit", "--quiet", "-m", "rename workflow"]);
    assert!(!repo.docs_only(&base, "HEAD"));
}

#[test]
fn moving_application_input_to_documentation_keeps_full_checks() {
    let (repo, _, base) = Repository::new(&["src/fixture.md"]);
    fs::create_dir(repo.0.join("docs")).unwrap();
    repo.git(&["mv", "src/fixture.md", "docs/fixture.md"]);
    repo.git(&["commit", "--quiet", "-m", "move fixture"]);
    let head = repo.git(&["rev-parse", "HEAD"]);
    assert!(!repo.docs_only(&base, &head));
}

#[test]
fn check_wrapper_passes_only_the_supplied_comparison_base() {
    for base in [None, Some("captured-main-revision")] {
        let mut command = Command::new("bash");
        command
            .args([
                "-c",
                "timeout() { printf '%s\\n' \"$@\"; }; export -f timeout; bash scripts/check.sh",
            ])
            .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."));
        if let Some(base) = base {
            command.env("CHECK_BASE", base);
        } else {
            command.env_remove("CHECK_BASE");
        }
        let output = command.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!(
                "--kill-after=30\n20m\nsh\nscripts/check-commit.sh\n.\nHEAD\n{}\n",
                base.unwrap_or_default()
            )
        );
    }
}

#[test]
fn shared_actions_reach_the_site() {
    for input in [
        ".github/actions/website-download-cache/action.yml",
        ".github/actions/rust-build-cache/action.yml",
        ".github/actions/cargo-download-cache/action.yml",
    ] {
        let (repo, base, head) = Repository::new(&[input]);
        assert_eq!(repo.plan(&base, &head), "full=true\nwebsite=true\n");
    }
}

#[test]
fn gate_requires_exact_decisions_and_results() {
    let ci = include_str!("../../.github/workflows/ci.yml");
    let gate = ci
        .split_once("  ci:\n")
        .unwrap()
        .1
        .split_once("run: |\n")
        .unwrap()
        .1;
    for (full, site, result, pass) in [
        ("false", "false", "skipped", true),
        ("false", "true", "success", true),
        ("false", "true", "skipped", false),
        ("", "false", "skipped", false),
        ("false", "invalid", "skipped", false),
        ("true", "false", "skipped", false),
    ] {
        let results = format!(
            r#"{{"select":{{"result":"success","outputs":{{"full":"{full}","website":"{site}"}}}},"website":{{"result":"{result}"}},"docs":{{"result":"success"}},"check":{{"result":"skipped"}},"install":{{"result":"skipped"}},"msrv":{{"result":"skipped"}},"audit":{{"result":"skipped"}},"obudpst":{{"result":"skipped"}}}}"#
        );
        let output = Command::new("bash")
            .args(["-ec", gate])
            .env("RESULTS", results)
            .output()
            .unwrap();
        assert_eq!(output.status.success(), pass, "{output:?}");
    }
}

#[test]
fn push_warms_the_same_test_targets_without_execution() {
    for option in ["", "--no-run"] {
        let output = Command::new("bash")
            .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
            .args(["-ec", r#"cargo() { echo "$*"; }; export -f cargo; bash scripts/check-commands.sh tests $OPTION"#])
            .env("OPTION",option)
            .output().unwrap();
        assert!(output.status.success());
        let expected = [
            "test --locked --workspace",
            "test --locked -p udpstp --features fault-injection --test faults",
            "test --locked -p udpstp --example setup_flood",
        ]
        .map(|cmd| format!("{cmd} {option}").trim_end().to_owned());
        assert_eq!(
            String::from_utf8(output.stdout)
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            expected
        );
    }
}
