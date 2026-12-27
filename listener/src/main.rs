//! Hears whatever the speakers play, from any player, and streams it to the visualizer page.
//!
//!   listener [--port N] [--sink NAME] [--root DIR]   serve the page (from DIR instead of this repo) and listen to the speakers
//!   listener --offline                                read raw samples from stdin, print what is heard as JSON lines
//!
//! Samples are 48 kHz stereo 32-bit floats.

mod hearing;
mod levels;
mod musical;
mod rhythm;
mod sections;
mod server;
mod spectrum;

use hearing::{Heard, Hearing};
use server::Windows;
use spectrum::HOP;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::net::TcpListener;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Without an open window for this long, the listener stops.
const LINGER: Duration = Duration::from_secs(20);

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let option = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    if args.iter().any(|a| a == "--offline") {
        let mut out = BufWriter::with_capacity(64 * 1024, std::io::stdout());
        let mut line = String::with_capacity(256);
        return hear(std::io::stdin().lock(), &mut Hearing::new(), |heard| {
            line.clear();
            line.push_str(&heard.to_json());
            line.push('\n');
            let _ = out.write_all(line.as_bytes());
        });
    }
    let root = match option("--root") {
        Some(root) => PathBuf::from(root),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf(),
    }
    .canonicalize()?;
    let port = option("--port").and_then(|p| p.parse().ok()).unwrap_or(0);
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    println!("http://127.0.0.1:{}/style-lab/world.html", listener.local_addr()?.port());
    std::io::stdout().flush()?;
    let windows = Windows::new();
    let (to_page, sink) = (windows.clone(), option("--sink"));
    std::thread::spawn(move || listen_to_speakers(sink, to_page));
    let to_page = windows.clone();
    std::thread::spawn(move || follow_players(to_page));
    let for_server = windows.clone();
    std::thread::spawn(move || server::serve(listener, root, for_server));
    while windows.check() < LINGER {
        std::thread::sleep(Duration::from_secs(1));
    }
    Ok(())
}

/// Records the output of the default speakers. PipeWire moves the recording along when the output changes.
fn listen_to_speakers(sink: Option<String>, windows: Windows) {
    let mut hearing = Hearing::new();
    loop {
        let mut command = Command::new("pw-record");
        // Passive, so listening alone doesn't keep the sound card awake.
        command.args(["-P", "{ stream.capture.sink=true node.passive=true node.name=visualizer media.name=\"Album world\" }"]);
        command.args(["--rate", "48000", "--channels", "2", "--format", "f32", "--latency", "480", "--raw"]);
        if let Some(sink) = &sink {
            command.args(["--target", sink]);
        }
        stop_with_parent(&mut command);
        match command.arg("-").stdout(Stdio::piped()).stdin(Stdio::null()).spawn() {
            Ok(mut recorder) => {
                let _ = hear(recorder.stdout.take().unwrap(), &mut hearing, |heard| {
                    if windows.has_any() {
                        windows.send(format!("data: {}\n\n", heard.to_json()));
                    }
                });
                let _ = recorder.kill();
                let _ = recorder.wait();
            }
            Err(error) => eprintln!("could not start pw-record: {error}"),
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Passes on what music players announce over D-Bus (MPRIS), so the page knows when the next song starts.
/// Without busctl the page only has silences to go by.
fn follow_players(windows: Windows) {
    let announcements = "type='signal',path='/org/mpris/MediaPlayer2',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged'";
    loop {
        let mut command = Command::new("busctl");
        command.args(["--user", "--json=short", "--match", announcements, "monitor"]);
        stop_with_parent(&mut command);
        match command.stdout(Stdio::piped()).stdin(Stdio::null()).spawn() {
            Ok(mut monitor) => {
                for line in BufReader::new(monitor.stdout.take().unwrap()).lines().map_while(Result::ok) {
                    windows.send(format!("event: player\ndata: {line}\n\n"));
                }
                let _ = monitor.kill();
                let _ = monitor.wait();
            }
            Err(error) => return eprintln!("could not start busctl, so players can't tell when a song changes: {error}"),
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

/// Without this the recorder would stay behind when the listener is stopped during silence.
fn stop_with_parent(command: &mut Command) {
    extern "C" {
        fn prctl(option: i32, ...) -> i32;
    }
    const PR_SET_PDEATHSIG: i32 = 1;
    const SIGTERM: usize = 15;
    // Safety: prctl only sets a flag on the new process and is safe to call between fork and exec.
    unsafe {
        command.pre_exec(|| {
            prctl(PR_SET_PDEATHSIG, SIGTERM);
            Ok(())
        });
    }
}

fn hear(mut source: impl Read, hearing: &mut Hearing, mut report: impl FnMut(Heard)) -> std::io::Result<()> {
    let mut bytes = vec![0; HOP * 2 * 4];
    let mut left = vec![0.0f32; HOP];
    let mut right = vec![0.0f32; HOP];
    let sample = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    while source.read_exact(&mut bytes).is_ok() {
        for (i, b) in bytes.chunks_exact(8).enumerate() {
            left[i] = sample(b);
            right[i] = sample(&b[4..]);
        }
        report(hearing.next_frame(&left, &right));
    }
    Ok(())
}
