//! Real RecordBuild + explicitly supplied compiler artifacts + headless Frame.
//! No installed service, jobs, terminal, implicit file lookup or artifact execution.
use l400_format_file::{Catalog, CompiledFile};
use l400_rpg_frontend::record_build::RecordBuild;
use l400_source_tools::{
    build::{Content, Receipt, Role, SourceGroup},
    multifile::{Kind, References},
};
use ratatui_core::{backend::TestBackend, terminal::Terminal};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Input {
    id: &'static str,
    role: Role,
    path: PathBuf,
    bytes: Vec<u8>,
}
fn load(id: &'static str, role: Role, path: PathBuf) -> Result<Input> {
    let bytes = fs::read(&path)?;
    if bytes.len() > role.limit() {
        return Err("Example input budget exceeded".into());
    }
    Ok(Input {
        id,
        role,
        path,
        bytes,
    })
}
fn contents(inputs: &[Input]) -> Vec<Content<'_>> {
    inputs
        .iter()
        .map(|f| Content {
            id: f.id,
            role: f.role,
            bytes: &f.bytes,
        })
        .collect()
}
fn keep_or_create(path: &Path, bytes: &[u8]) -> Result<()> {
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => file.write_all(bytes)?,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let metadata = fs::symlink_metadata(path)?;
            if !metadata.file_type().is_file()
                || metadata.len() != bytes.len() as u64
                || fs::read(path)? != bytes
            {
                return Err("Existing fixture output differs; inspect it before repeating".into());
            }
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let fixture = PathBuf::from(
        args.next()
            .ok_or("Expected own fixture directory and explicit emitted RPG module path")?,
    );
    let module = PathBuf::from(
        args.next()
            .ok_or("Expected explicit emitted RPG module path")?,
    );
    if args.next().is_some() {
        return Err("Extra arguments".into());
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut inputs = vec![
        load(
            "RPG",
            Role::Source,
            root.join("rpg_frontend/examples/line_amount.rpgle"),
        )?,
        load(
            "COBOL",
            Role::Source,
            root.join("rpg_frontend/native_example/tests/cobol/caller.cob"),
        )?,
        load(
            "BRIDGE",
            Role::Source,
            root.join("rpg_frontend/native_example/tests/record_bridge.c"),
        )?,
        load("DSP", Role::Dependency, fixture.join("orddsp.format-file"))?,
        load("PRT", Role::Dependency, fixture.join("ordprt.format-file"))?,
        load(
            "CONTRACT",
            Role::Dependency,
            fixture.join("ordline.rpg-record-build"),
        )?,
        load(
            "RPG_API",
            Role::Dependency,
            root.join("rpg_frontend/include/l400_rpg_v1.h"),
        )?,
        load(
            "FORMAT_API",
            Role::Dependency,
            root.join("format_bindings/include/l400_format_v1.h"),
        )?,
        load("HEADER", Role::Generated, fixture.join("ordline_records.h"))?,
        load("CGEN", Role::Generated, fixture.join("caller.c"))?,
        load("CHDR", Role::Generated, fixture.join("caller.c.h"))?,
        load("CLHDR", Role::Generated, fixture.join("caller.c.l.h"))?,
        load("ITEM", Role::Generated, fixture.join("item_storage.cpy"))?,
        load(
            "DETAIL",
            Role::Generated,
            fixture.join("detail_storage.cpy"),
        )?,
        load("MODULE", Role::Generated, module)?,
    ];
    for (id, stem, ext, role) in [
        ("OBJ_COBOL", "COBOL", "o", Role::Artifact),
        ("OBJ_C", "BRIDGE", "o", Role::Artifact),
        ("OBJ_RPG", "RPG", "o", Role::Artifact),
        ("AUX_COBOL", "COBOL", "aux", Role::Observation),
        ("CI_COBOL", "COBOL", "ci", Role::Observation),
        ("AUX_C", "BRIDGE", "aux", Role::Observation),
        ("CI_C", "BRIDGE", "ci", Role::Observation),
    ] {
        inputs.push(load(id, role, fixture.join(format!("{stem}.{ext}")))?);
    }
    let bytes = |id: &str| {
        inputs
            .iter()
            .find(|f| f.id == id)
            .map(|f| f.bytes.as_slice())
            .unwrap()
    };
    let display = CompiledFile::from_manifest(bytes("DSP"))?;
    let printer = CompiledFile::from_manifest(bytes("PRT"))?;
    let catalog = Catalog::new([display, printer])?;
    let build = RecordBuild::from_manifest(bytes("CONTRACT"), &catalog)?;
    assert_eq!(build.source().as_bytes(), bytes("RPG"));
    assert_eq!(build.header("ordline")?.as_bytes(), bytes("HEADER"));
    assert_eq!(build.rust_module("ordline")?.as_bytes(), bytes("MODULE"));
    let mut aliases = vec![];
    for input in inputs.iter().filter(|f| f.role.navigable()) {
        aliases.push((
            input
                .path
                .to_str()
                .ok_or("ASCII example paths required")?
                .into(),
            input.id.into(),
        ));
        if input.path.strip_prefix(root).is_ok() {
            aliases.push((
                input.path.strip_prefix(root)?.to_str().unwrap().into(),
                input.id.into(),
            ));
        }
        if ["ITEM", "DETAIL"].contains(&input.id) {
            aliases.push((
                input.path.file_name().unwrap().to_str().unwrap().into(),
                input.id.into(),
            ));
        }
    }
    aliases.sort();
    aliases.dedup();
    let groups = [
        SourceGroup {
            unit: "COBOL".into(),
            aux: "AUX_COBOL".into(),
            graph: "CI_COBOL".into(),
        },
        SourceGroup {
            unit: "BRIDGE".into(),
            aux: "AUX_C".into(),
            graph: "CI_C".into(),
        },
    ];
    let receipt = Receipt::capture(
        "ORDLINE",
        "GCC14.2 O0, GnuCOBOL3.2 -C -g, Rust1.99.1; declared project inputs, system headers/toolchain outside digest scope",
        &contents(&inputs),
        &aliases,
        &groups,
    )?;
    let manifest = receipt.manifest();
    let parsed = Receipt::from_manifest(&manifest)?;
    assert_eq!(parsed, receipt);
    let current = contents(&inputs);
    let verified = parsed.verify(&current)?;
    let mut view = References::new(&verified)?;
    let total = view.entries().count();
    let ready = view
        .entries()
        .filter(|e| e.availability == l400_source_tools::multifile::Availability::Ready)
        .count();
    let unmapped = total - ready;
    assert!(ready > 0 && unmapped > 0);
    let header = view
        .entries()
        .position(|e| e.kind == Kind::Call && e.unit == "BRIDGE" && e.symbol == "ordline_invoke")
        .ok_or("Missing actual generated header call site")?;
    view.select(header)?;
    let first = view.locate(&current)?;
    assert_eq!(first.file, "HEADER");
    assert!(view.open(&first).unwrap()[first.byte_offset..].starts_with("ordline_invoke"));
    let mut terminal = Terminal::new(TestBackend::new(100, 15))?;
    terminal.draw(|frame| frame.render_widget(&mut view, frame.area()))?;
    for row in terminal.backend().buffer().content.chunks(100) {
        println!(
            "{}",
            row.iter()
                .map(|c| c.symbol())
                .collect::<String>()
                .trim_end()
        );
    }
    let caller = view
        .entries()
        .position(|e| {
            e.kind == Kind::Call && e.unit == "COBOL" && e.symbol == "rpg_record_transform"
        })
        .ok_or("Missing actual generated COBOL C call site")?;
    view.select(caller)?;
    let second = view.locate(&current)?;
    assert_eq!(second.file, "CGEN");
    assert!(view.open(&second).unwrap()[second.byte_offset..].starts_with("rpg_record_transform"));
    assert_eq!(view.back(&current)?, first);
    let mut changed_header = bytes("HEADER").to_vec();
    changed_header[0] ^= 1;
    let mut changed = current.clone();
    changed.iter_mut().find(|f| f.id == "HEADER").unwrap().bytes = &changed_header;
    assert!(view.locate(&changed).is_err());
    let mut changed_object = bytes("OBJ_RPG").to_vec();
    changed_object[0] ^= 1;
    let mut changed = current.clone();
    changed
        .iter_mut()
        .find(|f| f.id == "OBJ_RPG")
        .unwrap()
        .bytes = &changed_object;
    assert!(view.locate(&changed).is_err());
    assert!(view.locate(&current[1..]).is_err());
    let path = fixture.join("ordline.build-references");
    keep_or_create(&path, manifest.as_bytes())?;
    // An explicit producer recipe, never loaded implicitly by the product CLI.
    let mut recipe = String::new();
    for input in &inputs {
        recipe.push_str(&format!("{}\t{}\n", input.id, input.path.display()));
    }
    keep_or_create(
        &fixture.join("explicit-current-files.args"),
        recipe.as_bytes(),
    )?;
    println!(
        "PASS actual RecordBuild source/schema/header/module equality; {} input/output digests; {} reference rows, {} mapped, {} unavailable; HEADER {}:{} -> CGEN {}:{} -> back; changed header/artifact and incomplete set rejected; headless Frame, no runtime",
        inputs.len(),
        total,
        ready,
        unmapped,
        first.row + 1,
        first.column + 1,
        second.row + 1,
        second.column + 1
    );
    println!("BUILD_REVISION {}", receipt.revision().hex());
    Ok(())
}
