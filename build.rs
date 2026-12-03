//! Bäddar in ikon och versionsinformation i exe-filen.
//!
//! Byggmiljön (Rust GNU-toolchain) saknar resurskompilator (windres/rc.exe),
//! så resursobjektet skapas här direkt i COFF-format och länkas in:
//!   RT_ICON + RT_GROUP_ICON  från assets/icon.ico
//!   RT_VERSION               från Cargo.toml (version, description, authors)

use std::env;
use std::fs;
use std::path::PathBuf;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const LANG_NEUTRAL: u16 = 0;
/// Svenska (0x041D) + Unicode (1200 = 0x04B0) i versionsinformationens strängtabell.
const LANG_SV: u16 = 0x041D;
const CODEPAGE_UNICODE: u16 = 0x04B0;

struct Resource {
    ty: u16,
    id: u16,
    data: Vec<u8>,
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    let target_ok = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu")
        && env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64");
    if !target_ok {
        println!("cargo:warning=Ikon/versionsinfo bäddas bara in för x86_64-pc-windows-gnu");
        return;
    }

    let mut resources = icon_resources(&fs::read("assets/icon.ico").expect("assets/icon.ico saknas"));
    resources.push(Resource { ty: RT_VERSION, id: 1, data: version_info() });

    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("smartpptx-resources.o");
    fs::write(&out, coff_object(&resources)).unwrap();
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

// ---------------------------------------------------------------------------
// Ikon: varje bild i .ico blir en RT_ICON, och en RT_GROUP_ICON pekar ut dem.

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn icon_resources(ico: &[u8]) -> Vec<Resource> {
    assert!(u16_at(ico, 2) == 1, "assets/icon.ico är inte en .ico-fil");
    let count = u16_at(ico, 4) as usize;

    let mut group = Vec::new();
    group.extend_from_slice(&0u16.to_le_bytes()); // reserved
    group.extend_from_slice(&1u16.to_le_bytes()); // typ: ikon
    group.extend_from_slice(&(count as u16).to_le_bytes());

    let mut out = Vec::new();
    for i in 0..count {
        let entry = &ico[6 + 16 * i..6 + 16 * (i + 1)];
        let size = u32_at(entry, 8) as usize;
        let offset = u32_at(entry, 12) as usize;
        let id = (i + 1) as u16;
        out.push(Resource { ty: RT_ICON, id, data: ico[offset..offset + size].to_vec() });
        // GRPICONDIRENTRY = ICONDIRENTRY men med resurs-id (u16) i stället för filposition (u32).
        group.extend_from_slice(&entry[..12]);
        group.extend_from_slice(&id.to_le_bytes());
    }
    out.push(Resource { ty: RT_GROUP_ICON, id: 1, data: group });
    out
}

// ---------------------------------------------------------------------------
// Versionsinformation (VS_VERSIONINFO).

fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect()
}

fn pad4(b: &mut Vec<u8>) {
    while b.len() % 4 != 0 {
        b.push(0);
    }
}

enum Value<'a> {
    None,
    Binary(&'a [u8]),
    Text(&'a str),
}

/// Ett block i versionsresursen: wLength, wValueLength, wType, nyckel, värde, barn.
fn block(key: &str, w_type: u16, value: Value, children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0u8; 6];
    b.extend(utf16z(key));
    pad4(&mut b);
    let value_len: u16 = match value {
        Value::None => 0,
        Value::Binary(v) => {
            b.extend_from_slice(v);
            v.len() as u16
        }
        Value::Text(s) => {
            b.extend(utf16z(s));
            (s.encode_utf16().count() + 1) as u16 // i WORD inklusive nolltecken
        }
    };
    for c in children {
        pad4(&mut b);
        b.extend_from_slice(c);
    }
    let len = b.len() as u16;
    b[0..2].copy_from_slice(&len.to_le_bytes());
    b[2..4].copy_from_slice(&value_len.to_le_bytes());
    b[4..6].copy_from_slice(&w_type.to_le_bytes());
    b
}

fn version_info() -> Vec<u8> {
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let part = |name: &str| env::var(name).ok().and_then(|v| v.parse::<u16>().ok()).unwrap_or(0) as u32;
    let (major, minor, patch) = (part("CARGO_PKG_VERSION_MAJOR"), part("CARGO_PKG_VERSION_MINOR"), part("CARGO_PKG_VERSION_PATCH"));
    let description = env::var("CARGO_PKG_DESCRIPTION").unwrap_or_default();
    // Hobby-/lärprojekt: ingen CompanyName, upphovspersonen står i copyright-raden.
    let authors = env::var("CARGO_PKG_AUTHORS").unwrap_or_default().replace(':', ", ");
    let year = 2026;

    // VS_FIXEDFILEINFO
    let ms = (major << 16) | minor;
    let ls = patch << 16;
    let mut fixed = Vec::new();
    for v in [
        0xFEEF_04BDu32, // signatur
        0x0001_0000,    // strukturversion
        ms, ls,         // filversion
        ms, ls,         // produktversion
        0x3F,           // flaggmask
        0,              // flaggor
        0x0004_0004,    // VOS_NT_WINDOWS32
        1,              // VFT_APP
        0,              // subtyp
        0, 0,           // datum
    ] {
        fixed.extend_from_slice(&v.to_le_bytes());
    }

    let file_version = format!("{major}.{minor}.{patch}.0");
    let strings: Vec<Vec<u8>> = [
        ("FileDescription", description.as_str()),
        ("FileVersion", file_version.as_str()),
        ("InternalName", "SmartPPTX"),
        ("LegalCopyright", &format!("© {year} {authors}")),
        ("OriginalFilename", "SmartPPTX-x64.exe"),
        ("ProductName", "SmartPPTX"),
        ("ProductVersion", version.as_str()),
    ]
    .iter()
    .map(|(k, v)| block(k, 1, Value::Text(v), &[]))
    .collect();

    let table_key = format!("{LANG_SV:04X}{CODEPAGE_UNICODE:04X}");
    let string_table = block(&table_key, 1, Value::None, &strings);
    let string_file_info = block("StringFileInfo", 1, Value::None, &[string_table]);

    let mut translation = Vec::new();
    translation.extend_from_slice(&LANG_SV.to_le_bytes());
    translation.extend_from_slice(&CODEPAGE_UNICODE.to_le_bytes());
    let var = block("Translation", 0, Value::Binary(&translation), &[]);
    let var_file_info = block("VarFileInfo", 1, Value::None, &[var]);

    block("VS_VERSION_INFO", 0, Value::Binary(&fixed), &[string_file_info, var_file_info])
}

// ---------------------------------------------------------------------------
// COFF-objekt med en .rsrc-sektion (samma form som windres skapar).

fn coff_object(resources: &[Resource]) -> Vec<u8> {
    // Resurskatalogen har tre nivåer: typ -> id -> språk. Allt sorterat på id.
    let mut types: Vec<u16> = resources.iter().map(|r| r.ty).collect();
    types.sort();
    types.dedup();
    let ids_of = |ty: u16| {
        let mut v: Vec<&Resource> = resources.iter().filter(|r| r.ty == ty).collect();
        v.sort_by_key(|r| r.id);
        v
    };

    const DIR: usize = 16;
    const ENTRY: usize = 8;
    const DATA_ENTRY: usize = 16;

    // Räkna ut alla positioner först.
    let level1 = 0;
    let mut pos = DIR + ENTRY * types.len();
    let mut level2 = Vec::new();
    for &ty in &types {
        level2.push(pos);
        pos += DIR + ENTRY * ids_of(ty).len();
    }
    let ordered: Vec<&Resource> = types.iter().flat_map(|&ty| ids_of(ty)).collect();
    let mut level3 = Vec::new();
    for _ in &ordered {
        level3.push(pos);
        pos += DIR + ENTRY;
    }
    let mut data_entries = Vec::new();
    for _ in &ordered {
        data_entries.push(pos);
        pos += DATA_ENTRY;
    }
    let mut data_pos = Vec::new();
    for r in &ordered {
        pos = (pos + 7) & !7;
        data_pos.push(pos);
        pos += r.data.len();
    }
    let section_len = (pos + 3) & !3;

    let mut sec = vec![0u8; section_len];
    let put16 = |b: &mut Vec<u8>, at: usize, v: u16| b[at..at + 2].copy_from_slice(&v.to_le_bytes());
    let put32 = |b: &mut Vec<u8>, at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    let dir_header = |b: &mut Vec<u8>, at: usize, id_entries: usize| put16(b, at + 14, id_entries as u16);
    const SUBDIR: u32 = 0x8000_0000;

    dir_header(&mut sec, level1, types.len());
    let mut k = 0;
    for (t, &ty) in types.iter().enumerate() {
        let e = level1 + DIR + ENTRY * t;
        put32(&mut sec, e, ty as u32);
        put32(&mut sec, e + 4, SUBDIR | level2[t] as u32);

        let ids = ids_of(ty);
        dir_header(&mut sec, level2[t], ids.len());
        for (j, r) in ids.iter().enumerate() {
            let e = level2[t] + DIR + ENTRY * j;
            put32(&mut sec, e, r.id as u32);
            put32(&mut sec, e + 4, SUBDIR | level3[k] as u32);

            dir_header(&mut sec, level3[k], 1);
            let e = level3[k] + DIR;
            put32(&mut sec, e, LANG_NEUTRAL as u32);
            put32(&mut sec, e + 4, data_entries[k] as u32); // löv: pekar på dataposten

            // Dataposten: OffsetToData är en RVA och fylls i av länkaren via relokering.
            put32(&mut sec, data_entries[k], data_pos[k] as u32);
            put32(&mut sec, data_entries[k] + 4, r.data.len() as u32);
            sec[data_pos[k]..data_pos[k] + r.data.len()].copy_from_slice(&r.data);
            k += 1;
        }
    }

    // Filhuvud (20) + sektionshuvud (40) + data + relokeringar + symboler + strängtabell.
    let raw_ptr = 20 + 40;
    let reloc_ptr = raw_ptr + section_len;
    let nrelocs = data_entries.len();
    let sym_ptr = reloc_ptr + 10 * nrelocs;

    let mut o = Vec::new();
    o.extend_from_slice(&0x8664u16.to_le_bytes()); // AMD64
    o.extend_from_slice(&1u16.to_le_bytes()); // en sektion
    o.extend_from_slice(&0u32.to_le_bytes()); // tidsstämpel (0 = reproducerbart)
    o.extend_from_slice(&(sym_ptr as u32).to_le_bytes());
    o.extend_from_slice(&2u32.to_le_bytes()); // sektionssymbol + aux
    o.extend_from_slice(&0u16.to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());

    o.extend_from_slice(b".rsrc\0\0\0");
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&(section_len as u32).to_le_bytes());
    o.extend_from_slice(&(raw_ptr as u32).to_le_bytes());
    o.extend_from_slice(&(reloc_ptr as u32).to_le_bytes());
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&(nrelocs as u16).to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
    // INITIALIZED_DATA | MEM_READ | ALIGN_4BYTES
    o.extend_from_slice(&(0x0000_0040u32 | 0x4000_0000 | 0x0030_0000).to_le_bytes());

    o.extend_from_slice(&sec);

    for &at in &data_entries {
        o.extend_from_slice(&(at as u32).to_le_bytes()); // plats i sektionen
        o.extend_from_slice(&0u32.to_le_bytes()); // symbol 0 = .rsrc
        o.extend_from_slice(&3u16.to_le_bytes()); // IMAGE_REL_AMD64_ADDR32NB
    }

    // Symbol 0: sektionssymbolen .rsrc (static) med en aux-post.
    o.extend_from_slice(b".rsrc\0\0\0");
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&1i16.to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
    o.push(3); // IMAGE_SYM_CLASS_STATIC
    o.push(1);
    o.extend_from_slice(&(section_len as u32).to_le_bytes());
    o.extend_from_slice(&(nrelocs as u16).to_le_bytes());
    o.extend_from_slice(&[0u8; 12]);

    o.extend_from_slice(&4u32.to_le_bytes()); // tom strängtabell
    o
}
