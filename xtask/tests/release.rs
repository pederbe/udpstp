#![forbid(unsafe_code)]
#![cfg(target_os = "linux")]

use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

const RELEASE: &str = include_str!("../../.github/workflows/release.yml");
const WEEKLY: &str = include_str!("../../.github/workflows/release-plz.yml");
const CHECKS: &str = include_str!("../../.github/workflows/release-qualify.yml");

fn jobs(workflow: &str) -> Value {
    serde_saphyr::from_str::<Value>(workflow).unwrap()["jobs"].take()
}

#[test]
fn publication_waits_for_every_target_and_the_qualified_draft() {
    let release = jobs(RELEASE);
    let checks = jobs(CHECKS);
    let targets = |job: &Value| {
        job["strategy"]["matrix"]["include"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["target"].as_str().unwrap().to_owned())
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(
        targets(&release["build"]),
        [
            "aarch64-apple-darwin",
            "aarch64-unknown-linux-gnu",
            "aarch64-unknown-linux-musl",
            "armv7-unknown-linux-musleabihf",
            "x86_64-pc-windows-msvc",
            "x86_64-unknown-linux-gnu",
            "x86_64-unknown-linux-musl",
        ]
        .map(String::from)
        .into()
    );
    assert_eq!(targets(&release["build"]), targets(&checks["archives"]));
    assert!(RELEASE.contains("if: ${{ !matrix.cross }}"));
    assert!(CHECKS.contains("emulator: qemu-arm"));
    assert!(CHECKS.contains(r#"if [[ "$PACKAGE_ARCH" == amd64 ]]"#));
    assert_eq!(
        release["candidate"]["if"],
        "${{ !contains(github.ref_name, '-') }}"
    );
    assert_eq!(
        release["qualify"]["uses"],
        "./.github/workflows/release-qualify.yml"
    );
    assert_eq!(
        release["qualify"]["with"]["sums"],
        "${{ needs.candidate.outputs.sums }}"
    );
    // Implicit success() must propagate both failure and skipped prerequisites.
    for (name, needs) in [
        ("build", json!("preflight")),
        ("arch", json!("build")),
        ("candidate", json!(["build", "arch"])),
        ("stage", json!(["preflight", "candidate"])),
        ("qualify", json!(["candidate", "stage"])),
        ("crate", json!(["candidate", "stage", "qualify"])),
        ("publish", json!(["candidate", "stage", "qualify", "crate"])),
    ] {
        let job = &release[name];
        assert_eq!(job["needs"], needs, "{name}");
        assert_ne!(job["continue-on-error"], true);
        if name != "candidate" {
            assert!(job["if"].is_null(), "{name}");
        }
    }
}

#[test]
fn only_the_crate_job_can_authenticate_for_publication() {
    let release = jobs(RELEASE);
    for (job, definition) in release.as_object().unwrap() {
        assert_eq!(definition["environment"] == "crates-io", job == "crate");
        assert_eq!(
            definition["permissions"]["id-token"] == "write",
            matches!(job.as_str(), "crate" | "candidate")
        );
    }
    assert_eq!(release["candidate"]["permissions"]["attestations"], "write");
    assert!(!WEEKLY.contains("id-token: write"));
    assert!(!RELEASE.contains("CARGO_REGISTRY_TOKEN"));
    assert!(!RELEASE.contains("--clobber"));
    let config: toml::Value = toml::from_str(include_str!("../../release-plz.toml")).unwrap();
    let workspace = &config["workspace"];
    assert_eq!(workspace["publish"].as_bool(), Some(false));
    assert!(workspace.get("git_only").is_none());
    assert_eq!(workspace["release_always"].as_bool(), Some(false));
    let steps = release["crate"]["steps"].as_array().unwrap();
    let publish = steps.last().unwrap();
    assert!(
        publish["run"]
            .as_str()
            .unwrap()
            .starts_with("cargo publish --locked --registry crates-io -p udpstp")
    );
    assert_eq!(
        publish["env"]["CARGO_REGISTRY_CREDENTIAL_PROVIDER"],
        "${{ github.workspace }}/target/debug/xtask"
    );
    assert_eq!(
        publish["env"]["PUBLISH_TOKEN"],
        "${{ steps.auth.outputs.token }}"
    );
}

#[test]
fn cargo_read_is_anonymous_and_invalid_requests_never_get_a_credential() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("--cargo-plugin")
        .env_clear()
        .env("PUBLISH_TOKEN", "test-only")
        .env("PUBLISH_REGISTRY", "crates-io")
        .env(
            "PUBLISH_INDEX",
            "https://github.com/rust-lang/crates.io-index",
        )
        .env("GITHUB_REF_NAME", "v1.2.3")
        .env("CRATE", "a".repeat(64))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let request = json!({"v":1,"kind":"get","operation":"publish","registry":{"name":"crates-io",
        "index-url":"https://github.com/rust-lang/crates.io-index"},"name":"udpstp","vers":"1.2.3","cksum":"a".repeat(64)});
    let cases = [
        ("/operation", json!("read")),
        ("/operation", json!("yank")),
        ("/v", json!(2)),
        ("/kind", json!("login")),
        ("/registry/name", json!("other")),
        ("/registry/index-url", json!("https://example.invalid")),
        ("/name", json!("other")),
        ("/vers", json!("1.2.4")),
        ("/cksum", json!("b".repeat(64))),
    ];
    for (path, value) in &cases {
        let mut bad = request.clone();
        *bad.pointer_mut(path).unwrap() = value.clone();
        writeln!(input, "{bad}").unwrap();
    }
    drop(input);
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    let replies: Vec<Value> = serde_json::Deserializer::from_slice(&result.stdout)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(replies.len(), cases.len() + 1);
    assert_eq!(replies[0], json!({"v":[1]}));
    assert_eq!(
        replies[1],
        json!({"Ok":{"kind":"get","token":"anonymous","cache":"never","operation_independent":false}})
    );
    for error in &replies[2..] {
        assert_eq!(error["Err"]["kind"], "other");
    }
}

#[test]
fn arch_packaging_changes_are_visible_to_release_plz() {
    let files = Command::new("cargo")
        .args([
            "package",
            "--list",
            "--locked",
            "--offline",
            "--allow-dirty",
            "-p",
            "udpstp",
        ])
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
        .output()
        .unwrap();
    assert!(files.status.success(), "{files:?}");
    let paths = String::from_utf8(files.stdout).unwrap();
    for file in [
        "contrib/aur/udpstp-bin/PKGBUILD",
        "contrib/aur/udpstp-bin/.SRCINFO",
        "contrib/homebrew/render-formula.sh",
        "install/install.sh",
        "scripts/release-notices.sh",
    ] {
        assert!(paths.lines().any(|entry| entry == file), "{file}");
    }
    for excluded in [
        "contrib/winget/",
        "contrib/package-repository/",
        "scripts/release.sh",
    ] {
        assert!(!paths.contains(excluded), "{excluded}");
    }
}
