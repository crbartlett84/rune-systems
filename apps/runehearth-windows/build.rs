//! Gives runehearth-windows.exe its icon and version details. GPUI supplies the manifest.
fn main() {
    println!("cargo:rerun-if-changed=res");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    let v = env!("CARGO_PKG_VERSION");
    let n = v.replace('.', ",");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("res");
    let at = |f: &str| dir.join(f).display().to_string().replace('\\', "/");
    let rc = format!(r#"1 ICON "{}"
1 VERSIONINFO
FILEVERSION {n},0
PRODUCTVERSION {n},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
 BLOCK "StringFileInfo" BEGIN BLOCK "040904b0" BEGIN
  VALUE "CompanyName", "Rune Systems"
  VALUE "FileDescription", "RuneHearth"
  VALUE "FileVersion", "{v}"
  VALUE "ProductName", "RuneHearth"
  VALUE "ProductVersion", "{v}"
  VALUE "OriginalFilename", "runehearth-windows.exe"
  VALUE "LegalCopyright", "GPL v3"
 END END
 BLOCK "VarFileInfo" BEGIN VALUE "Translation", 0x409, 0x4b0 END
END
"#, at("runehearth.ico"));
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("runehearth-windows.rc");
    std::fs::write(&out, rc).unwrap();
    embed_resource::compile_for(&out, ["runehearth-windows"], embed_resource::NONE).manifest_optional().unwrap();
}
