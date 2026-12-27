use resvg::{tiny_skia, usvg};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    println!("cargo:rerun-if-changed=src/brand.svg");
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // Reuse the sidebar artwork on a dark tile so it works on light desktops.
    let brand = include_str!("src/brand.svg");
    let paths = brand
        .split_once('>')
        .unwrap()
        .1
        .trim_end()
        .strip_suffix("</svg>")
        .unwrap();
    let source = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48">
        <rect width="48" height="48" rx="11" fill="#151b31"/>
        <g transform="translate(4 3)">{paths}</g></svg>"##
    );
    let tree = usvg::Tree::from_str(&source, &usvg::Options::default()).unwrap();
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for size in sizes {
        let mut pixels = tiny_skia::Pixmap::new(size, size).unwrap();
        let scale = size as f32 / 48.;
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixels.as_mut(),
        );
        if size == 64 {
            let rgba: Vec<u8> = pixels
                .pixels()
                .iter()
                .flat_map(|p| {
                    let c = p.demultiply();
                    [c.red(), c.green(), c.blue(), c.alpha()]
                })
                .collect();
            fs::write(out.join("studio.rgba"), rgba).unwrap();
        }
        let png = pixels.encode_png().unwrap();
        ico.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend((6 + 16 * sizes.len() as u32 + images.len() as u32).to_le_bytes());
        images.extend(png);
    }
    ico.extend(images);
    fs::write(out.join("studio.ico"), ico).unwrap();
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed(&out)
    }
}

fn embed(out: &Path) {
    let version = env!("CARGO_PKG_VERSION");
    let major = env!("CARGO_PKG_VERSION_MAJOR");
    let minor = env!("CARGO_PKG_VERSION_MINOR");
    let patch = env!("CARGO_PKG_VERSION_PATCH");
    let resources = format!(
        r#"1 ICON "studio.ico"
1 VERSIONINFO
 FILEVERSION {major},{minor},{patch},0
 PRODUCTVERSION {major},{minor},{patch},0
 FILEOS 0x40004L
 FILETYPE 0x1L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "GSK Studio\0"
            VALUE "FileVersion", "{version}\0"
            VALUE "InternalName", "gsk-studio\0"
            VALUE "OriginalFilename", "gsk-studio.exe\0"
            VALUE "ProductName", "GSK Studio\0"
            VALUE "ProductVersion", "{version}\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );
    fs::write(out.join("studio.rc"), resources).unwrap();
    let sdk = env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Windows Kits/10/bin");
    let rc = fs::read_dir(sdk)
        .into_iter()
        .flatten()
        .flatten()
        .map(|d| d.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .unwrap_or_else(|| "rc.exe".into());
    let status = Command::new(rc)
        .current_dir(out)
        .args(["/nologo", "/fo", "studio.res", "studio.rc"])
        .status()
        .expect("Windows SDK resource compiler");
    assert!(status.success(), "Could not compile Studio resources");
    println!(
        "cargo:rustc-link-arg-bin=gsk-studio={}",
        out.join("studio.res").display()
    );
}
