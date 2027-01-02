//! Cargo credential provider for the Release workflow. Cargo hashes the open
//! tarball just before upload and supplies that checksum in the publish request.
use serde_json::{Value, json};
use std::env::var;
use std::io::{self, BufRead};
use std::process::{Command, Stdio};

fn token(request: &Value) -> Option<String> {
    if request["v"] != 1
        || request["kind"] != "get"
        || request["registry"]["name"] != var("PUBLISH_REGISTRY").ok()?
        || request["registry"]["index-url"] != var("PUBLISH_INDEX").ok()?
    {
        return None;
    }
    // Cargo needs a read response before packaging a public crate.
    if request["operation"] == "read" {
        return Some("anonymous".into());
    }
    if request["operation"] != "publish"
        || request["name"] != "udpstp"
        || request["vers"] != var("GITHUB_REF_NAME").ok()?.strip_prefix('v')?
        || request["cksum"] != var("CRATE").ok()?
    {
        return None;
    }
    let status = Command::new("bash")
        .args(["scripts/release.sh", "verify"])
        .env_remove("PUBLISH_TOKEN")
        .stdout(Stdio::null())
        .status()
        .ok()?;
    status
        .success()
        .then(|| var("PUBLISH_TOKEN").ok())?
        .filter(|s| !s.is_empty())
}

pub fn run() -> Result<(), String> {
    println!(r#"{{"v":[1]}}"#);
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|_| "Cannot read Cargo request")?;
        let request = serde_json::from_str(&line).map_err(|_| "Invalid Cargo request")?;
        let response = match token(&request) {
            Some(token) => {
                json!({"Ok":{"kind":"get","token":token,"cache":"never","operation_independent":false}})
            }
            None => {
                json!({"Err":{"kind":"other","message":"Release does not match the qualified candidate"}})
            }
        };
        println!("{response}");
    }
    Ok(())
}
