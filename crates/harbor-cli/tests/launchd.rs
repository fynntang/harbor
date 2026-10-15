#![cfg(target_os = "macos")]
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const PROBE: &str = r#"
#import <AppKit/AppKit.h>
#import <dlfcn.h>
#import <unistd.h>
extern int proc_pidinfo(int, int, uint64_t, void *, int);
@interface Delegate : NSObject <NSApplicationDelegate>
@end
@implementation Delegate
- (void)applicationDidFinishLaunching:(NSNotification *)note {
    NSDictionary *env = NSProcessInfo.processInfo.environment;
    uint64_t coalitions[5] = {0};
    // Diagnostic-only XNU proc_pidcoalitioninfo; never used in Harbor's launch path.
    int count = proc_pidinfo(getpid(), 20, 0, coalitions, sizeof(coalitions));
    pid_t (*responsible)(pid_t) = dlsym(RTLD_DEFAULT, "responsibility_get_pid_responsible_for_pid");
    NSDictionary *report = @{
        @"pid": @(getpid()), @"ppid": @(getppid()), @"sid": @(getsid(0)),
        @"responsible": @(responsible ? responsible(getpid()) : -1),
        @"coalition": @(count == sizeof(coalitions) ? coalitions[0] : 0),
        @"cwd": NSFileManager.defaultManager.currentDirectoryPath,
        @"argv": NSProcessInfo.processInfo.arguments,
        @"codex": env[@"CODEX_HOME"] ?: @"", @"gui": env[@"CODEX_ELECTRON_USER_DATA_PATH"] ?: @"",
        @"allowed": env[@"PROBE_ALLOWED"] ?: @"", @"forbidden_present": env[@"PROBE_NOT_FORWARDED"] != nil ? @YES : @NO,
        @"stdin_is_tty": isatty(0) ? @YES : @NO
    };
    NSData *data = [NSJSONSerialization dataWithJSONObject:report options:0 error:nil];
    [data writeToFile:env[@"PROBE_REPORT"] atomically:YES];
    puts("probe-out"); fflush(stdout);
    fputs("probe-err\n", stderr); fflush(stderr);
    [NSTimer scheduledTimerWithTimeInterval:8 repeats:NO block:^(NSTimer *timer) { [NSApp terminate:nil]; }];
}
@end
int main(void) { @autoreleasepool {
    NSApplication *app = NSApplication.sharedApplication;
    [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
    Delegate *delegate = [Delegate new]; app.delegate = delegate; [app run];
} return 0; }
"#;

fn cli(root: &Path) -> Command {
    let mut command = Command::new(root.parent().unwrap().join("harbor"));
    command.args(["--json", "--root"]).arg(root);
    command
}

#[test]
fn launchd_preserves_routing_and_cwd_with_independent_resource_accounting() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let launcher = base.join("harbor");
    fs::copy(env!("CARGO_BIN_EXE_harbor"), &launcher).unwrap();
    assert!(Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-"])
        .arg(&launcher)
        .status()
        .unwrap()
        .success());
    let app = base.join("ChatGPT Fixture.app");
    let executable = app.join("Contents/MacOS/ChatGPT");
    fs::create_dir_all(executable.parent().unwrap()).unwrap();
    let source = base.join("probe.m");
    fs::write(&source, PROBE).unwrap();
    assert!(Command::new("/usr/bin/clang")
        .arg(&source)
        .args(["-framework", "AppKit", "-lproc", "-o"])
        .arg(&executable)
        .status()
        .unwrap()
        .success());
    let mut info = plist::Dictionary::new();
    for (key, value) in [
        ("CFBundleExecutable", "ChatGPT"),
        ("CFBundleIdentifier", "dev.harbor.launch-fixture"),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", "1.0"),
        ("CFBundleVersion", "1"),
        ("CrProductDirName", "dev.harbor.launch-fixture"),
    ] {
        info.insert(key.into(), value.into());
    }
    plist::Value::Dictionary(info)
        .to_file_xml(app.join("Contents/Info.plist"))
        .unwrap();
    assert!(Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-"])
        .arg(&app)
        .status()
        .unwrap()
        .success());
    let cwd = base.join("working 中文 (fixture)");
    fs::create_dir(&cwd).unwrap();
    let root = base.join("registry");
    let report = base.join("report.json");
    let created = Command::new(&launcher)
        .arg("--root")
        .arg(&root)
        .args(["create", "probe", "--app"])
        .arg(&app)
        .arg("--cwd")
        .arg(&cwd)
        .args(["--pass-env", "PROBE_REPORT", "--pass-env", "PROBE_ALLOWED"])
        .output()
        .unwrap();
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let profile: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("profiles/probe/profile.json")).unwrap())
            .unwrap();
    let log = root.join("profiles/probe/launch.log");
    fs::write(&log, "preserved-before-launch\n").unwrap();
    let started = cli(&root)
        .args(["start", "probe"])
        .env("PROBE_REPORT", &report)
        .env("PROBE_ALLOWED", "synthetic-only")
        .env("PROBE_NOT_FORWARDED", "synthetic-only")
        .output()
        .unwrap();
    assert!(
        started.status.success(),
        "{}",
        format!(
            "{} log={}",
            String::from_utf8_lossy(&started.stdout),
            fs::read_to_string(&log).unwrap_or_default()
        )
    );
    let started: serde_json::Value = serde_json::from_slice(&started.stdout).unwrap();
    let data: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(data["pid"], started["data"]["pid"]);
    assert_eq!(data["pid"], data["responsible"]);
    assert_ne!(data["coalition"], 0);
    unsafe extern "C" {
        fn proc_pidinfo(
            pid: libc::pid_t,
            flavor: i32,
            arg: u64,
            buffer: *mut libc::c_void,
            size: i32,
        ) -> i32;
    }
    let mut own = [0_u64; 5];
    // Diagnostic-only resource accounting; no private API is used by the product.
    assert_eq!(
        unsafe {
            proc_pidinfo(
                std::process::id() as libc::pid_t,
                20,
                0,
                own.as_mut_ptr().cast(),
                40,
            )
        },
        40
    );
    assert_ne!(data["coalition"].as_u64().unwrap(), own[0]);
    let jobs = Command::new("/bin/launchctl").arg("list").output().unwrap();
    let pid_text = data["pid"].to_string();
    let jobs = String::from_utf8(jobs.stdout).unwrap();
    let label = jobs
        .lines()
        .find_map(|line| {
            let parts: Vec<_> = line.split_whitespace().collect();
            (parts.len() == 3
                && parts[0] == pid_text
                && parts[2].starts_with("local.harbor.launch."))
            .then(|| parts[2].to_string())
        })
        .expect("Running fixture must have its own one-shot launch job");
    assert_eq!(data["cwd"], cwd.to_str().unwrap());
    assert_eq!(data["codex"], profile["codex_home"]);
    assert_eq!(data["gui"], profile["gui_home"]);
    assert_eq!(data["allowed"], "synthetic-only");
    assert_eq!(data["forbidden_present"], false);
    assert_eq!(data["stdin_is_tty"], false);
    assert_eq!(data["argv"].as_array().unwrap().len(), 2);
    assert_eq!(
        data["argv"][1],
        format!("--user-data-dir={}", profile["gui_home"].as_str().unwrap())
    );
    let text = fs::read_to_string(&log).unwrap();
    assert!(
        text.contains("preserved-before-launch")
            && text.contains("probe-out")
            && text.contains("probe-err")
    );
    let duplicate = cli(&root).args(["start", "probe"]).output().unwrap();
    assert!(duplicate.status.success());
    let duplicate: serde_json::Value = serde_json::from_slice(&duplicate.stdout).unwrap();
    assert_eq!(duplicate["data"]["state"], "already_running");
    assert_eq!(duplicate["data"]["pid"], data["pid"]);
    let pid = data["pid"].as_u64().unwrap() as libc::pid_t;
    let deadline = Instant::now() + Duration::from_secs(10);
    // Only observe our short-lived fixture; it quits normally and needs no termination signal.
    while unsafe { libc::kill(pid, 0) } == 0 {
        assert!(Instant::now() < deadline, "Fixture failed to exit normally");
        std::thread::sleep(Duration::from_millis(100));
    }
    let jobs = Command::new("/bin/launchctl").arg("list").output().unwrap();
    assert!(!String::from_utf8(jobs.stdout)
        .unwrap()
        .lines()
        .any(|line| line.split_whitespace().last() == Some(&label)));
}
