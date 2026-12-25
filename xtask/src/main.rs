//! Developer commands: `gate`, `cert new`, `trust add`, `release`, `manifest`. Run as `cargo xtask <command>`.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use sha2::{Digest, Sha256};

mod release;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["gate"] => gate(),
        ["cert", "new", "--out", dir] => cert_new(Path::new(dir)),
        ["trust", "add", pem] => trust_add(Path::new(pem)),
        ["release", version, rest @ ..] => release::release(version, rest),
        ["sign-file", path] => release::sign_file(Path::new(path)),
        ["manifest", installer, version, rest @ ..] => manifest(Path::new(installer), version, rest),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("xtask: {message}");
            ExitCode::FAILURE
        }
    }
}

pub(crate) const USAGE: &str = "usage:
  cargo xtask gate
  cargo xtask cert new --out <folder outside the repository>
  cargo xtask trust add <certificate.pem>
  cargo xtask release <version> --key <key.pfx> [--from <commit>] [--pass-file <file>] [--bridge] [--local]
  cargo xtask manifest <installer.exe> <version> [--bridge]";

/// Crates that build only for Windows; the gate lints them for the Windows target.
const WINDOWS_CRATES: &[&str] =
    &["dh-win-system", "dh-win-uia", "dh-win-overlay", "dh-win-speech", "dh-app", "dh-update-task", "dh-testapp"];

pub(crate) fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().map(Path::to_path_buf).unwrap_or_default()
}

pub(crate) fn run(program: &str, args: &[&str]) -> Result<(), String> {
    run_with(program, args, &[])
}

fn run_with(program: &str, args: &[&str], env: &[(&str, &str)]) -> Result<(), String> {
    run_in(&root(), program, args, env)
}

pub(crate) fn run_in(dir: &Path, program: &str, args: &[&str], env: &[(&str, &str)]) -> Result<(), String> {
    println!("xtask: {program} {}", args.join(" "));
    let status = Command::new(program)
        .args(args)
        .envs(env.iter().copied())
        .current_dir(dir)
        .status()
        .map_err(|e| format!("cannot start {program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{program} {}` failed", args.join(" ")))
    }
}

pub(crate) fn has_tool(program: &str, probe: &[&str]) -> bool {
    Command::new(program).args(probe).output().is_ok_and(|o| o.status.success())
}

fn present(krate: &str) -> bool {
    root().join("crates").join(krate).join("Cargo.toml").exists()
}

fn gate() -> Result<(), String> {
    run("cargo", &["fmt", "--all", "--check"])?;
    run("cargo", &["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"])?;
    run("cargo", &["test", "--workspace", "--quiet"])?;
    // Tauri embeds the panel when dh-app compiles, so the panel is built first.
    if present("dh-panel") {
        build_panel()?;
    } else {
        println!("gate: no panel crate in the workspace, wasm build not needed");
    }
    let windows: Vec<&str> = WINDOWS_CRATES.iter().copied().filter(|c| present(c)).collect();
    if windows.is_empty() {
        println!("gate: no Windows crate in the workspace, Windows check not needed");
    } else {
        // cargo-xwin provides the MSVC headers and the C compiler that `ring` needs, even to check.
        if !has_tool("cargo", &["xwin", "--version"]) {
            return Err("cargo-xwin is missing: cargo install cargo-xwin".into());
        }
        let mut args = vec!["xwin", "clippy", "--target", "x86_64-pc-windows-msvc", "--all-targets"];
        for c in &windows {
            args.extend(["-p", c]);
        }
        args.extend(["--", "-D", "warnings"]);
        run("cargo", &args)?;
    }
    println!("gate: all green");
    Ok(())
}

pub(crate) fn build_panel() -> Result<(), String> {
    if !has_tool("trunk", &["--version"]) {
        return Err("trunk is missing: cargo install trunk".into());
    }
    run_in(&root().join("crates").join("dh-panel"), "trunk", &["build", "--release"], &[])
}

fn cert_new(out: &Path) -> Result<(), String> {
    let out = std::fs::canonicalize(out).map_err(|e| format!("{}: {e}", out.display()))?;
    if out.starts_with(root()) {
        return Err("the key must live outside the repository".into());
    }
    let month =
        String::from_utf8_lossy(&Command::new("date").arg("+%Y-%m").output().map_err(|e| e.to_string())?.stdout)
            .trim()
            .to_string();
    let subject = format!("/CN=deskhelper release {month}");
    let key = out.join(format!("deskhelper-release-{month}.key"));
    let pem = out.join(format!("deskhelper-release-{month}.pem"));
    let pfx = out.join(format!("deskhelper-release-{month}.pfx"));
    let (key_s, pem_s, pfx_s) = (key.display().to_string(), pem.display().to_string(), pfx.display().to_string());
    // The key file is only an intermediate: the .pfx is the one copy that may survive, on failure too.
    let _key_file = RemoveOnDrop(&key);
    let transient = Command::new("openssl").args(["rand", "-hex", "32"]).output().map_err(|e| e.to_string())?;
    let transient = String::from_utf8_lossy(&transient.stdout).trim().to_string();
    if transient.len() != 64 {
        return Err("openssl rand gave no password for the transient key".into());
    }
    let env = [("DH_TRANSIENT_KEY_PASS", transient.as_str())];
    run_with(
        "openssl",
        &[
            "req",
            "-x509",
            "-newkey",
            "rsa:3072",
            "-sha256",
            "-days",
            "730",
            "-subj",
            &subject,
            "-addext",
            "keyUsage=critical,digitalSignature",
            "-addext",
            "extendedKeyUsage=codeSigning",
            "-addext",
            "basicConstraints=critical,CA:FALSE",
            "-passout",
            "env:DH_TRANSIENT_KEY_PASS",
            "-keyout",
            &key_s,
            "-out",
            &pem_s,
        ],
        &env,
    )?;
    println!("choose the password of the signing key:");
    run_with(
        "openssl",
        &["pkcs12", "-export", "-passin", "env:DH_TRANSIENT_KEY_PASS", "-inkey", &key_s, "-in", &pem_s, "-out", &pfx_s],
        &env,
    )?;
    println!("certificate: {pem_s}\nsigning key (password-protected): {pfx_s}");
    println!("add it to release/trust.json before the first release signed with it (docs/release.md)");
    Ok(())
}

pub(crate) fn openssl_x509(pem: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("openssl")
        .arg("x509")
        .arg("-in")
        .arg(pem)
        .args(args)
        .output()
        .map_err(|e| format!("openssl: {e}"))?;
    if !out.status.success() {
        return Err(format!("openssl x509 {args:?}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(out.stdout)
}

/// Adds a release certificate to `release/trust.json`, the list compiled into the Updater (D30).
fn trust_add(pem: &Path) -> Result<(), String> {
    use base64::Engine;
    let der = openssl_x509(pem, &["-outform", "DER"])?;
    let fingerprint = String::from_utf8_lossy(&openssl_x509(pem, &["-noout", "-fingerprint", "-sha1"])?).to_string();
    let thumbprint: String = fingerprint
        .trim()
        .rsplit('=')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect::<String>()
        .to_ascii_uppercase();
    if thumbprint.len() != 40 {
        return Err(format!("openssl gave no SHA-1 fingerprint: {fingerprint}"));
    }
    let subject = String::from_utf8_lossy(&openssl_x509(pem, &["-noout", "-subject", "-nameopt", "RFC2253"])?)
        .trim()
        .trim_start_matches("subject=")
        .to_string();
    if !subject.starts_with("CN=deskhelper release ") {
        return Err(format!("{subject} is not a deskhelper release certificate"));
    }
    let path = root().join("release").join("trust.json");
    let mut list: serde_json::Value = match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?,
        Err(_) => serde_json::json!({ "schema_version": 1, "certs": [] }),
    };
    let certs = list["certs"].as_array_mut().ok_or("trust.json has no certs list")?;
    if certs.iter().any(|c| c["thumbprint"] == thumbprint.as_str()) {
        println!("{subject} is already trusted");
        return Ok(());
    }
    certs.push(serde_json::json!({
        "thumbprint": thumbprint,
        "subject": subject,
        "der_base64": base64::engine::general_purpose::STANDARD.encode(&der),
    }));
    std::fs::create_dir_all(path.parent().unwrap_or(&path)).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())? + "\n";
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("trusted {subject} ({thumbprint}) in {}", path.display());
    Ok(())
}

struct RemoveOnDrop<'a>(&'a Path);

impl Drop for RemoveOnDrop<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0);
    }
}

pub(crate) fn manifest(installer: &Path, version: &str, rest: &[&str]) -> Result<(), String> {
    let bridge = match rest {
        [] => false,
        ["--bridge"] => true,
        _ => return Err(USAGE.to_string()),
    };
    let tag = format!("v{version}");
    let version = dh_types::parse_tag(&tag).ok_or(format!("{version} is not X.Y.Z or X.Y.Z-rc.N"))?;
    let bytes = std::fs::read(installer).map_err(|e| format!("{}: {e}", installer.display()))?;
    let name = installer.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let manifest = dh_types::ReleaseManifest {
        schema_version: 1,
        version,
        installer: name,
        sha256: hex::encode(Sha256::digest(&bytes)),
        bridge,
    };
    manifest.validate().map_err(|e| e.to_string())?;
    let out = installer.with_file_name("release.json");
    let json = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    std::fs::write(&out, json).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("wrote {}", out.display());
    Ok(())
}
