use serde::Deserialize;
use std::{
    collections::BTreeMap,
    env,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

const CONFIG_PATH: &str = "/etc/mullvad-vpn/selective-applications.json";
const LAUNCHER_NAME: &str = "mullvad-selective-launcher";
#[cfg(target_os = "linux")]
const HOST_NAMESPACE_PATH: &str = "/run/mullvad-reloaded/host-netns";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    applications: BTreeMap<String, Application>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Application {
    executable: PathBuf,
    #[serde(default)]
    fixed_arguments: Vec<String>,
    #[serde(default)]
    allow_no_vpn: bool,
}

struct Request {
    no_vpn: bool,
    arguments: Vec<OsString>,
}

fn parse_arguments(arguments: impl IntoIterator<Item = OsString>) -> Result<Request, &'static str> {
    let mut result = Request {
        no_vpn: false,
        arguments: Vec::new(),
    };
    let mut parse_controls = true;
    for argument in arguments {
        if parse_controls && argument == "--" {
            parse_controls = false;
        } else if parse_controls && argument == "--no-vpn" {
            if result.no_vpn {
                return Err("--no-vpn may only be specified once");
            }
            result.no_vpn = true;
        } else {
            result.arguments.push(argument);
        }
    }
    Ok(result)
}

fn application<'a>(config: &'a Config, name: &OsStr) -> Result<&'a Application, &'static str> {
    let name = name.to_str().ok_or("invocation name must be UTF-8")?;
    if Path::new(name).file_name() != Some(OsStr::new(name)) || name == LAUNCHER_NAME {
        return Err("invalid application identity");
    }
    let application = config
        .applications
        .get(name)
        .ok_or("invocation is not registered")?;
    if !application.executable.is_absolute() {
        return Err("the configured executable must be an absolute path");
    }
    if name == "browser-vpn" && application.allow_no_vpn {
        return Err("browser-vpn must require the selective VPN");
    }
    Ok(application)
}

fn local_data_dir() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::home_dir().map(|home| home.join(".local/share")))
        .map(|path| path.join("mullvad-reloaded"))
}

fn local_application(name: &OsStr) -> Option<Application> {
    if name == "browser-vpn" || name == LAUNCHER_NAME || Path::new(name).file_name() != Some(name) {
        return None;
    }
    let local_dir = local_data_dir()?;
    let executable = local_dir.join("targets").join(name);
    executable.is_file().then_some(Application {
        executable,
        fixed_arguments: Vec::new(),
        allow_no_vpn: local_dir.join("allow-no-vpn").join(name).is_file(),
    })
}

fn run() -> Result<(), String> {
    let mut arguments = env::args_os();
    let invocation = arguments.next().ok_or("missing invocation name")?;
    let basename = Path::new(&invocation)
        .file_name()
        .ok_or("invalid invocation name")?;
    let name = if basename == LAUNCHER_NAME {
        arguments.next().ok_or("missing application identity")?
    } else {
        basename.to_owned()
    };
    let request = parse_arguments(arguments).map_err(str::to_owned)?;
    let config;
    let local = local_application(&name);
    let app = if let Some(ref local) = local {
        local
    } else {
        let private_browser_config = local_data_dir()
            .filter(|_| name == "browser-vpn")
            .map(|directory| directory.join("browser.json"))
            .filter(|path| path.is_file());
        let path = private_browser_config
            .as_deref()
            .unwrap_or_else(|| Path::new(CONFIG_PATH));
        let data = std::fs::read(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        config = serde_json::from_slice(&data)
            .map_err(|error| format!("invalid application configuration: {error}"))?;
        application(&config, &name).map_err(str::to_owned)?
    };
    if request.no_vpn && !app.allow_no_vpn {
        return Err("this application does not permit --no-vpn".into());
    }

    if request.no_vpn {
        launch_under_host_policy(app, request.arguments)
    } else {
        Err("selective launch is unavailable until the isolated tunnel is ready".into())
    }
}

#[cfg(target_os = "linux")]
fn launch_under_host_policy(app: &Application, arguments: Vec<OsString>) -> Result<(), String> {
    use std::{
        fs,
        os::unix::{fs::MetadataExt, process::CommandExt},
        process::Command,
    };

    let marker = Path::new(HOST_NAMESPACE_PATH);
    let directory = fs::symlink_metadata(marker.parent().unwrap())
        .map_err(|error| format!("cannot verify the host namespace: {error}"))?;
    if !directory.is_dir() || directory.uid() != 0 || directory.mode() & 0o022 != 0 {
        return Err("untrusted host namespace directory".into());
    }
    let metadata = fs::symlink_metadata(marker)
        .map_err(|error| format!("cannot verify the host namespace: {error}"))?;
    if !metadata.is_file() || metadata.uid() != 0 || metadata.mode() & 0o022 != 0 {
        return Err("untrusted host namespace marker".into());
    }
    let expected = fs::read_to_string(marker)
        .map_err(|error| format!("cannot read the host namespace: {error}"))?;
    let actual = fs::metadata("/proc/self/ns/net")
        .map_err(|error| format!("cannot read the caller's namespace: {error}"))?;
    if expected.trim_end() != format!("{}:{}", actual.dev(), actual.ino()) {
        return Err("--no-vpn requires the host network namespace".into());
    }

    let current = fs::metadata("/proc/self/exe")
        .map_err(|error| format!("cannot identify the launcher: {error}"))?;
    let target = fs::metadata(&app.executable)
        .map_err(|error| format!("cannot inspect {}: {error}", app.executable.display()))?;
    if (current.dev(), current.ino()) == (target.dev(), target.ino()) {
        return Err("the configured executable points to the launcher".into());
    }

    eprintln!("{LAUNCHER_NAME}: explicit bypass, Standard host policy applies");
    let error = Command::new(&app.executable)
        .args(&app.fixed_arguments)
        .args(arguments)
        .exec();
    Err(format!(
        "cannot execute {}: {error}",
        app.executable.display()
    ))
}

#[cfg(not(target_os = "linux"))]
fn launch_under_host_policy(_: &Application, _: Vec<OsString>) -> Result<(), String> {
    Err("host launch requires Linux namespace verification".into())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{LAUNCHER_NAME}: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separator_keeps_application_arguments_and_duplicate_control_is_rejected() {
        let parsed = parse_arguments(["--no-vpn", "--", "--no-vpn"].map(OsString::from)).unwrap();
        assert!(parsed.no_vpn);
        assert_eq!(parsed.arguments, [OsString::from("--no-vpn")]);
        assert!(parse_arguments(["--no-vpn", "--no-vpn"].map(OsString::from)).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn preserves_non_utf8_arguments() {
        use std::os::unix::ffi::OsStringExt;
        let argument = OsString::from_vec(vec![0xff]);
        let parsed = parse_arguments([argument.clone()]).unwrap();
        assert_eq!(parsed.arguments, [argument]);
    }

    #[test]
    fn requires_registered_absolute_executable() {
        let config: Config =
            serde_json::from_str(r#"{"applications":{"tool":{"executable":"relative"}}}"#).unwrap();
        assert!(application(&config, OsStr::new("tool")).is_err());
        assert!(application(&config, OsStr::new("missing")).is_err());
    }

    #[test]
    fn rejects_path_identities_and_browser_bypass_registrations() {
        let config: Config = serde_json::from_str(
            r#"{"applications":{
                "some/tool":{"executable":"/usr/bin/tool"},
                "browser-vpn":{"executable":"/usr/bin/example-browser","allow_no_vpn":true}
            }}"#,
        )
        .unwrap();
        assert!(application(&config, OsStr::new("some/tool")).is_err());
        assert!(application(&config, OsStr::new("browser-vpn")).is_err());
    }
}
