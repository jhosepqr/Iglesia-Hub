use std::{
    ffi::OsString,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[cfg(any(windows, target_os = "macos"))]
use std::path::PathBuf;

use hayro::hayro_syntax::Pdf;

use super::{DocumentError, read_pdf};

const CONVERT_TIMEOUT: Duration = Duration::from_secs(90);

pub(crate) fn convert(source: &Path) -> Result<Pdf, DocumentError> {
    let temporary = tempfile::tempdir()?;
    let profile_dir = temporary.path().join("perfil");
    let user_dir = profile_dir.join("user");
    std::fs::create_dir_all(&user_dir)?;
    // An isolated profile with no trusted macro locations is used for the conversion.
    std::fs::write(
        user_dir.join("registrymodifications.xcu"),
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
            "<oor:items xmlns:oor=\"http://openoffice.org/2001/registry\">",
            "<item oor:path=\"/org.openoffice.Office.Common/Security/Scripting\">",
            "<prop oor:name=\"MacroSecurityLevel\" oor:op=\"fuse\"><value>3</value></prop>",
            "</item></oor:items>"
        ),
    )?;
    let profile =
        url::Url::from_directory_path(profile_dir).map_err(|_| DocumentError::Conversion)?;
    let mut command = Command::new(converter());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut process = command
        .arg(format!("-env:UserInstallation={profile}"))
        .args([
            "--headless",
            "--nologo",
            "--norestore",
            "--convert-to",
            "pdf",
            "--outdir",
        ])
        .arg(temporary.path())
        .arg(source)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => DocumentError::ConverterMissing,
            _ => DocumentError::Io(error),
        })?;
    let deadline = Instant::now() + CONVERT_TIMEOUT;
    loop {
        match process.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err(DocumentError::Conversion),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(25)),
            result => {
                let _ = process.kill();
                let _ = process.wait();
                return Err(match result {
                    Err(error) => DocumentError::Io(error),
                    _ => DocumentError::ConverterTimeout,
                });
            }
        }
    }
    let name = source.file_stem().ok_or(DocumentError::Conversion)?;
    let mut pdf_name = name.to_os_string();
    pdf_name.push(".pdf");
    let output = temporary.path().join(pdf_name);
    if !output.is_file() {
        return Err(DocumentError::Conversion);
    }
    read_pdf(&output)
}

fn converter() -> OsString {
    if let Some(path) = std::env::var_os("IH_SOFFICE") {
        return path;
    }
    #[cfg(windows)]
    for root in ["ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
    {
        let path = PathBuf::from(root).join("LibreOffice/program/soffice.exe");
        if path.is_absolute() && path.is_file() {
            return path.into_os_string();
        }
    }
    #[cfg(target_os = "macos")]
    {
        let path = PathBuf::from("/Applications/LibreOffice.app/Contents/MacOS/soffice");
        if path.is_file() {
            return path.into_os_string();
        }
    }
    OsString::from("soffice")
}
