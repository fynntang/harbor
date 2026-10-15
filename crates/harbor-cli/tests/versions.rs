use harbor_core::{fsutil, AppInfo, Store};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::process::{Command, Output};

struct Fixture {
    _temp: tempfile::TempDir,
    store: Store,
    app: PathBuf,
    marker: PathBuf,
    #[cfg(target_os = "macos")]
    cli: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let home = base.join("home");
        let root = home.join("Harbor");
        fsutil::private_dir(&root.join("profiles")).unwrap();
        let app = base.join("ChatGPT Work.app");
        fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        let marker = home.join("mock-started");
        let executable = app.join("Contents/MacOS/ChatGPT");
        fs::write(&executable, "#!/bin/sh\n: > mock-started\nexit 0\n").unwrap();
        fs::set_permissions(executable, fs::Permissions::from_mode(0o700)).unwrap();
        #[cfg(target_os = "macos")]
        let cli = {
            // Keep launchd's executable stable while other tests or builds use
            // target/debug/harbor, and give this synthetic copy a fresh signature.
            let copy = base.join("harbor");
            fs::copy(env!("CARGO_BIN_EXE_harbor"), &copy).unwrap();
            let signed = Command::new("/usr/bin/codesign")
                .args(["--force", "--sign", "-"])
                .arg(&copy)
                .output()
                .unwrap();
            assert!(
                signed.status.success(),
                "{}",
                String::from_utf8_lossy(&signed.stderr)
            );
            copy
        };
        let fixture = Self {
            _temp: temp,
            store: Store { root, home },
            app,
            marker,
            #[cfg(target_os = "macos")]
            cli,
        };
        fixture.write_plist("1.0", "100");
        fixture
    }

    fn write_plist(&self, version: &str, build: &str) {
        let mut dict = plist::Dictionary::new();
        for (key, value) in [
            ("CFBundleExecutable", "ChatGPT"),
            ("CFBundleIdentifier", "dev.harbor.test.work"),
            ("CFBundleShortVersionString", version),
            ("CFBundleVersion", build),
            ("CrProductDirName", "dev.harbor.test.work"),
        ] {
            dict.insert(key.into(), plist::Value::String(value.into()));
        }
        plist::Value::Dictionary(dict)
            .to_file_xml(self.plist())
            .unwrap();
    }

    fn plist(&self) -> PathBuf {
        self.app.join("Contents/Info.plist")
    }

    fn manifest(&self) -> PathBuf {
        self.store.profile_dir("work").unwrap().join("profile.json")
    }

    #[cfg(target_os = "macos")]
    fn start(&self, accept_version_change: bool) -> Output {
        let mut command = Command::new(&self.cli);
        command
            .env("HOME", &self.store.home)
            .arg("--root")
            .arg(&self.store.root)
            .args(["start", "work"]);
        if accept_version_change {
            command.arg("--accept-version-change");
        }
        command.output().unwrap()
    }

    #[cfg(target_os = "macos")]
    fn start_error(&self, accept_version_change: bool) -> String {
        let output = self.start(accept_version_change);
        assert!(!output.status.success());
        String::from_utf8(output.stderr).unwrap()
    }
}

#[test]
fn registration_records_short_version_and_build_number() {
    let f = Fixture::new();
    f.store.create("work", &f.app, None, vec![]).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&fs::read(f.manifest()).unwrap()).unwrap();
    assert_eq!(json["registered_app_version"], "1.0");
    assert_eq!(json["registered_app_build_version"], "100");
    assert!(!f.marker.exists());
}

#[test]
fn missing_or_invalid_versions_are_rejected_before_registration() {
    for key in ["CFBundleShortVersionString", "CFBundleVersion"] {
        for invalid in [
            None,
            Some(plist::Value::String(String::new())),
            Some(plist::Value::String("  ".into())),
            Some(plist::Value::Integer(100.into())),
        ] {
            let f = Fixture::new();
            let mut plist = plist::Value::from_file(f.plist()).unwrap();
            let dict = plist.as_dictionary_mut().unwrap();
            match invalid {
                Some(value) => {
                    dict.insert(key.into(), value);
                }
                None => {
                    dict.remove(key);
                }
            }
            plist.to_file_xml(f.plist()).unwrap();
            let error = AppInfo::inspect(&f.app).unwrap_err().to_string();
            assert!(error.contains(key), "{error}");
            assert!(f.store.create("work", &f.app, None, vec![]).is_err());
            assert!(!f.store.profile_dir("work").unwrap().exists());
            assert!(!f.marker.exists());
        }
    }
}

#[cfg(target_os = "macos")]
fn assert_mock_started(f: &Fixture, accept_version_change: bool) {
    // An intentional early exit proves that the real launch path reached this
    // test-owned executable. The CLI must provide launchd's hidden exec entry;
    // launchd owns and reaps the mock process rather than this test harness.
    let error = f.start_error(accept_version_change);
    let log = fs::read_to_string(f.store.log_path("work").unwrap()).unwrap_or_default();
    assert!(
        error.contains("App exited during startup"),
        "{error}\nSynthetic launch log: {log}"
    );
    assert!(
        f.marker.exists(),
        "Mock marker missing; {error}\nSynthetic launch log: {log}"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn matching_versions_reach_the_mock_executable() {
    let f = Fixture::new();
    f.store.create("work", &f.app, None, vec![]).unwrap();
    assert_mock_started(&f, false);
}

#[cfg(target_os = "macos")]
#[test]
fn short_version_or_build_change_requires_explicit_acceptance() {
    for (version, build) in [("1.1", "100"), ("1.0", "101")] {
        let f = Fixture::new();
        f.store.create("work", &f.app, None, vec![]).unwrap();
        let before = fs::read(f.manifest()).unwrap();
        f.write_plist(version, build);
        let error = f.start_error(false);
        assert!(error.contains("App version changed"), "{error}");
        assert!(!f.marker.exists());
        assert_mock_started(&f, true);
        assert_eq!(fs::read(f.manifest()).unwrap(), before);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn legacy_profile_loads_but_requires_explicit_version_acceptance() {
    let f = Fixture::new();
    f.store.create("work", &f.app, None, vec![]).unwrap();
    let mut json: serde_json::Value =
        serde_json::from_slice(&fs::read(f.manifest()).unwrap()).unwrap();
    json.as_object_mut()
        .unwrap()
        .remove("registered_app_build_version");
    fs::write(f.manifest(), serde_json::to_vec_pretty(&json).unwrap()).unwrap();
    let before = fs::read(f.manifest()).unwrap();
    assert!(f.store.load("work").is_ok());
    let error = f.start_error(false);
    assert!(error.contains("build number"), "{error}");
    assert!(!f.marker.exists());
    assert_mock_started(&f, true);
    assert_eq!(fs::read(f.manifest()).unwrap(), before);
}

#[cfg(target_os = "macos")]
#[test]
fn acceptance_does_not_bypass_invalid_current_versions_or_changed_identity() {
    for field in [
        "CFBundleVersion",
        "CFBundleShortVersionString",
        "CFBundleIdentifier",
    ] {
        let f = Fixture::new();
        f.store.create("work", &f.app, None, vec![]).unwrap();
        let mut plist = plist::Value::from_file(f.plist()).unwrap();
        let dict = plist.as_dictionary_mut().unwrap();
        if field == "CFBundleIdentifier" {
            dict.insert(
                field.into(),
                plist::Value::String("dev.harbor.test.replaced".into()),
            );
        } else {
            dict.remove(field);
        }
        plist.to_file_xml(f.plist()).unwrap();
        let error = f.start_error(true);
        if field == "CFBundleIdentifier" {
            assert!(error.contains("App identity changed"), "{error}");
        } else {
            assert!(error.contains(field), "{error}");
        }
        assert!(!f.marker.exists());
    }
}
