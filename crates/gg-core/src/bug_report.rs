//! Help → Report a Bug: the address of gg's bug report form on GitHub, with gg's version,
//! the operating system and git's version filled in.
//!
//! Nothing is sent from here: the browser opens the form, and the user reads, adds to and
//! submits it (or not) there. The form (`.github/ISSUE_TEMPLATE/bug_report.yml`) names its
//! fields `gg`, `os` and `git`; GitHub fills a field from the query parameter of its name.

use url::Url;

/// gg's form for a new issue.
pub const NEW_ISSUE_PAGE: &str = "https://github.com/KhanShaheb34/gg/issues/new";

/// The bug report form's file in `.github/ISSUE_TEMPLATE`.
pub const TEMPLATE: &str = "bug_report.yml";

/// The address of the bug report form with `gg` (gg's version), `system` (see
/// [`system_description`]) and `git` (its version, when it could be read) filled in.
pub fn report_url(gg: &str, system: &str, git: Option<(u32, u32, u32)>) -> String {
    let mut url = Url::parse(NEW_ISSUE_PAGE).expect("a valid address");
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("template", TEMPLATE);
        query.append_pair("gg", gg);
        query.append_pair("os", system);
        if let Some((major, minor, patch)) = git {
            query.append_pair("git", &format!("{major}.{minor}.{patch}"));
        }
    }
    url.into()
}

/// This computer's operating system, its version and processor, as a person would write it:
/// "macOS 15.2 (Apple silicon)", "Ubuntu 24.04.1 LTS (x86_64)", "Windows 11 24H2, build
/// 26100 (x86_64)". Read from the system's own files (the registry on Windows), never by
/// running a program; only the name when the version cannot be read.
pub fn system_description() -> String {
    let arch = std::env::consts::ARCH;
    match std::env::consts::OS {
        "macos" => macos(
            std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist")
                .ok()
                .as_deref(),
            arch,
        ),
        "linux" => linux(
            std::fs::read_to_string("/etc/os-release")
                .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
                .ok()
                .as_deref(),
            arch,
        ),
        "windows" => {
            let (build, release) = windows_version();
            windows(build.as_deref(), release.as_deref(), arch)
        }
        other => format!("{other} ({arch})"),
    }
}

/// macOS from `SystemVersion.plist`'s `ProductVersion`; the processor as Apple names it.
fn macos(plist: Option<&str>, arch: &str) -> String {
    let processor = match arch {
        "aarch64" => "Apple silicon",
        "x86_64" => "Intel",
        other => other,
    };
    match plist.and_then(|text| plist_string(text, "ProductVersion")) {
        Some(version) => format!("macOS {version} ({processor})"),
        None => format!("macOS ({processor})"),
    }
}

/// The `<string>` that follows `<key>{key}</key>` in a property list.
fn plist_string(plist: &str, key: &str) -> Option<String> {
    let after = &plist[plist.find(&format!("<key>{key}</key>"))?..];
    let start = after.find("<string>")? + "<string>".len();
    let end = start + after[start..].find("</string>")?;
    let value = after[start..end].trim();
    (!value.is_empty() && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '.'))
        .then(|| value.to_owned())
}

/// Linux from `os-release`'s `PRETTY_NAME` (else `NAME` and `VERSION_ID`).
fn linux(os_release: Option<&str>, arch: &str) -> String {
    let field = |name: &str| {
        os_release?.lines().find_map(|line| {
            let value = line.strip_prefix(name)?.strip_prefix('=')?.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
                .unwrap_or(value)
                .trim();
            (!value.is_empty()).then(|| value.to_owned())
        })
    };
    let name = field("PRETTY_NAME").or_else(|| match (field("NAME"), field("VERSION_ID")) {
        (Some(name), Some(version)) => Some(format!("{name} {version}")),
        (name, _) => name,
    });
    let name = name.filter(|n| n.chars().count() <= 80 && !n.chars().any(char::is_control));
    format!("{} ({arch})", name.as_deref().unwrap_or("Linux"))
}

/// Windows from the registry's build number and release ("24H2"): build 22000 and later is
/// Windows 11, whose registry still says "Windows 10" in its product name.
fn windows(build: Option<&str>, release: Option<&str>, arch: &str) -> String {
    let build = build.and_then(|b| b.trim().parse::<u32>().ok());
    let release = release
        .map(str::trim)
        .filter(|r| !r.is_empty() && r.len() <= 8 && r.chars().all(|c| c.is_ascii_alphanumeric()));
    match (build, release) {
        (Some(build), release) => {
            let name = if build >= 22000 {
                "Windows 11"
            } else {
                "Windows 10"
            };
            match release {
                Some(release) => format!("{name} {release}, build {build} ({arch})"),
                None => format!("{name}, build {build} ({arch})"),
            }
        }
        (None, _) => format!("Windows ({arch})"),
    }
}

/// `CurrentBuild` and `DisplayVersion` (else `ReleaseId`) of
/// `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion`, as far as they can be read.
#[cfg(windows)]
fn windows_version() -> (Option<String>, Option<String>) {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }
    let key = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let read = |name: &str| -> Option<String> {
        let name = wide(name);
        let mut buf = [0u16; 64];
        let mut size = u32::try_from(std::mem::size_of_val(&buf)).ok()?;
        // SAFETY: both names end in a NUL; `buf` holds `size` bytes, which the call writes
        // at most (it fails with ERROR_MORE_DATA rather than write more) and then sets to
        // the bytes written, the NUL included.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != 0 {
            return None;
        }
        let units = (size as usize / 2).min(buf.len());
        let text = String::from_utf16_lossy(&buf[..units]);
        Some(text.trim_end_matches('\0').to_owned())
    };
    (
        read("CurrentBuild"),
        read("DisplayVersion").or_else(|| read("ReleaseId")),
    )
}

#[cfg(not(windows))]
fn windows_version() -> (Option<String>, Option<String>) {
    (None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The form's three fields, by their names in bug_report.yml, encoded as a query; git's
    /// left out when its version could not be read.
    #[test]
    fn the_report_address_fills_in_the_versions() {
        assert_eq!(
            report_url("0.8.2", "macOS 15.2 (Apple silicon)", Some((2, 47, 1))),
            "https://github.com/KhanShaheb34/gg/issues/new?template=bug_report.yml\
             &gg=0.8.2&os=macOS+15.2+%28Apple+silicon%29&git=2.47.1"
        );
        assert_eq!(
            report_url("0.8.2", "Ubuntu 24.04.1 LTS (x86_64)", None),
            "https://github.com/KhanShaheb34/gg/issues/new?template=bug_report.yml\
             &gg=0.8.2&os=Ubuntu+24.04.1+LTS+%28x86_64%29"
        );
        // Nothing in a value can add a parameter of its own.
        let odd = report_url("0.8.2", "Weird&title=x#y", None);
        assert!(odd.ends_with("&os=Weird%26title%3Dx%23y"), "{odd}");
    }

    #[test]
    fn macos_is_read_from_system_version_plist() {
        let plist = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
	<key>BuildID</key>
	<string>4C4A6EB2-0B3F-11EF-A4F5-0A9B8A7F3C21</string>
	<key>ProductBuildVersion</key>
	<string>24C101</string>
	<key>ProductName</key>
	<string>macOS</string>
	<key>ProductVersion</key>
	<string>15.2</string>
</dict>
</plist>"#;
        assert_eq!(macos(Some(plist), "aarch64"), "macOS 15.2 (Apple silicon)");
        assert_eq!(macos(Some(plist), "x86_64"), "macOS 15.2 (Intel)");
        assert_eq!(macos(None, "aarch64"), "macOS (Apple silicon)");
        assert_eq!(macos(Some("<dict></dict>"), "x86_64"), "macOS (Intel)");
        // Only a version is taken from it.
        let odd = "<key>ProductVersion</key><string>15 &amp; more</string>";
        assert_eq!(macos(Some(odd), "aarch64"), "macOS (Apple silicon)");
    }

    #[test]
    fn linux_is_read_from_os_release() {
        let ubuntu = "NAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nID=ubuntu\n";
        assert_eq!(linux(Some(ubuntu), "x86_64"), "Ubuntu 24.04.1 LTS (x86_64)");
        let arch = "NAME='Arch Linux'\nID=arch\n";
        assert_eq!(linux(Some(arch), "x86_64"), "Arch Linux (x86_64)");
        let fedora = "NAME=Fedora\nVERSION_ID=41\n";
        assert_eq!(linux(Some(fedora), "aarch64"), "Fedora 41 (aarch64)");
        assert_eq!(linux(None, "x86_64"), "Linux (x86_64)");
        assert_eq!(
            linux(Some("PRETTY_NAME=\"\"\n"), "x86_64"),
            "Linux (x86_64)"
        );
        // PRETTY_NAME_EXTRA is another field.
        assert_eq!(
            linux(Some("PRETTY_NAME_EXTRA=x\n"), "x86_64"),
            "Linux (x86_64)"
        );
    }

    #[test]
    fn windows_11_is_told_by_its_build() {
        assert_eq!(
            windows(Some("26100"), Some("24H2"), "x86_64"),
            "Windows 11 24H2, build 26100 (x86_64)"
        );
        assert_eq!(
            windows(Some("19045"), Some("22H2"), "x86_64"),
            "Windows 10 22H2, build 19045 (x86_64)"
        );
        assert_eq!(
            windows(Some("22631"), None, "aarch64"),
            "Windows 11, build 22631 (aarch64)"
        );
        assert_eq!(windows(None, Some("24H2"), "x86_64"), "Windows (x86_64)");
        assert_eq!(windows(Some("abc"), None, "x86_64"), "Windows (x86_64)");
    }

    /// What this computer says: its system's name, never empty.
    #[test]
    fn this_computer_is_described() {
        let said = system_description();
        let name = match std::env::consts::OS {
            "macos" => "macOS",
            "windows" => "Windows",
            _ => "",
        };
        assert!(said.starts_with(name) && said.ends_with(')'), "{said}");
        assert!(said.len() > 3, "{said}");
    }
}
