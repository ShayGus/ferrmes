//! The name of the kind of computer, such as `linux-x64-musl`. The store has other programs for each of them. It is a
//! part of `pm/store.py`.

use std::{fs::File, path::Path};

use object::{
    Endianness, FileKind, ReadCache, ReadRef,
    elf::{FileHeader32, FileHeader64},
    read::elf::{FileHeader, ProgramHeader},
};

use crate::{
    Step,
    near::runtime_error,
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::HermesPath,
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!("pm.store:current_target", |call| async {
        current(&Live::name(call, "pm.store")).await
    })
    .alone(),
    plain!(
        "pm.store:_elf_loader_is_musl",
        &[],
        |call, binary: HermesPath| { needs_musl(&binary.path) }
    ),
];

/// The kind of this computer.
pub(crate) async fn current(near: &Live<'_>) -> Step<String> {
    let system: String = near.other("sys:platform").field("").await?;
    let machine: String = near
        .function("hermes_platform.host.facts:native_arch", ())
        .await?;
    let machine = match machine.as_str() {
        "arm64" | "aarch64" => "arm64",
        "x86_64" | "amd64" | "x64" => "x64",
        _ => {
            let machine: String = near.function("platform:machine", ()).await?;
            return Err(runtime_error(format!(
                "unsupported architecture: {machine}"
            )));
        }
    };
    Ok(match system.as_str() {
        "darwin" => format!("darwin-{machine}"),
        "android" => format!("linux-{machine}-bionic"),
        // This program is not made for Windows. A test of Hermes can still ask for it.
        system if system.starts_with("win") => return Err(for_python()),
        _ if has_musl() => format!("linux-{machine}-musl"),
        _ => format!("linux-{machine}"),
    })
}

/// Whether the programs of this computer use the library `musl`, as in Alpine Linux.
fn has_musl() -> bool {
    ["/bin/sh", "/bin/ls"]
        .into_iter()
        .find_map(|program| needs_musl(Path::new(program)))
        .unwrap_or_else(|| {
            let files = std::fs::read_dir("/lib").into_iter().flatten().flatten();
            files.into_iter().any(|file| {
                let name = file.file_name();
                let name = name.to_string_lossy();
                name.starts_with("ld-musl-") && name.ends_with(".so.1")
            })
        })
}

/// The same for one program. `None` means that its file does not say it.
fn needs_musl(program: &Path) -> Option<bool> {
    let file = ReadCache::new(File::open(program).ok()?);
    let loader = match FileKind::parse(&file).ok()? {
        FileKind::Elf32 => loader::<FileHeader32<Endianness>, _>(&file),
        FileKind::Elf64 => loader::<FileHeader64<Endianness>, _>(&file),
        _ => None,
    }?;
    let has = |name: &[u8]| loader.windows(name.len()).any(|part| part == name);
    if has(b"ld-musl-") {
        Some(true)
    } else {
        has(b"ld-linux").then_some(false)
    }
}

/// The program that starts this one.
fn loader<'data, H, R>(file: R) -> Option<&'data [u8]>
where
    H: FileHeader<Endian = Endianness>,
    R: ReadRef<'data>,
{
    let header = H::parse(file).ok()?;
    let endian = header.endian().ok()?;
    let parts = header.program_headers(endian, file).ok()?;
    parts
        .iter()
        .find_map(|part| part.interpreter(endian, file).ok()?)
}
