use std::process::Command;
use std::sync::LazyLock;

/* CREATE_NO_WINDOW: without it every spawn flashes a console window on
Windows (and available() used to run ffmpeg -version every frame). */
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
fn hide(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(NO_WINDOW);
}

#[cfg(not(windows))]
fn hide(_cmd: &mut Command) {}

static FFMPEG_PRESENT: LazyLock<bool> = LazyLock::new(|| {
    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-version");
    hide(&mut cmd);
    cmd.output()
        .map(|out| out.status.success())
        .unwrap_or(false)
});

pub fn available() -> bool {
    *FFMPEG_PRESENT
}

pub fn run(input: &str, output: &str) -> Result<String, String> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-i", input, output]);
    hide(&mut cmd);
    let out = cmd.output().map_err(|err| format!("ffmpeg: {err}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let tail: String = stderr
            .chars()
            .rev()
            .take(400)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        return Err(format!("ffmpeg failed: {tail}"));
    }
    Ok(output.to_string())
}
