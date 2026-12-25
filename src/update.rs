//! Fetches fresh filter lists with the system's own curl, so the browser carries no HTTP client.

use std::process::Command;

pub fn get(url: &str) -> Result<String, String> {
    // The full path on Windows, so a curl.exe lying next to the browser is never picked up.
    let program = match std::env::var("SystemRoot") {
        Ok(root) if cfg!(windows) => format!("{root}\\System32\\curl.exe"),
        _ => "curl".into(),
    };
    let mut curl = Command::new(program);
    curl.args(["--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--proto-redir", "=https"]);
    curl.args(["--max-time", "60", "--max-filesize", "30000000", "--url", url]);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut curl, 0x0800_0000); // no console window
    let out = curl.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().into());
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    /// Refreshes the lists shipped inside the executable: `cargo test bake -- --ignored`
    #[test]
    #[ignore = "downloads the lists"]
    fn bake() {
        for (name, data) in crate::shield::build(super::get, true).unwrap() {
            println!("{name} {} KB, {} actions", data.len() / 1024, data.windows(9).filter(|w| w == b"\"action\":").count());
            std::fs::write(format!("lists/{name}"), data).unwrap();
        }
    }
}
