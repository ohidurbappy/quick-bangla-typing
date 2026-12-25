//! Gives the exe its icon, version information and manifest.
//!
//! A resource compiler is not part of the Rust toolchain, so this writes the
//! object file one would produce. Every Windows linker takes it.

use std::path::Path;
use std::{env, fs};

const ICON_SIZES: [u16; 7] = [16, 20, 24, 32, 48, 64, 256];
const US_ENGLISH: u32 = 0x409;

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const RT_VERSION: u32 = 16;
const RT_MANIFEST: u32 = 24;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="BanglaKeyboard" version="@VERSION@"/>
  <description>Bangla Keyboard</description>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
    </windowsSettings>
  </application>
</assembly>
"#;

struct Resource {
    kind: u32,
    id: u32,
    data: Vec<u8>,
}

fn main() {
    // The version and the rest of the package's description end up in the exe.
    for file in ["build.rs", "Cargo.toml", "../../Cargo.toml"] {
        println!("cargo:rerun-if-changed={file}");
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let mut numbers = version.split(['.', '-']).filter_map(|n| n.parse().ok());
    let version: [u16; 4] = std::array::from_fn(|_| numbers.next().unwrap_or(0));
    let dotted = version.map(|n| n.to_string()).join(".");

    let mut resources = icon();
    resources.push(Resource { kind: RT_VERSION, id: 1, data: version_info(version, &dotted) });
    let manifest = MANIFEST.replace("@VERSION@", &dotted);
    resources.push(Resource { kind: RT_MANIFEST, id: 1, data: manifest.into_bytes() });

    let object = Path::new(&env::var_os("OUT_DIR").unwrap()).join("resources.o");
    fs::write(&object, coff(&resources)).unwrap();
    // Tests too: without the manifest, they would load a comctl32 that lacks
    // the task dialog.
    println!("cargo:rustc-link-arg={}", object.display());
}

/// Bytes, with the few helpers resources need.
#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn u16s(&mut self, values: impl IntoIterator<Item = u16>) -> &mut Self {
        self.0.extend(values.into_iter().flat_map(u16::to_le_bytes));
        self
    }

    fn u32s(&mut self, values: impl IntoIterator<Item = u32>) -> &mut Self {
        self.0.extend(values.into_iter().flat_map(u32::to_le_bytes));
        self
    }

    fn align(&mut self, to: usize) -> &mut Self {
        self.0.resize(self.0.len().next_multiple_of(to), 0);
        self
    }
}

/// One RT_ICON per picture, and the directory that lists them.
fn icon() -> Vec<Resource> {
    let mut group = Bytes::default();
    group.u16s([0, 1, ICON_SIZES.len() as u16]);
    let mut resources = Vec::new();
    for (id, size) in (1..).zip(ICON_SIZES) {
        let path = format!("{}/../../assets/icons/icon-{size}.png", env::var("CARGO_MANIFEST_DIR").unwrap());
        println!("cargo:rerun-if-changed={path}");
        let data = fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        // A size of 0 means 256.
        group.0.extend([size as u8, size as u8, 0, 0]);
        group.u16s([1, 32]).u32s([data.len() as u32]).u16s([id as u16]);
        resources.push(Resource { kind: RT_ICON, id, data });
    }
    resources.push(Resource { kind: RT_GROUP_ICON, id: 1, data: group.0 });
    resources
}

fn version_info(version: [u16; 4], dotted: &str) -> Vec<u8> {
    let [major, minor, patch, build] = version.map(u32::from);
    let numbers = [major << 16 | minor, patch << 16 | build];
    let mut fixed = Bytes::default();
    fixed.u32s([0xFEEF_04BD, 0x1_0000]).u32s(numbers).u32s(numbers);
    // Mask, no flags, Windows NT, application, no subtype, no date.
    fixed.u32s([0x3F, 0, 0x4_0004, 1, 0, 0, 0]);

    let strings = [
        ("CompanyName", env::var("CARGO_PKG_REPOSITORY").unwrap()),
        ("FileDescription", "Bangla Keyboard".into()),
        ("FileVersion", dotted.into()),
        ("InternalName", "BanglaKeyboard".into()),
        ("LegalCopyright", format!("{} license", env::var("CARGO_PKG_LICENSE").unwrap())),
        ("OriginalFilename", "BanglaKeyboard.exe".into()),
        ("ProductName", "Bangla Keyboard".into()),
        ("ProductVersion", dotted.into()),
    ];
    let strings = strings.map(|(name, value)| {
        let mut text = Bytes::default();
        text.u16s(value.encode_utf16()).u16s([0]);
        block(name, 1, &text.0, &[])
    });
    let table = block("040904B0", 1, &[], &strings);
    let mut translation = Bytes::default();
    translation.u16s([US_ENGLISH as u16, 1200]);
    let children = [
        block("StringFileInfo", 1, &[], &[table]),
        block("VarFileInfo", 1, &[], &[block("Translation", 0, &translation.0, &[])]),
    ];
    block("VS_VERSION_INFO", 0, &fixed.0, &children)
}

/// A node of the version tree. `kind` is 1 for text, whose length is counted in
/// characters.
fn block(name: &str, kind: u16, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = Bytes::default();
    let length = if kind == 1 { value.len() / 2 } else { value.len() };
    b.u16s([0, length as u16, kind]).u16s(name.encode_utf16()).u16s([0]).align(4);
    b.0.extend(value);
    for child in children {
        b.align(4).0.extend(child);
    }
    let total = b.0.len() as u16;
    b.0[..2].copy_from_slice(&total.to_le_bytes());
    b.0
}

/// An object file with a single .rsrc section. `resources` must be sorted by
/// kind and id.
fn coff(resources: &[Resource]) -> Vec<u8> {
    const DIRECTORY: u32 = 16;
    const ENTRY: u32 = 8;
    const DATA_ENTRY: u32 = 16;
    const SUBDIRECTORY: u32 = 1 << 31;

    let kinds: Vec<&[Resource]> = resources.chunk_by(|a, b| a.kind == b.kind).collect();
    let count = resources.len() as u32;
    // Three levels of directories: kind, id, language. Then the data entries,
    // then the data.
    let ids_at = DIRECTORY + ENTRY * kinds.len() as u32;
    let languages_at = ids_at + DIRECTORY * kinds.len() as u32 + ENTRY * count;
    let entries_at = languages_at + (DIRECTORY + ENTRY) * count;
    let mut data_at = entries_at + DATA_ENTRY * count;

    let mut section = Bytes::default();
    let directory = |section: &mut Bytes, entries: usize| {
        section.u32s([0, 0, 0]).u16s([0, entries as u16]);
    };
    directory(&mut section, kinds.len());
    let mut at = ids_at;
    for kind in &kinds {
        section.u32s([kind[0].kind, SUBDIRECTORY | at]);
        at += DIRECTORY + ENTRY * kind.len() as u32;
    }
    let mut language = languages_at;
    for kind in &kinds {
        directory(&mut section, kind.len());
        for resource in *kind {
            section.u32s([resource.id, SUBDIRECTORY | language]);
            language += DIRECTORY + ENTRY;
        }
    }
    for i in 0..count {
        directory(&mut section, 1);
        section.u32s([US_ENGLISH, entries_at + DATA_ENTRY * i]);
    }
    for resource in resources {
        section.u32s([data_at, resource.data.len() as u32, 0, 0]);
        data_at = (data_at + resource.data.len() as u32).next_multiple_of(8);
    }
    for resource in resources {
        section.align(8).0.extend(&resource.data);
    }
    section.align(8);

    // Each data entry holds an address, which only the linker knows.
    let (machine, image_relative) = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "x86_64" => (0x8664, 3),
        "aarch64" => (0xAA64, 2),
        "x86" => (0x014C, 7),
        other => panic!("no resource format for {other}"),
    };
    const HEADERS: u32 = 20 + 40;
    const INITIALIZED_READABLE: u32 = 0x4000_0040;
    let size = section.0.len() as u32;
    let relocations_at = HEADERS + size;
    let symbols_at = relocations_at + 10 * count;

    let mut file = Bytes::default();
    file.u16s([machine, 1]).u32s([0, symbols_at, 1]).u16s([0, 0]);
    file.0.extend(b".rsrc\0\0\0");
    file.u32s([0, 0, size, HEADERS, relocations_at, 0]).u16s([count as u16, 0]).u32s([INITIALIZED_READABLE]);
    file.0.extend(section.0);
    for i in 0..count {
        file.u32s([entries_at + DATA_ENTRY * i, 0]).u16s([image_relative]);
    }
    // The symbol the relocations refer to: the section itself. Then an empty
    // string table.
    file.0.extend(b".rsrc\0\0\0");
    file.u32s([0]).u16s([1, 0]).0.extend([3, 0]);
    file.u32s([4]);
    file.0
}
