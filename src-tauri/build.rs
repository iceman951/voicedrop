use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

#[path = "src/icon.rs"]
mod icon;

fn main() {
    ensure_default_icons();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        ensure_onnxruntime_dll();
    }
    tauri_build::build();
}

/// Puts Microsoft's `onnxruntime.dll` and its license files into `src-tauri/runtime/`.
/// `tauri.windows.conf.json` ships them next to the executable. They come from the official `onnxruntime` package on PyPI, pinned by SHA-256.
fn ensure_onnxruntime_dll() {
    const VERSION: &str = "1.32.0";
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let (url, sha256) = match arch.as_str() {
        "x86_64" => (
            "https://files.pythonhosted.org/packages/a9/3e/27039badc39a1b01628b6b40b1ff1bf4a886e6dfb2f311c483606b7c86f7/onnxruntime-1.32.0-cp312-cp312-win_amd64.whl",
            "efe7456952c243a05a53d5b8732953625144642c2f3989094277f6217f0c0c40",
        ),
        "aarch64" => (
            "https://files.pythonhosted.org/packages/5d/e1/2ee4e15cebe7c2868e1d9ef391450db0951e6bbb2f01b2eb926722e19397/onnxruntime-1.32.0-cp312-cp312-win_arm64.whl",
            "64d394c69d561af3efd4d4f49dcac8f11d0ce135a20701c16d53b74056cd4cf8",
        ),
        other => panic!("No ONNX Runtime build is configured for Windows on {other}"),
    };

    let runtime_dir = Path::new("runtime");
    // Path in the package, name in the folder.
    let files = [
        ("onnxruntime/capi/onnxruntime.dll", "onnxruntime.dll"),
        ("onnxruntime/LICENSE", "onnxruntime-LICENSE.txt"),
        ("onnxruntime/ThirdPartyNotices.txt", "onnxruntime-ThirdPartyNotices.txt"),
    ];
    let stamp = runtime_dir.join("version.txt");
    for (_, name) in files {
        println!("cargo:rerun-if-changed={}", runtime_dir.join(name).display());
    }
    let wanted = format!("{VERSION} {arch}");
    if files.iter().all(|(_, name)| runtime_dir.join(name).exists())
        && fs::read_to_string(&stamp).is_ok_and(|s| s == wanted)
    {
        return;
    }

    // curl and tar (which also unpacks zip files) are part of Windows 10 and later.
    let system32 = PathBuf::from(std::env::var("SystemRoot").expect("SystemRoot")).join("System32");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let wheel = out_dir.join("onnxruntime.whl");
    run(Command::new(system32.join("curl.exe"))
        .args(["--fail", "--location", "--silent", "--show-error", "--retry", "3", "--output"])
        .arg(&wheel)
        .arg(url));
    let digest = format!("{:x}", Sha256::digest(fs::read(&wheel).expect("read ONNX Runtime")));
    assert_eq!(digest, sha256, "ONNX Runtime download failed its checksum");

    run(Command::new(system32.join("tar.exe"))
        .arg("-xf")
        .arg(&wheel)
        .arg("-C")
        .arg(&out_dir)
        .args(files.map(|(packed, _)| packed)));
    fs::create_dir_all(runtime_dir).expect("create src-tauri/runtime");
    for (packed, name) in files {
        fs::copy(out_dir.join(packed), runtime_dir.join(name))
            .unwrap_or_else(|e| panic!("Could not copy {name}: {e}"));
    }
    fs::write(&stamp, wanted).expect("write version.txt");
    let _ = fs::remove_file(&wheel);
}

fn run(command: &mut Command) {
    let status = command
        .status()
        .unwrap_or_else(|e| panic!("Could not start {command:?}: {e}"));
    assert!(status.success(), "{command:?} failed with {status}");
}

/// Generates valid baseline VoiceDrop app icons if `src-tauri/icons/` has not
/// been populated yet (for example before running `bun run icons`).
/// Existing icon files are never overwritten.
fn ensure_default_icons() {
    let icons_dir = Path::new("icons");
    if !icons_dir.exists() {
        let _ = fs::create_dir_all(icons_dir);
    }

    let png_32_path = icons_dir.join("32x32.png");
    let png_128_path = icons_dir.join("128x128.png");
    let png_256_path = icons_dir.join("128x128@2x.png");
    let icon_png_path = icons_dir.join("icon.png");
    let icon_ico_path = icons_dir.join("icon.ico");
    let icon_icns_path = icons_dir.join("icon.icns");

    if !png_32_path.exists() || !icon_ico_path.exists() {
        let rgba_32 = icon::render(32, icon::BLACK, icon::WHITE);
        if !png_32_path.exists() {
            let _ = fs::write(&png_32_path, encode_png(32, 32, &rgba_32));
        }
        if !icon_ico_path.exists() {
            let _ = fs::write(&icon_ico_path, encode_ico_32(&rgba_32));
        }
    }

    if !png_128_path.exists() || !icon_icns_path.exists() || !icon_png_path.exists() {
        let rgba_128 = icon::render(128, icon::BLACK, icon::WHITE);
        let png_128 = encode_png(128, 128, &rgba_128);
        if !png_128_path.exists() {
            let _ = fs::write(&png_128_path, &png_128);
        }
        if !icon_png_path.exists() {
            let _ = fs::write(&icon_png_path, &png_128);
        }
        if !icon_icns_path.exists() {
            let _ = fs::write(&icon_icns_path, encode_icns(&png_128));
        }
    }

    if !png_256_path.exists() {
        let rgba_256 = icon::render(256, icon::BLACK, icon::WHITE);
        let _ = fs::write(&png_256_path, encode_png(256, 256, &rgba_256));
    }
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_png_chunk(&mut out, b"IHDR", &ihdr);

    let row_bytes = (width * 4) as usize;
    let mut raw = Vec::with_capacity((row_bytes + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0); // filter type None
        let start = y * row_bytes;
        raw.extend_from_slice(&rgba[start..start + row_bytes]);
    }

    let zlib = zlib_store(&raw);
    write_png_chunk(&mut out, b"IDAT", &zlib);
    write_png_chunk(&mut out, b"IEND", &[]);
    out
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(chunk_type);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

fn zlib_store(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 64);
    // Zlib header: CMF=0x78 (DEFLATE, 32K window), FLG=0x01 (check bits valid)
    out.push(0x78);
    out.push(0x01);

    let chunks: Vec<&[u8]> = if data.is_empty() {
        vec![&[]]
    } else {
        data.chunks(65535).collect()
    };

    for (i, chunk) in chunks.iter().enumerate() {
        let is_final = if i + 1 == chunks.len() { 1u8 } else { 0u8 };
        let len = chunk.len() as u16;
        let nlen = !len;
        out.push(is_final);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&nlen.to_le_bytes());
        out.extend_from_slice(chunk);
    }

    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for &b in bytes {
        s1 = (s1 + b as u32) % MOD;
        s2 = (s2 + s1) % MOD;
    }
    (s2 << 16) | s1
}

/// Encodes a 32x32 RGBA buffer as a standard Windows BMP-DIB `.ico` file.
fn encode_ico_32(rgba: &[u8]) -> Vec<u8> {
    const SIZE: u32 = 32;
    let xor_bytes = SIZE * SIZE * 4;
    let and_row_bytes = ((SIZE + 31) / 32) * 4;
    let and_bytes = and_row_bytes * SIZE;
    let dib_size = 40 + xor_bytes + and_bytes;

    let mut out = Vec::with_capacity((22 + dib_size) as usize);

    // ICONDIR
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    out.extend_from_slice(&1u16.to_le_bytes()); // count: 1

    // ICONDIRENTRY
    out.push(SIZE as u8);
    out.push(SIZE as u8);
    out.push(0); // color count
    out.push(0); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bit count
    out.extend_from_slice(&dib_size.to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes()); // offset

    // BITMAPINFOHEADER
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(SIZE as i32).to_le_bytes());
    out.extend_from_slice(&((SIZE * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&xor_bytes.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    // Bottom-up BGRA XOR bitmap
    for y in (0..SIZE as usize).rev() {
        for x in 0..SIZE as usize {
            let idx = (y * SIZE as usize + x) * 4;
            out.push(rgba[idx + 2]); // B
            out.push(rgba[idx + 1]); // G
            out.push(rgba[idx]);     // R
            out.push(rgba[idx + 3]); // A
        }
    }

    // AND mask (zeros; alpha controls transparency)
    out.resize(out.len() + and_bytes as usize, 0u8);
    out
}

/// Encodes a 128x128 PNG as a standard macOS `.icns` (`ic07`) container.
fn encode_icns(png_128: &[u8]) -> Vec<u8> {
    let chunk_len = (8 + png_128.len()) as u32;
    let total_len = 8 + chunk_len;
    let mut out = Vec::with_capacity(total_len as usize);
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&total_len.to_be_bytes());
    out.extend_from_slice(b"ic07");
    out.extend_from_slice(&chunk_len.to_be_bytes());
    out.extend_from_slice(png_128);
    out
}
