#[allow(dead_code)]
#[path = "src/identity.rs"]
mod identity;
fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=src/identity.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap())
            .join("app.manifest");
        // Embed in the executable so Windows applies DPI awareness before any
        // window, including early error dialogs, can be created.
        println!("cargo:rustc-link-arg-bin=desksteps=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bin=desksteps=/MANIFESTINPUT:{}",
            manifest.display()
        );
        resources();
    }
}

fn resources() {
    use std::{fs, path::PathBuf, process::Command};
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let icon = write_icon(&out, false);
    let development_icon = write_icon(&out, true);
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let numeric_version = version.replace('.', ",") + ",0";
    let rc = out.join("DeskSteps.rc");
    let res = out.join("DeskSteps.res");
    let resource = format!(
        r#"1 ICON "{}"
2 ICON "{}"
1 VERSIONINFO
FILEVERSION {numeric_version}
PRODUCTVERSION {numeric_version}
FILEOS 0x40004L
FILETYPE 1L
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
   VALUE "CompanyName", "Georgi Petrov\0"
   VALUE "FileDescription", "DeskSteps\0"
   VALUE "FileVersion", "{version}\0"
   VALUE "InternalName", "DeskSteps\0"
   VALUE "LegalCopyright", "Copyright (c) 2026 Georgi Petrov\0"
   VALUE "OriginalFilename", "desksteps.exe\0"
   VALUE "ProductName", "DeskSteps\0"
   VALUE "ProductVersion", "{version}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
"#,
        icon.display().to_string().replace('\\', "/"),
        development_icon.display().to_string().replace('\\', "/")
    );
    fs::write(&rc, resource).unwrap();
    let kit = PathBuf::from(
        std::env::var_os("ProgramFiles(x86)").expect("Windows SDK requires ProgramFiles(x86)"),
    )
    .join("Windows Kits/10/bin");
    let mut candidates = fs::read_dir(kit)
        .expect("Install the Windows SDK")
        .filter_map(Result::ok)
        .map(|e| e.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .collect::<Vec<_>>();
    candidates.sort();
    let compiler = candidates.last().expect("Windows SDK rc.exe is missing");
    let result = Command::new(compiler)
        .arg("/nologo")
        .arg(format!("/fo{}", res.display()))
        .arg(rc)
        .status()
        .expect("Cannot run resource compiler");
    assert!(result.success(), "Resource compiler failed");
    println!("cargo:rustc-link-arg-bin=desksteps={}", res.display());
}

fn write_icon(out: &std::path::Path, development: bool) -> std::path::PathBuf {
    use std::fs;
    let icon = out.join(if development {
        "DeskStepsDevelopment.ico"
    } else {
        "DeskSteps.ico"
    });
    let mut images = vec![];
    for size in [32u32, 48, 256] {
        if size == 256 {
            // Windows reads PNG frames in ICO files; an uncompressed 256 px
            // bitmap would add about 270 KB per icon to the executable.
            images.push((size, png(size, development)));
            continue;
        }
        let mut bitmap = vec![];
        bitmap.extend(40u32.to_le_bytes());
        bitmap.extend(size.to_le_bytes());
        bitmap.extend((size * 2).to_le_bytes());
        bitmap.extend(1u16.to_le_bytes());
        bitmap.extend(32u16.to_le_bytes());
        bitmap.extend([0u8; 24]);
        for y in (0..size).rev() {
            for x in 0..size {
                let px = x * 32 / size;
                let py = y * 32 / size;
                bitmap.extend(identity::pixel(px, py, development));
            }
        }
        bitmap.resize(
            bitmap.len() + ((size as usize).div_ceil(32) * 4) * size as usize,
            0,
        );
        images.push((size, bitmap));
    }
    let mut bytes = vec![0, 0, 1, 0, images.len() as u8, 0];
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, image) in &images {
        bytes.extend([*size as u8, *size as u8, 0, 0]);
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(32u16.to_le_bytes());
        bytes.extend((image.len() as u32).to_le_bytes());
        bytes.extend(offset.to_le_bytes());
        offset += image.len() as u32;
    }
    for (_, image) in images {
        bytes.extend(image);
    }
    fs::write(&icon, bytes).unwrap();
    icon
}

/// Encodes the artwork as an RGBA PNG. The art is flat colour blocks, so a
/// fixed-Huffman deflate with repeat matches against the previous pixel and
/// the previous row is enough; no compression crate is needed.
fn png(size: u32, development: bool) -> Vec<u8> {
    let stride = 1 + size as usize * 4;
    let mut raw = Vec::with_capacity(stride * size as usize);
    for y in 0..size {
        raw.push(0);
        for x in 0..size {
            let [b, g, r, a] = identity::pixel(x * 32 / size, y * 32 / size, development);
            raw.extend([r, g, b, a]);
        }
    }
    let mut zlib = vec![0x78, 0x01];
    zlib.extend(deflate(&raw, &[4, stride]));
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    zlib.extend(((b << 16) | a).to_be_bytes());
    let mut header = vec![];
    header.extend(size.to_be_bytes());
    header.extend(size.to_be_bytes());
    header.extend([8, 6, 0, 0, 0]);
    let mut out = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
    for (kind, data) in [(b"IHDR", header), (b"IDAT", zlib), (b"IEND", vec![])] {
        out.extend((data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend(kind);
        out.extend(&data);
        out.extend(crc32(&out[start..]).to_be_bytes());
    }
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// One final fixed-Huffman block (RFC 1951 §3.2.6) with greedy matches at the
/// given distances.
fn deflate(data: &[u8], distances: &[usize]) -> Vec<u8> {
    const LEN_BASE: [usize; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u32; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u32; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    struct Bits {
        out: Vec<u8>,
        acc: u64,
        count: u32,
    }
    impl Bits {
        fn put(&mut self, value: u32, count: u32) {
            self.acc |= (value as u64) << self.count;
            self.count += count;
            while self.count >= 8 {
                self.out.push(self.acc as u8);
                self.acc >>= 8;
                self.count -= 8;
            }
        }
        fn code(&mut self, code: u32, count: u32) {
            self.put(code.reverse_bits() >> (32 - count), count);
        }
        fn symbol(&mut self, value: u32) {
            match value {
                0..=143 => self.code(0x30 + value, 8),
                144..=255 => self.code(0x190 + value - 144, 9),
                256..=279 => self.code(value - 256, 7),
                _ => self.code(0xc0 + value - 280, 8),
            }
        }
    }
    let mut bits = Bits {
        out: vec![],
        acc: 0,
        count: 0,
    };
    bits.put(0b011, 3);
    let mut i = 0;
    while i < data.len() {
        let (length, distance) = distances
            .iter()
            .filter(|&&d| d <= i)
            .map(|&d| {
                let max = (data.len() - i).min(258);
                (
                    (0..max)
                        .take_while(|&k| data[i + k] == data[i + k - d])
                        .count(),
                    d,
                )
            })
            .max()
            .unwrap_or((0, 0));
        if length >= 3 {
            let l = LEN_BASE.iter().rposition(|&b| b <= length).unwrap();
            bits.symbol(257 + l as u32);
            bits.put((length - LEN_BASE[l]) as u32, LEN_EXTRA[l]);
            let d = DIST_BASE.iter().rposition(|&b| b <= distance).unwrap();
            bits.code(d as u32, 5);
            bits.put((distance - DIST_BASE[d]) as u32, DIST_EXTRA[d]);
            i += length;
        } else {
            bits.symbol(data[i] as u32);
            i += 1;
        }
    }
    bits.symbol(256);
    bits.put(0, 7);
    bits.out
}
