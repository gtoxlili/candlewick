//! The official CLI owns credentials, token refresh, the HTTP connection
//! pool and its own retries. Only structured output crosses this boundary.

use std::{
    env,
    path::PathBuf,
    process::Stdio,
    sync::{
        LazyLock,
        atomic::{AtomicI64, Ordering},
    },
    time::Duration,
};

use serde::{Deserialize, de::DeserializeOwned};
use tokio::{process::Command, sync::watch, time::timeout};

use super::{ID, session};
use crate::market::Error;

/// An installation or login failure requires user action. Suspend all
/// clients together instead of starting a failing process on every poll.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    Disabled,
    Ready,
    Missing,
    NeedsLogin,
}

pub(super) static ACCESS: LazyLock<watch::Sender<Access>> =
    LazyLock::new(|| watch::Sender::new(Access::Disabled));
static LIMITED_UNTIL: AtomicI64 = AtomicI64::new(0);
const REQUEST: Duration = Duration::from_secs(15);
const SIGN_IN: Duration = Duration::from_secs(300);

pub fn configure(enabled: bool) {
    ACCESS.send_replace(if enabled { Access::Ready } else { Access::Disabled });
}

impl Access {
    fn message(self) -> Option<&'static str> {
        match self {
            Self::NeedsLogin => Some(t!("error.thsLogin")),
            Self::Missing => Some(t!("error.thsCli")),
            Self::Ready | Self::Disabled => None,
        }
    }

    fn suspend(self) -> Error {
        ACCESS.send_if_modified(|state| {
            if *state != Self::Ready {
                return false;
            }
            *state = self;
            true
        });
        Error::Message(self.message().expect("actionable error").to_owned())
    }
}

pub fn problem() -> Option<&'static str> {
    ACCESS.borrow().message().or_else(|| limited().then(|| t!("error.thsDailyLimit")))
}

fn missing() -> Error {
    Access::Missing.suspend()
}

pub(super) fn invalid() -> Error {
    Error::Message(t!("error.sourceBadData", source = ID.name()))
}

fn daily_limit() -> Error {
    Error::Message(t!("error.thsDailyLimit").to_owned())
}

pub(super) fn limited() -> bool {
    session::now() < LIMITED_UNTIL.load(Ordering::Relaxed)
}

/// Finder and the Start menu may have a smaller PATH than a terminal.
/// Look up the user's installation on demand, including after a failed
/// connection. Never invoke a shell or search the working directory.
fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<_> = env::var_os("PATH")
        .iter()
        .flat_map(env::split_paths)
        .filter(|dir| dir.is_absolute())
        .collect();
    #[cfg(target_os = "macos")]
    {
        dirs.extend([PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin")]);
        if let Some(home) = dirs::home_dir() {
            dirs.extend([home.join(".local/bin"), home.join(".npm-global/bin")]);
        }
    }
    #[cfg(windows)]
    {
        if let Some(roaming) = dirs::config_dir() {
            dirs.push(roaming.join("npm"));
        }
        if let Some(programs) = env::var_os("ProgramFiles") {
            dirs.push(PathBuf::from(programs).join("nodejs"));
        }
    }
    dirs
}

fn command_in(dirs: &[PathBuf]) -> Option<Command> {
    let locate = |file: &str| dirs.iter().map(|dir| dir.join(file)).find(|p| p.is_file());
    #[cfg(not(windows))]
    let mut command = Command::new(locate("hithink-finance")?);
    #[cfg(windows)]
    let mut command = {
        // npm's .cmd shim would route arguments through cmd.exe.
        let mut node = Command::new(locate("node.exe")?);
        node.arg(locate("node_modules/@hithink-tech/hithink-finance-cli/dist/cli/main.js")?)
            .creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        node
    };
    if let Some(home) = dirs::home_dir() {
        command.current_dir(home);
    }
    command
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .env_clear()
        .env("PATH", env::join_paths(dirs).ok()?)
        .env("HITHINK_FINANCE_NO_UPDATE_CHECK", "1")
        .env("HITHINK_FINANCE_NO_SKILL_UPDATE", "1");
    // Only the user's OS session, locale and network settings. Never
    // inherit a Node loader, CLI endpoint override or unrelated keys.
    for name in [
        "HOME",
        "TMPDIR",
        "LANG",
        "LC_ALL",
        "LC_MESSAGES",
        "USERPROFILE",
        "SystemRoot",
        "WINDIR",
        "TEMP",
        "TMP",
        "APPDATA",
        "LOCALAPPDATA",
        "HOMEDRIVE",
        "HOMEPATH",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "NO_PROXY",
        "http_proxy",
        "https_proxy",
        "no_proxy",
        "NODE_EXTRA_CA_CERTS",
    ] {
        if let Some(value) = env::var_os(name) {
            command.env(name, value);
        }
    }
    Some(command)
}

#[derive(Deserialize)]
struct Envelope<T> {
    ok: bool,
    data: Option<T>,
    error: Option<Refusal>,
}

#[derive(Deserialize)]
struct Refusal {
    code: String,
    category: String,
    retryable: bool,
}

impl Refusal {
    fn into_error(self) -> Error {
        match self.code.as_str() {
            "FUYAO_4001" if !self.retryable => {
                let now = session::now();
                let (_, seconds) = session::local(now);
                LIMITED_UNTIL.store(now + 86_400 - seconds, Ordering::Relaxed);
                daily_limit()
            }
            "FUYAO_4001" | "UPSTREAM_HTTP_429" => crate::http::Error::Throttled(None).into(),
            _ if self.category == "authentication" => Access::NeedsLogin.suspend(),
            _ => Error::Message(t!("error.sourceCode", source = ID.name(), code = self.code)),
        }
    }
}

/// OAuth prints a URL before its final envelope. Never include either
/// output stream in logs or error messages.
fn decode<T: DeserializeOwned>(
    args: &[&str],
    exit: Option<i32>,
    stdout: &[u8],
    stderr: &[u8],
) -> Result<Option<T>, Error> {
    let status = args.starts_with(&["auth", "status"]);
    let success = exit == Some(0) || (status && exit == Some(3));
    let bytes = if success { stdout } else { stderr };
    let reply: Envelope<T> = bytes
        .rsplit(|&byte| byte == b'\n')
        .find_map(|line| serde_json::from_slice(line).ok())
        .ok_or_else(|| if success { invalid() } else { missing() })?;
    if success && reply.ok {
        return reply.data.map(Some).ok_or_else(invalid);
    }
    let refusal = reply.error.ok_or_else(invalid)?;
    // An absent symbol or an empty trading window is a valid empty result.
    if matches!(refusal.code.as_str(), "FUYAO_3001" | "FUYAO_3002" | "FUYAO_3004") {
        return Ok(None);
    }
    Err(refusal.into_error())
}

async fn execute<T: DeserializeOwned>(args: &[&str]) -> Result<Option<T>, Error> {
    if crate::app::offscreen() {
        return Err(missing());
    }
    let mut command = command_in(&search_dirs()).ok_or_else(missing)?;
    let login = args.starts_with(&["auth", "login"]);
    command.args(args).args(["--format", "ndjson", "--no-input", "--no-color"]);
    if args[0] != "auth" {
        command.args(["--source", "remote"]);
    }
    let output = timeout(if login { SIGN_IN } else { REQUEST }, command.output())
        .await
        .map_err(|_| Error::Message(t!("error.sourceTimeout", source = ID.name())))?
        .map_err(|_| missing())?;
    decode(args, output.status.code(), &output.stdout, &output.stderr)
}

#[derive(Deserialize)]
struct Auth {
    connected: bool,
}

/// Reuse the CLI's active method, including a user-managed API key. A
/// local login alone doesn't prove that the server accepts it.
pub async fn connect() -> Result<(), Error> {
    let status: Auth = execute(&["auth", "status"]).await?.ok_or_else(invalid)?;
    if !status.connected {
        let auth: Auth =
            execute(&["auth", "login", "--method", "oauth"]).await?.ok_or_else(invalid)?;
        if !auth.connected {
            return Err(Error::Message(t!("error.thsLogin").to_owned()));
        }
    }
    let _: serde::de::IgnoredAny =
        execute(&["index", "snapshot", "--thscodes", "000001.SH"]).await?.ok_or_else(invalid)?;
    LIMITED_UNTIL.store(0, Ordering::Relaxed);
    Ok(())
}

#[derive(Deserialize)]
pub(super) struct Rows<T> {
    pub timestamp: Option<i64>,
    item: Option<Vec<T>>,
}

impl<T> Rows<T> {
    pub fn list(self) -> Vec<T> {
        self.item.unwrap_or_default()
    }
}

pub(super) async fn read<T: DeserializeOwned>(args: &[&str]) -> Result<Rows<T>, Error> {
    let mut access = ACCESS.subscribe();
    let current = *access.borrow_and_update();
    if current != Access::Ready {
        return Err(Error::Message(current.message().unwrap_or(t!("error.thsLogin")).to_owned()));
    }
    if limited() {
        return Err(daily_limit());
    }
    tokio::select! {
        result = execute(args) => Ok(result?.unwrap_or(Rows { timestamp: None, item: None })),
        _ = access.changed() => Err(Error::Message(t!("error.sourceStopped", source = ID.name()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_separate_installation_with_spaces_and_handles_absence() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("CLI tools");
        std::fs::create_dir(&bin).unwrap();
        let dirs = std::slice::from_ref(&bin);
        assert!(command_in(dirs).is_none());
        #[cfg(not(windows))]
        let program = bin.join("hithink-finance");
        #[cfg(windows)]
        let program = bin.join("node.exe");
        std::fs::write(&program, "").unwrap();
        #[cfg(windows)]
        {
            assert!(command_in(dirs).is_none());
            let entry = bin.join("node_modules/@hithink-tech/hithink-finance-cli/dist/cli/main.js");
            std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
            std::fs::write(&entry, "").unwrap();
            assert_eq!(
                command_in(dirs).unwrap().as_std().get_args().next(),
                Some(entry.as_os_str())
            );
        }
        assert_eq!(command_in(dirs).unwrap().as_std().get_program(), program);
    }

    #[test]
    fn requires_both_success_signals_and_understands_disconnected_status() {
        let args = ["auth", "status"];
        let data = br#"{"ok":true,"data":{"connected":false}}"#;
        assert!(!decode::<Auth>(&args, Some(3), data, b"").unwrap().unwrap().connected);
        assert!(decode::<Auth>(&["index", "snapshot"], Some(3), data, b"").is_err());
        let login = b"https://example.invalid/\n{\"ok\":true,\"data\":{\"connected\":true}}\n";
        assert!(
            decode::<Auth>(&["auth", "login"], Some(0), login, b"").unwrap().unwrap().connected
        );
        assert!(decode::<Auth>(&args, Some(0), br#"{"ok":false}"#, b"").is_err());
    }

    #[test]
    fn refusals_come_on_stderr_and_never_leak_diagnostics() {
        let args = ["market", "snapshot"];
        let failure = |code| {
            format!(
                r#"{{"ok":false,"error":{{"code":"{code}","category":"upstream","retryable":true,"message":"private"}}}}"#
            )
        };
        let read = |code| decode::<Rows<u8>>(&args, Some(4), b"", failure(code).as_bytes());
        assert!(read("FUYAO_3002").unwrap().is_none());
        assert!(matches!(read("FUYAO_4001"), Err(Error::Http(crate::http::Error::Throttled(_)))));
        let error = read("FUYAO_5000").err().unwrap().to_string();
        assert!(error.contains("FUYAO_5000"));
        assert!(!error.contains("private"));
    }
}
