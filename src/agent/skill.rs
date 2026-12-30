//! The skill that tells coding agents about the API: written into the skill
//! folders of the agents found on this machine, and removed again when AI
//! access is turned off.

use std::{
    env,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

const NAME: &str = "candlewick";
/// Marks a skill folder as ours, so removing it never touches the user's own.
const MARKER: &str = ".candlewick";
const FILE: &str = "SKILL.md";
const TEMPLATE: &str = include_str!("SKILL.md");

/// A skill folder agents read, and who reads it.
struct Folder {
    skills: PathBuf,
    agents: &'static [&'static str],
}

/// Where the agents keep their settings when an environment variable says
/// otherwise (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`).
type Env = dyn Fn(&str) -> Option<OsString>;

/// The skill folders of the agents installed under `home`: Claude Code's
/// (which OpenCode reads too), Codex's, and OpenCode's own only when there is
/// no Claude Code, so OpenCode never sees the skill twice.
fn folders(home: &Path, env: &Env) -> Vec<Folder> {
    let dir = |var: &str, default: &str| env(var).map_or_else(|| home.join(default), PathBuf::from);
    let claude = dir("CLAUDE_CONFIG_DIR", ".claude");
    let codex = dir("CODEX_HOME", ".codex");
    let opencode = home.join(".config").join("opencode");
    let mut found = Vec::new();
    match (claude.is_dir(), opencode.is_dir()) {
        (true, true) => found
            .push(Folder { skills: claude.join("skills"), agents: &["Claude Code", "OpenCode"] }),
        (true, false) => {
            found.push(Folder { skills: claude.join("skills"), agents: &["Claude Code"] })
        }
        (false, true) => {
            found.push(Folder { skills: opencode.join("skills"), agents: &["OpenCode"] })
        }
        (false, false) => {}
    }
    if codex.is_dir() {
        found.push(Folder { skills: codex.join("skills"), agents: &["Codex"] });
    }
    found
}

/// Agent profiles can link to the same skill, including between runs
/// when the target directory is absent. Keep the links owned by the user.
fn destination(skills: &Path) -> io::Result<PathBuf> {
    let mut dir = skills.join(NAME);
    for _ in 0..32 {
        if !dir.is_symlink() {
            return Ok(dir);
        }
        let target = fs::read_link(&dir)?;
        dir.pop();
        dir.push(target);
    }
    Err(io::Error::new(io::ErrorKind::InvalidInput, "too many skill directory links"))
}

fn owned(dir: &Path) -> bool {
    fs::symlink_metadata(dir.join(MARKER)).is_ok_and(|m| m.is_file() && m.len() == 0)
}

/// Writes the skill for the API at `url`, its token in `token`, into each
/// agent's folder. Returns the agents that got it.
pub fn install(home: &Path, url: &str, token: &Path) -> io::Result<Vec<&'static str>> {
    install_in(&folders(home, &|var| env::var_os(var)), url, token)
}

fn install_in(folders: &[Folder], url: &str, token: &Path) -> io::Result<Vec<&'static str>> {
    let text = render(url, token);
    let mut agents = Vec::new();
    for folder in folders {
        let dir = destination(&folder.skills)?;
        // Only create a new Candlewick skill. A link into an existing
        // unmarked directory or to a user-maintained file stays untouched.
        let file = dir.join(FILE);
        if !dir.try_exists()? && dir.ends_with(Path::new("skills").join(NAME)) {
            fs::create_dir_all(&dir)?;
            fs::write(dir.join(MARKER), b"")?;
        } else if !owned(&dir) || file.is_symlink() {
            log::warn!("{} is not ours; leaving it", dir.display());
            continue;
        }
        // A second agent may already be reading this same file through
        // another link. Publish a complete template in a single rename.
        if fs::read(&file).as_deref().ok() != Some(text.as_bytes()) {
            crate::credentials::write_private(&file, text.as_bytes())?;
        }
        agents.extend(folder.agents);
    }
    Ok(agents)
}

/// Removes the skill from every folder it may have been written to.
pub fn uninstall(home: &Path) {
    uninstall_from(home, &|var| env::var_os(var));
}

fn uninstall_from(home: &Path, env: &Env) {
    let mut folders: Vec<PathBuf> = folders(home, env).into_iter().map(|f| f.skills).collect();
    // Where it may sit from before the agents found changed.
    folders.extend([
        home.join(".claude/skills"),
        home.join(".codex/skills"),
        home.join(".config/opencode/skills"),
    ]);
    for skills in folders {
        if let Err(e) = remove_skill(&skills) {
            log::warn!("cannot remove Candlewick skill in {}: {e}", skills.display());
        }
    }
}

fn remove_skill(skills: &Path) -> io::Result<()> {
    let dir = destination(skills)?;
    if !owned(&dir) {
        return Ok(());
    }
    let file = dir.join(FILE);
    if file.is_file() && !file.is_symlink() {
        fs::remove_file(file)?;
    }
    fs::remove_file(dir.join(MARKER))?;
    if fs::read_dir(&dir)?.next().is_none() {
        fs::remove_dir(dir)?;
    }
    Ok(())
}

/// The skill text for this machine: the API's address, where the token is,
/// and a request in this system's shell.
fn render(url: &str, token: &Path) -> String {
    let token = token.display().to_string();
    let (shell, example) = if cfg!(windows) {
        let path = token.replace('\'', "''");
        (
            "powershell",
            format!(
                "\"Authorization: Bearer $(Get-Content -Raw -LiteralPath '{path}')\" | curl.exe -q -sS --noproxy '*' -H '@-' '{url}/v1'"
            ),
        )
    } else {
        let path = token.replace('\'', r"'\''");
        (
            "sh",
            format!(
                "printf 'Authorization: Bearer %s\\n' \"$(cat '{path}')\" | curl -q -sS --noproxy '*' -H '@-' '{url}/v1'"
            ),
        )
    };
    TEMPLATE
        .replace("{{url}}", url)
        .replace("{{token}}", &token)
        .replace("{{shell}}", shell)
        .replace("{{example}}", &example)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_skill_names_this_machines_api() {
        let text = render(
            "http://127.0.0.1:52733",
            Path::new("/Users/a/Library/Application Support/x/agent-token"),
        );
        assert!(!text.contains("{{"));
        assert!(text.starts_with("---\nname: candlewick\n"));
        assert!(text.contains("-H '@-' 'http://127.0.0.1:52733/v1'"));
        #[cfg(unix)]
        assert!(text.contains(
            "printf 'Authorization: Bearer %s\\n' \"$(cat '/Users/a/Library/Application Support/x/agent-token')\" | curl -q -sS --noproxy '*' -H '@-' 'http://127.0.0.1:52733/v1'"
        ));
    }

    #[cfg(unix)]
    #[test]
    fn shared_skill_survives_restarts_through_chained_directory_links() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let claude = home.join("profiles/claude");
        let codex = home.join("profiles/codex");
        for dir in [&claude, &codex] {
            fs::create_dir_all(dir.join("skills")).unwrap();
        }
        let first = claude.join("skills/candlewick");
        let second = codex.join("skills/candlewick");
        let target = home.join(".claude/skills/candlewick");
        symlink(&target, &first).unwrap();
        symlink("../../claude/skills/candlewick", &second).unwrap();
        let env = move |key: &str| match key {
            "CLAUDE_CONFIG_DIR" => Some(claude.clone().into_os_string()),
            "CODEX_HOME" => Some(codex.clone().into_os_string()),
            _ => None,
        };
        for url in ["http://127.0.0.1:52733", "http://127.0.0.1:53001"] {
            let token = home.join("O'Brien/agent-token");
            let agents = install_in(&folders(home, &env), url, &token).unwrap();
            assert_eq!(agents, ["Claude Code", "Codex"]);
            let text = fs::read_to_string(second.join(FILE)).unwrap();
            assert_eq!(text, render(url, &token));
            assert!(text.contains(r"O'\''Brien"));
            uninstall_from(home, &env);
            assert!(!target.exists());
            assert!(first.is_symlink() && second.is_symlink());
        }
    }

    #[test]
    fn uninstall_only_removes_the_files_the_app_wrote() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir(root.join(".codex")).unwrap();
        let agent = root.join(".codex/skills/candlewick");
        let none = |_: &str| None;
        install_in(&folders(root, &none), "http://127.0.0.1:52733", Path::new("/t")).unwrap();
        fs::write(agent.join("notes.md"), "personal notes").unwrap();
        uninstall_from(root, &none);
        assert_eq!(fs::read_to_string(agent.join("notes.md")).unwrap(), "personal notes");
        assert!(!agent.join(MARKER).exists() && !agent.join(FILE).exists());
    }

    #[test]
    fn installs_where_agents_live_and_removes_only_its_own() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        fs::create_dir_all(home.join(".claude/skills")).unwrap();
        fs::create_dir_all(home.join(".config/opencode")).unwrap();
        // Someone else's skill by the same name, in Codex's folder.
        fs::create_dir_all(home.join(".codex/skills/candlewick")).unwrap();

        let none = |_: &str| None;
        let agents =
            install_in(&folders(home, &none), "http://127.0.0.1:1", Path::new("/t")).unwrap();
        assert_eq!(agents, ["Claude Code", "OpenCode"]);
        assert!(home.join(".claude/skills/candlewick/SKILL.md").exists());
        assert!(!home.join(".config/opencode/skills").exists());
        assert!(!home.join(".codex/skills/candlewick/SKILL.md").exists());

        uninstall_from(home, &none);
        assert!(!home.join(".claude/skills/candlewick").exists());
        assert!(home.join(".codex/skills/candlewick").exists());
    }
}
