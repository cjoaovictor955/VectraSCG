//! Executável de teste isolado. Nunca distribuído com o aplicativo.
use std::{env, fs, io::{Read, Write}, thread, time::Duration};

fn main() {
    let executable = env::current_exe().unwrap();
    let dir = executable.parent().unwrap();
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--workspace-fail") {
        println!("assertion failed: fixture");
        eprintln!("test failed");
        std::process::exit(101);
    }
    if args.first().is_some_and(|a| a == "--inherit-output") {
        let _child = std::process::Command::new(&executable)
            .arg("--sleep")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .spawn().unwrap();
        return;
    }
    if args.first().is_some_and(|a| a == "--sleep") {
        thread::sleep(Duration::from_secs(5));
        return;
    }
    if args.first().is_some_and(|a| a == "--fail") {
        eprintln!("autorização recusada pelo dispositivo de teste");
        std::process::exit(7);
    }
    if args.first().is_some_and(|a| a == "--large-output") {
        let bytes = vec![b'x'; 300 * 1024];
        std::io::stdout().write_all(&bytes).unwrap();
        std::io::stderr().write_all(&bytes).unwrap();
        return;
    }
    if executable.file_stem().unwrap() == "scrcpy" {
        fs::write(dir.join("scrcpy-args.txt"), args.join("|")).unwrap();
        if args.iter().any(|arg| arg == "--print-fps") {
            println!("INFO: 49 fps (+2 frames skipped)");
        }
        let mut size = String::new();
        for _ in 0..1500 {
            let next = fs::read_to_string(dir.join("frame-size.txt")).unwrap_or_else(|_| "496x1080".into());
            if next != size {
                eprintln!("INFO: Texture: {next}");
                size = next;
            }
            thread::sleep(Duration::from_millis(20));
        }
    } else if args.first().is_some_and(|a| a == "devices") {
        if dir.join("scan-fail").exists() { eprintln!("fixture: discovery unavailable"); std::process::exit(1); }
        println!("List of devices attached");
        if dir.join("scan-empty").exists() { return; }
        if !dir.join("disconnected").exists() {
            let state = if dir.join("unauthorized").exists() { "unauthorized" } else { "device" };
            println!("VECTRA-TEST {state} usb:1 model:Android_de_teste transport_id:1");
        }
        if !dir.join("network-offline").exists() {
            if let Ok(serial) = fs::read_to_string(dir.join("network-serial.txt")) { println!("{serial} device model:Android_rede transport_id:2"); }
        }
    } else if args.first().is_some_and(|a| a == "pair") {
        let mut input = String::new();
        std::io::stdin().read_to_string(&mut input).unwrap();
        fs::write(dir.join("pair-args.txt"), args.join("|")).unwrap();
        if let Ok(response) = fs::read_to_string(dir.join("pair-response.txt")) { println!("{response}"); }
        else if dir.join("pair-fail").exists() { println!("pair failed: {}", input.trim()); }
        else if input == "012345\n" { println!("Successfully paired to {} [guid=test-device]", args[1]); }
        else { eprintln!("invalid pairing code"); std::process::exit(1); }
    } else if args.first().is_some_and(|a| a == "connect") {
        if dir.join("connect-fail").exists() { println!("failed to connect to {}", args[1]); }
        else { fs::write(dir.join("network-serial.txt"), &args[1]).unwrap(); println!("connected to {}", args[1]); }
    } else if args.first().is_some_and(|a| a == "disconnect") {
        if let Ok(response) = fs::read_to_string(dir.join("disconnect-response.txt")) { println!("{response}"); return; }
        if fs::read_to_string(dir.join("network-serial.txt")).is_ok_and(|s| s == args[1]) { fs::remove_file(dir.join("network-serial.txt")).unwrap(); }
        println!("disconnected {}", args[1]);
    } else if args.iter().any(|a| a == "tcpip") {
        fs::write(dir.join("tcp-enabled"), "").unwrap();
        println!("restarting in TCP mode port: 5555");
    } else if args.iter().any(|a| a == "usb") {
        fs::write(dir.join("tcp-disabled"), "").unwrap();
        println!("restarting in USB mode");
    } else if args.iter().any(|a| a == "get-state") {
        fs::write(dir.join("get-state.log"), args.join("|")).unwrap();
        if dir.join("slow-state-once").exists() {
            fs::remove_file(dir.join("slow-state-once")).unwrap();
            fs::write(dir.join("state-waiting"), "").unwrap();
            thread::sleep(Duration::from_millis(300));
            println!("unauthorized");
            return;
        }
        let network = args.get(1).is_some_and(|s| s.contains(':') || s.contains("._tcp"));
        if dir.join(if network { "network-offline" } else { "disconnected" }).exists() {
            eprintln!("error: device not found");
            std::process::exit(1);
        }
        println!("{}", if dir.join("unauthorized").exists() { "unauthorized" } else { "device" });
    } else if args.iter().any(|a| a == "which") && args.last().is_some_and(|a| a == "hid") {
        println!("/system/bin/hid");
    } else if args.iter().any(|a| a == "test") && args.last().is_some_and(|a| a == "/dev/uhid") {
        if dir.join("hid-denied").exists() { std::process::exit(1); }
    } else if args.iter().any(|a| a == "hid") && args.last().is_some_and(|a| a == "-") {
        let mut script = String::new();
        std::io::stdin().read_to_string(&mut script).unwrap();
        if dir.join("slow-hid").exists() { fs::write(dir.join("hid-running"), "").unwrap(); thread::sleep(Duration::from_secs(5)); }
        fs::write(dir.join("hid.log"), script).unwrap();
    } else if args.iter().any(|a| a == "screencap") {
        std::io::stdout().write_all(&fs::read(dir.join("screenshot.png")).unwrap_or_else(|_|b"invalid image".to_vec())).unwrap();
    } else if args.iter().any(|a| a == "get-devpath") {
        if dir.join("slow-transport").exists() { fs::write(dir.join("transport-waiting"), "").unwrap(); thread::sleep(Duration::from_secs(5)); }
        if args.get(1).is_some_and(|s| s.contains(':') || s.contains("._tcp")) { println!("unknown"); }
        else { println!("{}", fs::read_to_string(dir.join("transport.txt")).unwrap_or_else(|_| "usb:1".into())); }
    } else if let Some(index) = args.iter().position(|a| a == "push") {
        let source = std::path::Path::new(&args[index + 1]);
        let slow = dir.join("push-slow").exists()
            || fs::read_to_string(dir.join("push-slow-file")).is_ok_and(|expected| {
                source.file_name().is_some_and(|name| name == expected.as_str())
            });
        fs::write(dir.join("push-running"), "").unwrap();
        if slow { thread::sleep(Duration::from_secs(5)); }
        if dir.join("push-fail").exists() { eprintln!("fixture: espaço insuficiente"); std::process::exit(1); }
        let destination = dir.join("received").join(args[index + 2].trim_start_matches('/'));
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::copy(source, destination).unwrap();
        let mut log = fs::OpenOptions::new().create(true).append(true).open(dir.join("push.log")).unwrap();
        writeln!(log, "{}", args.join("|")).unwrap();
        println!("1 file pushed");
    } else if args.iter().any(|a| a == "mkdir") {
        let mut log = fs::OpenOptions::new().create(true).append(true).open(dir.join("mkdir.log")).unwrap();
        writeln!(log, "{}", args.join("|")).unwrap();
        if !args.iter().any(|a| a == "-p") && dir.join("mkdir-conflict").exists() { eprintln!("mkdir: File exists"); std::process::exit(1); }
    } else if args.iter().any(|a| a.contains("printf 'manufacturer='")) {
        if dir.join("query-slow").exists() { fs::write(dir.join("query-running"), "").unwrap(); thread::sleep(Duration::from_secs(5)); }
        println!("manufacturer=Vectra\nmodel=Teste\nandroid=15\napi=35");
        if args.iter().any(|a| a.contains("wm size")) {
            println!("Physical size: 1440x3200\nOverride size: 1080x2400");
        }
    } else if args.iter().any(|a| a == "dumpsys") && args.last().is_some_and(|a| a == "battery") {
        println!("level: 72\nscale: 100\ntemperature: 310\nstatus: 2");
    } else if args.last().is_some_and(|a| a == "/proc/meminfo") {
        println!("MemTotal: 8192000 kB\nMemAvailable: 4096000 kB");
    } else if args.iter().any(|a| a == "df") {
        println!("Filesystem 1K-blocks Used Available Use% Mounted on\n/dev/fuse 100000 40000 60000 40% /storage/emulated");
    } else if args.iter().any(|a| a == "query-activities") {
        println!("com.vectra.fixture/.Main\ncom.vectra.other/com.vectra.other.Main$Child");
    } else if args.last().is_some_and(|a| a == "android.settings.HARD_KEYBOARD_SETTINGS") {
        fs::write(dir.join("keyboard-settings.log"), args.join("|")).unwrap();
        println!("Starting: Intent {{ act=android.settings.HARD_KEYBOARD_SETTINGS }}");
    } else if args.iter().any(|a| a == "am") && args.iter().any(|a| a == "start") {
        fs::write(dir.join("launch.log"), args.join("|")).unwrap();
        if dir.join("launch-fail").exists() { println!("Starting: Intent {{ }}\nError: Permission Denial"); }
        else { println!("Starting: Intent {{ }}"); }
    } else if args.iter().any(|a| a == "input") {
        if dir.join("timed-swipe").exists() && args.iter().any(|a| a == "swipe") {
            let ms: u64 = args.last().unwrap().parse().unwrap();
            thread::sleep(Duration::from_millis(ms.min(5000) + 150));
        }
        if dir.join("sdk-denied").exists() {
            eprintln!("java.lang.SecurityException: Injecting input events requires INJECT_EVENTS");
            std::process::exit(255);
        }
        let mut log = fs::OpenOptions::new().create(true).append(true).open(dir.join("input.log")).unwrap();
        writeln!(log, "{}", args.join("|")).unwrap();
    } else {
        println!("fixture-ok");
    }
}
