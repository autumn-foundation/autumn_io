//! The CLI scan: each `autumn ...` and `harvest ...` command in the guides
//! must name subcommands and long flags that the pinned CLIs accept.
//!
//! The scan asks the installed binaries for `--help`. It is a local task,
//! because CI would have to compile both CLIs. Run it after a version bump.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use smop::prelude::*;

/// A comment in a guide that names a command which does not exist on
/// purpose: `<!-- cli-surface-allow: autumn generate seed — why -->`.
const ALLOW: &str = "<!-- cli-surface-allow: ";

/// What `--help` says about one command.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Help {
    subcommands: BTreeSet<String>,
    flags: BTreeSet<String>,
    /// The short and long flags that take a value, as in `-p, --package <P>`.
    valued: BTreeSet<String>,
    /// The arguments that come before the subcommand, as in
    /// `policy <KIND> <COMMAND>`.
    leading_args: usize,
    /// True when the command hands unknown arguments to something else, as
    /// in `autumn task [NAME] [ARGS]...`.
    forwards: bool,
}

fn parse_help(text: &str) -> Result<Help> {
    let flag = re::compile(r"(?:^|[\s,\[(<|])(--[a-z][a-z0-9-]*)")?;
    let valued = re::compile(r"(?m)^\s+(?:(-[A-Za-z]), )?(--[a-z][a-z0-9-]*) <")?;
    let mut help = Help {
        valued: valued
            .captures_iter(text)
            .flat_map(|hit| [hit.get(1), hit.get(2)])
            .flatten()
            .map(|flag| flag.as_str().to_owned())
            .collect(),
        flags: flag
            .captures_iter(text)
            .map(|hit| hit[1].to_owned())
            .collect(),
        ..Help::default()
    };
    help.flags
        .extend(["--help", "--version"].map(str::to_owned));
    let mut in_commands = false;
    for line in text.lines() {
        if let Some(usage) = line.strip_prefix("Usage: ") {
            help.forwards = usage.contains("[ARGS]...");
            if let Some((before, _)) = usage.split_once("<COMMAND>") {
                help.leading_args = before
                    .split_whitespace()
                    .filter(|w| w.starts_with('<'))
                    .count();
            }
        }
        if !line.is_empty() && !line.starts_with(' ') {
            in_commands = line == "Commands:";
        } else if in_commands
            && let Some(rest) = line.strip_prefix("  ")
            && rest.starts_with(|c: char| c.is_ascii_lowercase())
        {
            help.subcommands
                .extend(rest.split_whitespace().next().map(str::to_owned));
        }
    }
    Ok(help)
}

/// The commands in the shell code and the inline code of a guide, each with
/// its line number.
fn commands(text: &str) -> Result<Vec<(usize, String)>> {
    let shell = re::compile(
        r"^\s*(?:- run:\s*|run:\s*|\$ )?(?:[A-Z_]+=\S+ )*((?:autumn|harvest) [a-z-].*)",
    )?;
    let inline = re::compile(r"`((?:autumn|harvest) [a-z-][^`]*)`")?;
    let separator = re::compile(r"&&|\|\||;|\||\$\(")?;
    let mut out = Vec::new();
    let mut fenced = false;
    let mut lines = text.lines().enumerate();
    while let Some((n, line)) = lines.next() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if fenced {
            let mut whole = line.to_owned();
            while whole.trim_end().ends_with('\\') {
                let Some((_, next)) = lines.next() else { break };
                whole = format!("{} {next}", whole.trim_end().trim_end_matches('\\'));
            }
            for part in separator.split(&whole) {
                out.extend(shell.captures(part).map(|hit| (n + 1, hit[1].to_owned())));
            }
        } else {
            out.extend(
                inline
                    .captures_iter(line)
                    .map(|hit| (n + 1, hit[1].to_owned())),
            );
        }
    }
    Ok(out)
}

/// The reason that `command` is wrong, or `None`. `help` answers for one
/// command path, and `None` when the CLI has no such command.
fn defect(
    command: &str,
    help: &mut dyn FnMut(&[String]) -> Result<Option<Help>>,
) -> Result<Option<String>> {
    let code = command.split(" #").next().unwrap_or_default();
    let words: Vec<String> = code
        .replace(['"', '\''], " ")
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let mut path: Vec<String> = words.iter().take(1).cloned().collect();
    let mut at = 1;
    let mut flags = BTreeSet::new();
    let forwards = loop {
        let Some(now) = help(&path)? else {
            return Ok(Some(format!("no command `{}`", path.join(" "))));
        };
        flags.extend(now.flags);
        // Global options can come before the subcommand, as in
        // `harvest --output json preflight`. Step over each one and its value.
        if !now.subcommands.is_empty() {
            while let Some(option) = words.get(at).filter(|w| {
                flags.contains(w.split('=').next().unwrap_or_default()) || now.valued.contains(*w)
            }) {
                at += if now.valued.contains(option) { 2 } else { 1 };
            }
        }
        let next = at + now.leading_args;
        let Some(word) = words.get(next).filter(|_| !now.subcommands.is_empty()) else {
            break now.forwards;
        };
        // A placeholder, a flag or prose such as `autumn serve / stop`.
        if !word
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            || word.starts_with('-')
        {
            break now.forwards;
        }
        path.extend(words[at..=next].iter().cloned());
        at = next + 1;
    };
    if forwards {
        return Ok(None);
    }
    for word in words.iter().skip(at).take_while(|w| *w != "--") {
        let word = word.trim_start_matches('[');
        let end = word
            .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
            .unwrap_or(word.len());
        let flag = &word[..end];
        // A flag that ends in `-` is a pattern such as `--break-at-*`.
        if flag.len() > 2 && flag.starts_with("--") && !flag.ends_with('-') && !flags.contains(flag)
        {
            return Ok(Some(format!("`{}` has no flag `{flag}`", path.join(" "))));
        }
    }
    Ok(None)
}

/// Fails unless `program` on `PATH` has `version`: help from another version
/// proves nothing about the guides.
fn check_version(program: &str, krate: &str, version: &str) -> Result<()> {
    let install = format!("cargo install --locked {krate} --version {version}");
    let out = sh::cmd(program)
        .arg("--version")
        .quiet()
        .capture()
        .with_context(|| format!("no `{program}` on PATH: {install}"))?;
    ensure!(
        out.stdout().split_whitespace().last() == Some(version),
        "`{program}` is `{}`, the guides pin {version}: {install}",
        out.stdout().trim()
    );
    Ok(())
}

/// The CLI scan over `content/guide`.
pub fn docs_cli(root: &Path, autumn: &str, harvest: &str) -> Result<()> {
    check_version("autumn", "autumn-cli", autumn)?;
    check_version("harvest", "autumn-harvest-cli", harvest)?;
    let mut seen: BTreeMap<Vec<String>, Option<Help>> = BTreeMap::new();
    let mut help = |path: &[String]| -> Result<Option<Help>> {
        if let Some(known) = seen.get(path) {
            return Ok(known.clone());
        }
        let out = sh::cmd(&path[0])
            .args(&path[1..])
            .arg("--help")
            .stdin("")
            .quiet()
            .capture()?;
        let found = if out.success() {
            Some(parse_help(out.stdout())?)
        } else {
            None
        };
        seen.insert(path.to_vec(), found.clone());
        Ok(found)
    };
    let mut files = fs::walk(root.join("content/guide"))?;
    files.sort();
    let (mut total, mut bad) = (0, Vec::new());
    for file in files {
        let text = fs::read_string(&file)?;
        let allowed: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix(ALLOW)?.split(" —").next())
            .collect();
        for (n, command) in commands(&text)? {
            total += 1;
            if allowed.iter().any(|a| command.starts_with(a)) {
                continue;
            }
            if let Some(why) = defect(&command, &mut help)? {
                let shown = file.strip_prefix(root).unwrap_or(&file).display();
                bad.push(format!("{shown}:{n}: {why}"));
            }
        }
    }
    println!("commands={total} drifted={}", bad.len());
    for line in &bad {
        println!("{line}");
    }
    ensure!(
        bad.is_empty(),
        "{} commands in the guides do not match the pinned CLIs",
        bad.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "Usage: harvest <COMMAND>\n\nCommands:\n  policy  Set it\n          more text\n  task    Run it\n  cancel  Stop it\n\nOptions:\n  -b, --base-url <URL>\n";
    const POLICY: &str =
        "Usage: harvest policy [OPTIONS] <KIND> <COMMAND>\n\nCommands:\n  show  Show\n";
    const SHOW: &str = "Usage: harvest policy <KIND> show\n\nOptions:\n      --raw\n";
    const TASK: &str = "Usage: harvest task [OPTIONS] [NAME] [ARGS]...\n";
    const CANCEL: &str =
        "Usage: harvest cancel [OPTIONS] <ID>\n\nOptions:\n  -r, --reason <REASON>\n";

    fn check(command: &str) -> Option<String> {
        defect(command, &mut |path| {
            let text = match path.join(" ").as_str() {
                "harvest" => ROOT,
                "harvest policy" => POLICY,
                "harvest policy support show" => SHOW,
                "harvest task" => TASK,
                "harvest cancel" => CANCEL,
                _ => return Ok(None),
            };
            parse_help(text).map(Some)
        })
        .unwrap()
    }

    #[test]
    fn a_known_command_passes() {
        for command in [
            "harvest cancel <id> --reason x",
            "harvest cancel <id> --base-url=http://x # --not-a-flag",
            "harvest policy support show --raw",
            "harvest task clean --confirm",
            "harvest --base-url http://x cancel <id> --reason x",
            "harvest -b http://x cancel <id>",
            "harvest --base-url",
            "harvest --base-url=http://x policy support show",
            "harvest cancel --rea-*",
            "harvest cancel x -- --other",
        ] {
            assert_eq!(check(command), None, "{command}");
        }
    }

    #[test]
    fn an_unknown_command_or_flag_fails() {
        assert_eq!(
            check("harvest cancel <id> --dry-run").as_deref(),
            Some("`harvest cancel` has no flag `--dry-run`")
        );
        assert_eq!(
            check("harvest stop <id>").as_deref(),
            Some("no command `harvest stop`")
        );
        assert!(check("harvest policy support drop").is_some());
        for command in [
            "harvest --base-url http://x stop",
            "harvest --base-url=http://x stop",
            "harvest -b http://x stop",
            "harvest --base-url http://x cancel <id> --dry-run",
            "harvest --nope cancel <id>",
        ] {
            assert!(check(command).is_some(), "{command}");
        }
        assert!(check("harvest policy support show --reason").is_some());
    }

    #[test]
    fn reads_shell_and_inline_commands() {
        let text = "Run `autumn dev`, autumn is nice.\n```sh\nX=1 autumn migrate \\\n  --wait 60 && autumn seed\n$ harvest dlq list | jq .\n```\n";
        let found = commands(text).unwrap();
        let shown: Vec<(usize, &str)> = found.iter().map(|(n, c)| (*n, c.trim())).collect();
        assert_eq!(
            shown,
            [
                (1, "autumn dev"),
                (3, "autumn migrate    --wait 60"),
                (3, "autumn seed"),
                (5, "harvest dlq list"),
            ]
        );
    }
}
