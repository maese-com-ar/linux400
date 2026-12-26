use l400_format_bindings::{Kind, RecordBinding};
use l400_format_file::{Catalog, CompiledFile, FileName};
use l400_rpg_frontend::{
    Program,
    record_build::{Binding, RecordBuild},
};
use std::{env, fs, path::PathBuf, process::Command};
#[path = "../examples/support/response_build.rs"]
mod response_demo;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or("Missing manifest directory")?);
    let output = PathBuf::from(env::var_os("OUT_DIR").ok_or("Missing output directory")?);
    for path in [
        "../examples/dds_response.rpgle",
        "../examples/response_output.dds",
        "../../format_bindings/tests/response_native/display.dds",
        "../examples/support/response_build.rs",
        "../../format_bindings/include/l400_dspf_response_v1.h",
    ] {
        println!("cargo:rerun-if-changed={}", root.join(path).display());
    }
    let (response, catalog) = response_demo::build(response_demo::SOURCE, response_demo::DISPLAY)?;
    let manifest = response.manifest();
    let response =
        l400_rpg_frontend::response_build::ResponseBuild::from_manifest(&manifest, &catalog)?;
    fs::write(output.join("dds_response.rpg-build"), manifest)?;
    fs::write(
        output.join("dds_response.rs"),
        response.rust_module("handle")?,
    )?;
    fs::write(output.join("dds_response.h"), response.header("handle")?)?;
    let no_rows = l400_rpg_frontend::response_build::ResponseBuild::compile(
        response.base().clone(),
        "Reply",
        None,
        &catalog,
    )?;
    fs::write(
        output.join("dds_response_no_rows.h"),
        no_rows.header("handle")?,
    )?;
    for (name, source) in [
        ("arithmetic", root.join("fixtures/arithmetic.rpgle")),
        ("debug_values", root.join("../examples/debug_values.rpgle")),
        (
            "local_structures",
            root.join("../examples/local_structures.rpgle"),
        ),
        ("conditions", root.join("fixtures/conditions.rpgle")),
        ("overflow", root.join("fixtures/overflow.rpgle")),
        (
            "precision_error",
            root.join("fixtures/precision_error.rpgle"),
        ),
        (
            "arithmetic_error",
            root.join("fixtures/arithmetic_error.rpgle"),
        ),
        ("text_error", root.join("fixtures/text_error.rpgle")),
        ("empty", root.join("fixtures/empty.rpgle")),
        ("smallint", root.join("fixtures/smallint.rpgle")),
        (
            "typed_procedures",
            root.join("../examples/typed_procedures.rpgle"),
        ),
        ("loops", root.join("fixtures/loops.rpgle")),
        ("once_loops", root.join("fixtures/once_loops.rpgle")),
        (
            "reference_expressions",
            root.join("../examples/reference_expressions.rpgle"),
        ),
        ("loop_limit", root.join("fixtures/loop_limit.rpgle")),
        ("call_limit", root.join("fixtures/call_limit.rpgle")),
        ("return_error", root.join("fixtures/return_error.rpgle")),
    ] {
        println!("cargo:rerun-if-changed={}", source.display());
        let program = Program::compile(&fs::read_to_string(source)?)?;
        let module = if matches!(name, "arithmetic" | "empty" | "smallint") {
            let prefix = match name {
                "arithmetic" => "ordmath",
                "smallint" => "ordsmall",
                _ => "ordempty",
            };
            fs::write(
                output.join(format!("{prefix}.h")),
                program.c_header(prefix)?,
            )?;
            program.emit_c_module(prefix)?
        } else {
            program.emit_rust_module()?
        };
        fs::write(output.join(format!("{name}.rs")), module)?;
    }
    for (name, path) in [
        ("column_records", "../examples/column_records.rpgle"),
        ("column_invoice", "../examples/column_invoice.rpgle"),
        ("column_control", "fixtures/column_control.rpgle"),
    ] {
        let source = root.join(path);
        println!("cargo:rerun-if-changed={}", source.display());
        let program = Program::compile_fixed(&fs::read_to_string(source)?)?;
        fs::write(
            output.join(format!("{name}.rs")),
            program.emit_rust_module()?,
        )?;
    }
    for (name, path) in [
        ("sql_local_hosts", "../examples/sql_local_hosts.rpgle"),
        (
            "local_structure_sql",
            "../examples/local_structure_sql.rpgle",
        ),
        ("sql_body", "../examples/sql_body.rpgle"),
        ("sql_procedures", "../examples/sql_procedures.rpgle"),
        ("sql_effects", "fixtures/sql_effects.rpgle"),
        ("sql_alias_outputs", "fixtures/sql_alias_outputs.rpgle"),
        ("sql_expression", "fixtures/sql_expression.rpgle"),
    ] {
        let source = root.join(path);
        println!("cargo:rerun-if-changed={}", source.display());
        let program = l400_rpg_frontend::sql::SqlProgram::precompile(&fs::read_to_string(source)?)?;
        fs::write(
            output.join(format!("{name}.rs")),
            program.emit_rust_module()?,
        )?;
    }
    for (name, path) in [
        ("record_input", "../examples/record_input.rpgle"),
        (
            "local_record_buffers",
            "../examples/local_record_buffers.rpgle",
        ),
        ("record_mutations", "../examples/record_mutations.rpgle"),
        ("record_edges", "fixtures/record_edges.rpgle"),
        ("record_files", "fixtures/record_files.rpgle"),
        ("record_port", "fixtures/record_port.rpgle"),
    ] {
        let source = root.join(path);
        println!("cargo:rerun-if-changed={}", source.display());
        let program = l400_rpg_frontend::io::IoProgram::compile(&fs::read_to_string(source)?)?;
        fs::write(
            output.join(format!("{name}.rs")),
            program.emit_rust_module()?,
        )?;
    }
    for (name, path) in [
        ("sql_records", "../examples/sql_records.rpgle"),
        ("local_record_sql", "../examples/local_record_sql.rpgle"),
    ] {
        let source = root.join(path);
        println!("cargo:rerun-if-changed={}", source.display());
        let program = l400_rpg_frontend::sql::SqlProgram::precompile_with_records(
            &fs::read_to_string(source)?,
        )?;
        fs::write(
            output.join(format!("{name}.rs")),
            program.emit_rust_module()?,
        )?;
    }
    for (name, kind, format, source) in [
        (
            "orditem",
            Kind::Display,
            "ITEM",
            root.join("../../examples/order_entry_memory/display.dds"),
        ),
        (
            "orddetail",
            Kind::Printer,
            "DETAIL",
            root.join("../../examples/order_entry_memory/report.dds"),
        ),
    ] {
        println!("cargo:rerun-if-changed={}", source.display());
        let binding = RecordBinding::compile(kind, &fs::read_to_string(source)?, format)?;
        fs::write(output.join(format!("{name}.h")), binding.c_header(name)?)?;
    }
    let source_path = root.join("../examples/line_amount.rpgle");
    println!("cargo:rerun-if-changed={}", source_path.display());
    let display = CompiledFile::compile(
        FileName::new("ORDAPP", "ORDDSP")?,
        Kind::Display,
        &fs::read_to_string(root.join("../../examples/order_entry_memory/display.dds"))?,
    )?;
    let printer = CompiledFile::compile(
        FileName::new("ORDAPP", "ORDPRT")?,
        Kind::Printer,
        &fs::read_to_string(root.join("../../examples/order_entry_memory/report.dds"))?,
    )?;
    let input = Binding {
        structure: "Item".into(),
        reference: display.reference("ITEM")?,
    };
    let out = Binding {
        structure: "Detail".into(),
        reference: printer.reference("DETAIL")?,
    };
    fs::write(output.join("orddsp.format-file"), display.manifest())?;
    fs::write(output.join("ordprt.format-file"), printer.manifest())?;
    let catalog = Catalog::new([display, printer])?;
    let captured = RecordBuild::compile(
        FileName::new("ORDAPP", "ORDLINE")?,
        &fs::read_to_string(source_path)?,
        input,
        out,
        &catalog,
    )?
    .manifest();
    fs::write(output.join("ordline.rpg-record-build"), &captured)?;
    let loaded = RecordBuild::from_manifest(&captured, &catalog)?;
    fs::write(output.join("records.rs"), loaded.rust_module("ordline")?)?;
    fs::write(
        output.join("ordline.h"),
        loaded.program().c_header("ordline")?,
    )?;
    fs::write(output.join("ordline_records.h"), loaded.header("ordline")?)?;
    for path in [
        root.join("../include/l400_rpg_v1.h"),
        root.join("../../format_bindings/include/l400_format_v1.h"),
    ] {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    println!("cargo:rerun-if-env-changed=CC");
    println!("cargo:rerun-if-env-changed=AR");
    let mut objects = vec![];
    for name in [
        "native_call",
        "record_bridge",
        "response_bridge",
        "response_no_row_bridge",
    ] {
        let source = root.join(format!("tests/{name}.c"));
        println!("cargo:rerun-if-changed={}", source.display());
        let object = output.join(format!("{name}.o"));
        let status = Command::new(env::var_os("CC").unwrap_or_else(|| "cc".into()))
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic", "-c"])
            .arg(source)
            .arg("-I")
            .arg(&output)
            .arg("-I")
            .arg(root.join("../include"))
            .arg("-I")
            .arg(root.join("../../format_bindings/include"))
            .arg("-o")
            .arg(&object)
            .status()?;
        if !status.success() {
            return Err("C ABI fixture compilation failed".into());
        }
        objects.push(object);
    }
    if env::var_os("CARGO_FEATURE_COBOL_SQL_NATIVE").is_some() {
        for key in [
            "L400_COBOL_COMPILER",
            "L400_COBOL_LIBDIR",
            "COB_CFLAGS",
            "COB_CONFIG_DIR",
        ] {
            println!("cargo:rerun-if-env-changed={key}");
        }
        for (name, prefix, path) in [
            ("sql_hosts", "CSQL", "../examples/sql_hosts.cob"),
            ("sql_dml", "CSDML", "../examples/sql_dml.cob"),
            ("sql_cursor", "CCUR", "../examples/sql_cursor.cob"),
            (
                "sql_transactions",
                "CTX",
                "../examples/sql_transactions.cob",
            ),
            (
                "sql_cursor_handoff",
                "CHAND",
                "fixtures/sql_cursor_handoff.cob",
            ),
        ] {
            let source = root.join(path);
            println!("cargo:rerun-if-changed={}", source.display());
            let program = l400_rpg_frontend::cobol_sql::CobolSqlProgram::precompile(
                &fs::read_to_string(source)?,
                prefix,
            )?;
            let cobol = output.join(format!("{name}.cob"));
            let c = output.join(format!("{name}_bridge.c"));
            fs::write(&cobol, program.generated_source())?;
            fs::write(&c, program.c_source())?;
            let cobol_object = output.join(format!("{name}.o"));
            let bridge_object = output.join(format!("{name}_bridge.o"));
            let status =
                Command::new(env::var_os("L400_COBOL_COMPILER").unwrap_or_else(|| "cobc".into()))
                    .args(["-free", "-Wall", "-Wextra", "-Werror", "-c"])
                    .arg(cobol)
                    .arg("-o")
                    .arg(&cobol_object)
                    .status()?;
            if !status.success() {
                return Err("Generated COBSQL2 fixture compilation failed".into());
            }
            let status = Command::new(env::var_os("CC").unwrap_or_else(|| "cc".into()))
                .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic", "-c"])
                .arg(c)
                .arg("-o")
                .arg(&bridge_object)
                .status()?;
            if !status.success() {
                return Err("Generated COBSQL2 C bridge compilation failed".into());
            }
            objects.extend([cobol_object, bridge_object]);
        }
        if let Some(dir) = env::var_os("L400_COBOL_LIBDIR") {
            let dir = PathBuf::from(dir);
            println!("cargo:rustc-link-search=native={}", dir.display());
            println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
        }
        println!("cargo:rustc-link-lib=cob");
    }
    let status = Command::new(env::var_os("AR").unwrap_or_else(|| "ar".into()))
        .arg("crs")
        .arg(output.join("libl400_rpg_c_fixture.a"))
        .args(objects)
        .status()?;
    if !status.success() {
        return Err("C ABI fixture archive failed".into());
    }
    println!("cargo:rustc-link-search=native={}", output.display());
    println!("cargo:rustc-link-lib=static=l400_rpg_c_fixture");
    Ok(())
}
