//! External programs (`ImageMagick`, exiftool, libjpeg-turbo, `OpenJPEG`, ...) are used only to compare our output with
//! theirs. A plain `cargo test` never starts one: `command` then names a program that does not exist, which every
//! caller already treats as "tool not installed". `just external-tests` sets `IMAGIA_EXTERNAL_TESTS=1`; a missing tool
//! is then an error, so CI cannot silently skip a comparison.
use std::{path::Path, process::Command};

pub const SWITCH: &str = "IMAGIA_EXTERNAL_TESTS";

pub fn enabled() -> bool {
    std::env::var_os(SWITCH).is_some_and(|v| v != "0" && !v.is_empty())
}

fn installed(tool: &str) -> bool {
    if Path::new(tool).components().count() > 1 {
        return Path::new(tool).exists();
    }
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(tool).is_file()))
}

/// A command for `tool`, or one that cannot be started when external tests are off.
#[allow(dead_code, reason = "which tests use it depends on the enabled features")]
pub fn command(tool: impl AsRef<std::ffi::OsStr>) -> Command {
    let tool = tool.as_ref();
    if !enabled() {
        return Command::new("imagia-external-tests-are-off");
    }
    let name = tool.to_string_lossy();
    assert!(
        installed(&name),
        "external tool `{name}` is not installed, but {SWITCH} is set (scripts/install_external_tools.sh)"
    );
    Command::new(tool)
}

/// Runs the command and panics with its status and stderr when it does not succeed.
#[allow(dead_code, reason = "which tests use it depends on the enabled features")]
pub fn run_ok(command: &mut Command) {
    let output = command.output().expect("the external program starts");
    assert!(
        output.status.success(),
        "{command:?} failed with {}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}
