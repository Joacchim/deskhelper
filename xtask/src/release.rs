//! `cargo xtask release`: builds, signs and packages a release on the release machine (D37).

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{has_tool, manifest, root, run, run_in, USAGE};

const TARGET: &str = "x86_64-pc-windows-msvc";
const REPO: &str = "Joacchim/deskhelper";
/// A certificate this close to expiry may only sign a bridge release (D30).
const ROTATE_BEFORE_DAYS: i64 = 90;
const KEY_ENV: &str = "DH_SIGN_KEY";
const PASS_ENV: &str = "DH_SIGN_PASSFILE";

struct Options {
    key: PathBuf,
    from: String,
    pass_file: Option<PathBuf>,
    bridge: bool,
    local: bool,
}

fn options(rest: &[&str]) -> Result<Options, String> {
    let (mut key, mut from, mut pass_file, mut bridge, mut local) = (None, None, None, false, false);
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        match *arg {
            "--key" => key = args.next().map(PathBuf::from),
            "--from" => from = args.next().map(|s| s.to_string()),
            "--pass-file" => pass_file = args.next().map(PathBuf::from),
            "--bridge" => bridge = true,
            "--local" => local = true,
            _ => return Err(USAGE.to_string()),
        }
    }
    let from = from.unwrap_or_else(|| "HEAD".into());
    Ok(Options { key: key.ok_or("--key <key.pfx> is required")?, from, pass_file, bridge, local })
}

fn output(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program).args(args).current_dir(root()).output().map_err(|e| format!("{program}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{program} {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn workspace_version(tree: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(tree.join("Cargo.toml")).map_err(|e| e.to_string())?;
    let line = text.lines().find(|l| l.starts_with("version = ")).ok_or("no workspace version in Cargo.toml")?;
    Ok(line.trim_start_matches("version = ").trim_matches('"').to_string())
}

/// Gives every crate of `tree` the release's version: a candidate and its final release come
/// from one commit (D28).
fn stamp_version(tree: &Path, version: &str) -> Result<(), String> {
    let path = tree.join("Cargo.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let current = workspace_version(tree)?;
    let stamped = text.replacen(&format!("version = \"{current}\""), &format!("version = \"{version}\""), 1);
    std::fs::write(&path, stamped).map_err(|e| e.to_string())
}

/// A detached worktree of `commit`, replacing an earlier one.
fn worktree(commit: &str, tree: &Path) -> Result<(), String> {
    let tree_s = tree.display().to_string();
    let _ = output("git", &["worktree", "remove", "--force", &tree_s]);
    let _ = std::fs::remove_dir_all(tree);
    let _ = output("git", &["worktree", "prune"]);
    output("git", &["worktree", "add", "--detach", &tree_s, commit]).map(|_| ())
}

/// The password file; the one asked for is removed however the release ends.
struct PassFile(PathBuf, bool);

impl Drop for PassFile {
    fn drop(&mut self) {
        if self.1 {
            let _ = std::fs::write(&self.0, b"");
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

fn ask_password(dir: &Path) -> Result<PassFile, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join("signing.pass");
    eprint!("password of the signing key: ");
    let out = Command::new("sh")
        .args(["-c", "stty -echo < /dev/tty; IFS= read -r p < /dev/tty; stty echo < /dev/tty; printf %s \"$p\""])
        .output()
        .map_err(|e| e.to_string())?;
    eprintln!();
    let file = PassFile(path, true);
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let mut handle = open.open(&file.0).map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut handle, &out.stdout).map_err(|e| e.to_string())?;
    Ok(file)
}

#[derive(PartialEq, Eq)]
enum Expiry {
    Far,
    Soon,
    Past,
}

/// The signing certificate's SHA-1 thumbprint and how close it is to expiry.
fn certificate(key: &Path, pass: &Path, work: &Path) -> Result<(String, Expiry), String> {
    let cert_path = work.join("signing.pem");
    std::fs::write(&cert_path, certificate_pem(key, pass)?).map_err(|e| e.to_string())?;
    let fingerprint = crate::openssl_x509(&cert_path, &["-noout", "-fingerprint", "-sha1"])?;
    let thumbprint: String = String::from_utf8_lossy(&fingerprint)
        .rsplit('=')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect::<String>()
        .to_ascii_uppercase();
    let valid_in = |days: i64| -> Result<bool, String> {
        let out = Command::new("openssl")
            .args(["x509", "-noout", "-checkend", &(days * 86_400).to_string(), "-in"])
            .arg(&cert_path)
            .output()
            .map_err(|e| e.to_string())?;
        Ok(out.status.success())
    };
    let expiry = if valid_in(ROTATE_BEFORE_DAYS)? {
        Expiry::Far
    } else if valid_in(0)? {
        Expiry::Soon
    } else {
        Expiry::Past
    };
    let _ = std::fs::remove_file(&cert_path);
    Ok((thumbprint, expiry))
}

fn trusted(thumbprint: &str) -> Result<bool, String> {
    let text = std::fs::read_to_string(root().join("release").join("trust.json")).map_err(|e| e.to_string())?;
    Ok(text.contains(&format!("\"{thumbprint}\"")))
}

/// `sign-file`: signs one program in place with the key named by the environment. Tauri runs
/// it for the app, the installer and the uninstaller.
pub fn sign_file(path: &Path) -> Result<(), String> {
    let key = std::env::var(KEY_ENV).map_err(|_| format!("{KEY_ENV} is not set"))?;
    let pass = std::env::var(PASS_ENV).map_err(|_| format!("{PASS_ENV} is not set"))?;
    sign_with(path, &key, &pass)
}

fn sign_with(path: &Path, key: &str, pass: &str) -> Result<(), String> {
    let signed = path.with_extension("signed.tmp");
    let status = Command::new("osslsigncode")
        .args(["sign", "-pkcs12", key, "-readpass", pass, "-n", "deskhelper", "-h", "sha256", "-in"])
        .arg(path)
        .arg("-out")
        .arg(&signed)
        .status()
        .map_err(|e| format!("osslsigncode: {e}"))?;
    if !status.success() {
        let _ = std::fs::remove_file(&signed);
        return Err(format!("signing {} failed", path.display()));
    }
    std::fs::rename(&signed, path).map_err(|e| format!("{}: {e}", path.display()))
}

fn verify(path: &Path, ca: &Path) -> Result<(), String> {
    let out = Command::new("osslsigncode")
        .args(["verify", "-CAfile"])
        .arg(ca)
        .arg("-in")
        .arg(path)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "{} is not signed by the release key:\n{}",
            path.display(),
            String::from_utf8_lossy(&out.stdout)
        ));
    }
    println!("xtask: signature verified: {}", path.display());
    Ok(())
}

pub fn release(version: &str, rest: &[&str]) -> Result<(), String> {
    let options = options(rest)?;
    let tag = format!("v{version}");
    let parsed = dh_types::parse_tag(&tag).ok_or(format!("{version} is not X.Y.Z or X.Y.Z-rc.N"))?;
    for (tool, probe) in [
        ("cargo", &["xwin", "--version"][..]),
        ("cargo", &["tauri", "--version"]),
        ("makensis", &["-VERSION"]),
        ("osslsigncode", &["--version"]),
        ("openssl", &["version"]),
    ] {
        if !has_tool(tool, probe) {
            return Err(format!("{tool} {} is missing on this machine (README, Prerequisites)", probe[0]));
        }
    }
    if !options.local && !has_tool("gh", &["--version"]) {
        return Err("gh is missing: it drafts the GitHub release".into());
    }
    let key = std::fs::canonicalize(&options.key).map_err(|e| format!("{}: {e}", options.key.display()))?;
    if key.starts_with(root()) {
        return Err("the key must live outside the repository".into());
    }
    let work = root().join("target").join("release-work");
    let pass = match &options.pass_file {
        Some(file) => PassFile(std::fs::canonicalize(file).map_err(|e| format!("{}: {e}", file.display()))?, false),
        None => ask_password(&work)?,
    };
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let (thumbprint, expiry) = certificate(&key, &pass.0, &work)?;
    if expiry == Expiry::Past {
        return Err("the signing certificate has expired".into());
    }
    if expiry == Expiry::Soon && !options.bridge {
        return Err(format!(
            "the certificate expires within {ROTATE_BEFORE_DAYS} days: release a bridge first (docs/release.md)"
        ));
    }
    if !trusted(&thumbprint)? {
        return Err(format!(
            "certificate {thumbprint} is not in release/trust.json: every PC would refuse this release"
        ));
    }
    let (key_s, pass_s) = (key.display().to_string(), pass.0.display().to_string());
    let target_dir = root().join("target");
    let target_s = target_dir.display().to_string();
    let env = [(KEY_ENV, key_s.as_str()), (PASS_ENV, pass_s.as_str()), ("CARGO_TARGET_DIR", target_s.as_str())];

    let commit = output("git", &["rev-parse", "--verify", &format!("{}^{{commit}}", options.from)])?;
    let tree = work.join("tree");
    worktree(&commit, &tree)?;
    stamp_version(&tree, version)?;
    run_in(&tree.join("crates").join("dh-panel"), "trunk", &["build", "--release"], &env)?;
    run_in(&tree, "cargo", &["xwin", "build", "--release", "--target", TARGET, "-p", "dh-update-task"], &env)?;
    let out_dir = target_dir.join(TARGET).join("release");
    // Tauri signs it as a bundled resource.
    let updater = out_dir.join("dh-update-task.exe");

    let sign_cmd = std::env::current_exe().map_err(|e| e.to_string())?;
    let config = serde_json::json!({
        "bundle": {
            "resources": { updater.display().to_string(): "dh-update-task.exe" },
            "windows": { "signCommand": { "cmd": sign_cmd.display().to_string(), "args": ["sign-file", "%1"] } }
        }
    });
    let config_path = work.join("release.conf.json");
    std::fs::write(&config_path, config.to_string()).map_err(|e| e.to_string())?;
    let config_arg = config_path.display().to_string();
    // On a Linux host, tauri-cli looks up the Linux tray library whenever the tray is enabled,
    // even for a Windows target; a stub entry answers it.
    let pkgconfig = work.join("pkgconfig");
    std::fs::create_dir_all(&pkgconfig).map_err(|e| e.to_string())?;
    std::fs::write(
        pkgconfig.join("ayatana-appindicator3-0.1.pc"),
        "Name: ayatana-appindicator3-0.1\nDescription: unused by Windows builds\nVersion: 0\nLibs: -L/nonexistent\n",
    )
    .map_err(|e| e.to_string())?;
    let pkgconfig_s = pkgconfig.display().to_string();
    let mut tauri_env = env.to_vec();
    tauri_env.extend([("PKG_CONFIG_PATH", pkgconfig_s.as_str()), ("TAURI_LINUX_AYATANA_APPINDICATOR", "1")]);
    run_in(
        &tree.join("crates").join("dh-app"),
        "cargo",
        &["tauri", "build", "--runner", "cargo-xwin", "--target", TARGET, "--bundles", "nsis", "--config", &config_arg],
        &tauri_env,
    )?;

    let bundle = out_dir.join("bundle").join("nsis");
    let built = std::fs::read_dir(&bundle)
        .map_err(|e| format!("{}: {e}", bundle.display()))?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().contains(version) && n.to_string_lossy().ends_with("-setup.exe"))
        })
        .ok_or(format!("no installer for {version} in {}", bundle.display()))?;
    let dist = root().join("target").join("dist").join(&tag);
    let _ = std::fs::remove_dir_all(&dist);
    std::fs::create_dir_all(&dist).map_err(|e| e.to_string())?;
    let installer = dist.join(format!("deskhelper-{version}-setup.exe"));
    std::fs::copy(&built, &installer).map_err(|e| e.to_string())?;
    // The certificate is its own CA: verifying against it alone proves the release key signed.
    let ca = work.join("ca.pem");
    std::fs::write(&ca, certificate_pem(&key, &pass.0)?).map_err(|e| e.to_string())?;
    // Tauri signs the app before packing it, then puts the unsigned build back: the app's
    // signature is proven on the PC, where Windows refuses to start an unsigned uiAccess program.
    for program in [updater.clone(), installer.clone()] {
        verify(&program, &ca)?;
    }
    let bridge_args: &[&str] = if options.bridge { &["--bridge"] } else { &[] };
    manifest(&installer, version, bridge_args)?;
    println!("xtask: release files in {}", dist.display());
    let _ = output("git", &["worktree", "remove", "--force", &tree.display().to_string()]);
    if options.local {
        println!("xtask: --local: no GitHub release drafted");
        return Ok(());
    }
    let mut args = vec![
        "release".to_string(),
        "create".into(),
        tag.clone(),
        "--repo".into(),
        REPO.into(),
        "--draft".into(),
        "--target".into(),
        commit,
        "--title".into(),
        format!("deskhelper {version}"),
        "--notes".into(),
        format!("deskhelper {version}."),
    ];
    if !parsed.pre.is_empty() {
        args.push("--prerelease".into());
    }
    args.push(installer.display().to_string());
    args.push(dist.join("release.json").display().to_string());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    run("gh", &args)?;
    println!("xtask: draft release {tag} created; publish it on GitHub to send it to the PCs (docs/release.md)");
    Ok(())
}

fn certificate_pem(key: &Path, pass: &Path) -> Result<Vec<u8>, String> {
    let out = Command::new("openssl")
        .args(["pkcs12", "-nokeys", "-clcerts", "-in"])
        .arg(key)
        .arg("-passin")
        .arg(format!("file:{}", pass.display()))
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("cannot open {}: wrong password?", key.display()));
    }
    Ok(out.stdout)
}
