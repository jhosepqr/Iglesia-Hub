#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() {
    if let Err(error) = ih_video_spike::run() {
        eprintln!("ih-video-spike: {error}");
        std::process::exit(1);
    }
}
