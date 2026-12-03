use flate2::write::GzEncoder;
use flate2::Compression;
use std::env;
use std::fs::{self, File};
use std::io::{BufReader, Read, Write};
use std::path::Path;

fn main() {
    let payload_src = Path::new("../../src-tauri/target/release/sidepocket.exe");
    println!("cargo:rerun-if-changed={}", payload_src.display());

    if !payload_src.exists() {
        panic!(
            "Missing release binary at {}. Run `pnpm tauri build --no-bundle` first.",
            payload_src.display()
        );
    }

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR not set");
    let gz_path = Path::new(&out_dir).join("sidepocket.exe.gz");
    let raw_size_path = Path::new(&out_dir).join("sidepocket.size");

    let input = File::open(payload_src).expect("Failed to open sidepocket.exe");
    let raw_len = input.metadata().map(|m| m.len()).unwrap_or(0);
    let mut reader = BufReader::new(input);
    let mut buf = Vec::new();
    reader
        .read_to_end(&mut buf)
        .expect("Failed to read sidepocket.exe");

    let out_file = File::create(&gz_path).expect("Failed to create compressed payload");
    let mut encoder = GzEncoder::new(out_file, Compression::best());
    encoder
        .write_all(&buf)
        .expect("Failed to compress sidepocket.exe");
    encoder.finish().expect("Failed to finish gzip stream");

    fs::write(&raw_size_path, raw_len.to_string()).expect("Failed to write payload size");

    tauri_build::build();
}
