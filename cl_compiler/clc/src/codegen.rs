// Codegen de CL utilizando Inkwell (binding LLVM de Rust)
// Solo disponible con el feature `llvm-backend`.

#[cfg(feature = "llvm-backend")]
mod closed_char;

#[cfg(feature = "llvm-backend")]
use crate::ast::*;
#[cfg(feature = "llvm-backend")]
use inkwell::builder::Builder;
#[cfg(feature = "llvm-backend")]
use inkwell::context::Context;
#[cfg(feature = "llvm-backend")]
use inkwell::module::Module;
#[cfg(feature = "llvm-backend")]
use std::path::Path;

#[cfg(feature = "llvm-backend")]
pub struct CodeGenerator<'ctx> {
    pub context: &'ctx Context,
    pub module: Module<'ctx>,
    pub builder: Builder<'ctx>,
}

#[cfg(feature = "llvm-backend")]
impl<'ctx> CodeGenerator<'ctx> {
    pub fn new(context: &'ctx Context, module_name: &str) -> Self {
        let module = context.create_module(module_name);
        let builder = context.create_builder();
        Self {
            context,
            module,
            builder,
        }
    }

    /// Generar código para el programa
    pub fn generate_program(&self, program: &Program) -> Result<(), String> {
        if !program.parameters.is_empty() {
            return Err(
                "LLVM lowering is not implemented for CL parameters; use the C backend".into(),
            );
        }
        if program
            .statements
            .iter()
            .any(|statement| !matches!(statement, Statement::Command(_)))
        {
            return Err(
                "LLVM lowering is not implemented for CL statements; use the C backend".into(),
            );
        }
        if program.statements.len() != program.commands.len()
            || !program.statements.iter().zip(&program.commands).all(
                |(statement, command)| matches!(statement, Statement::Command(other) if other == command),
            )
        {
            return Err("LLVM lowering is not implemented for inconsistent command/statement views; use the C backend".into());
        }
        // Resolve only the closed profile completely before creating any IR.
        // In this subset text values are known and variable addresses cannot
        // escape, so emitting their constants preserves the C observations.
        let messages = closed_char::messages(program)?;

        let i32_type = self.context.i32_type();
        let main_type = i32_type.fn_type(&[], false);
        let main_fn = self.module.add_function("main", main_type, None);

        let basic_block = self.context.append_basic_block(main_fn, "entry");
        self.builder.position_at_end(basic_block);

        if !messages.is_empty() {
            let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
            let signature = self.context.void_type().fn_type(&[pointer.into()], false);
            let runtime = self.module.add_function("l400_sndpgmmsg", signature, None);
            for (index, text) in messages.iter().enumerate() {
                let string = self
                    .builder
                    .build_global_string_ptr(text, &format!("message.{index}"))
                    .map_err(|error| error.to_string())?;
                self.builder
                    .build_call(runtime, &[string.as_pointer_value().into()], "")
                    .map_err(|error| error.to_string())?;
            }
        }

        // Devolver 0 para C main
        self.builder
            .build_return(Some(&i32_type.const_int(0, false)))
            .map_err(|e| e.to_string())?;

        Ok(())
    }

    // Guardar LLVM en un obj nativo .o
    pub fn emit_object_file(&self, path: &str) -> Result<(), String> {
        self.module.verify().map_err(|error| error.to_string())?;
        use inkwell::OptimizationLevel;
        use inkwell::targets::{CodeModel, InitializationConfig, RelocMode, Target, TargetMachine};

        Target::initialize_all(&InitializationConfig::default());
        let triple = TargetMachine::get_default_triple();
        let target = Target::from_triple(&triple).map_err(|e| e.to_string())?;

        let target_machine = target
            .create_target_machine(
                &triple,
                "generic",
                "",
                OptimizationLevel::Default,
                RelocMode::PIC,
                CodeModel::Default,
            )
            .ok_or("No se pudo crear el TargetMachine")?;

        let o_path = Path::new(path);
        target_machine
            .write_to_file(&self.module, inkwell::targets::FileType::Object, o_path)
            .map_err(|e| e.to_string())?;

        Ok(())
    }
}

#[cfg(all(test, feature = "llvm-backend"))]
mod tests {
    use super::*;
    use crate::{compiler::Compiler, parser::parse_file};
    use std::{fs, process::Command as ProcessCommand};

    #[test]
    fn empty_program_verifies_links_and_exits_zero() {
        let (major, minor, patch) = inkwell::support::get_llvm_version();
        assert_eq!((major, minor), (22, 1));
        println!("Linked LLVM: {major}.{minor}.{patch}");
        let program = parse_file("PGM\nENDPGM\n").unwrap();
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "empty");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let object = dir.path().join("empty.o");
        generator
            .emit_object_file(object.to_str().unwrap())
            .unwrap();
        assert_eq!(&fs::read(&object).unwrap()[..4], b"\x7fELF");
        let executable = dir.path().join("empty");
        let link = ProcessCommand::new("cc")
            .arg(&object)
            .arg("-Wl,--no-undefined")
            .arg("-o")
            .arg(&executable)
            .output()
            .unwrap();
        assert!(link.status.success(), "{link:?}");
        let run = ProcessCommand::new(&executable).output().unwrap();
        assert_eq!(run.status.code(), Some(0), "{run:?}");
        assert!(run.stdout.is_empty() && run.stderr.is_empty());
    }

    #[test]
    fn unsupported_commands_are_rejected_before_ir_is_created() {
        for commands in [
            "SNDPGMMSG MSG('not dropped') MSGTYPE(*ESCAPE)",
            "CALL PGM(QGPL/NEVER)",
            "DCL VAR(&TEXT) TYPE(*CHAR)\nCHGVAR VAR(&TEXT) VALUE(1 + 2)",
            "IF COND(1 *EQ 1) THEN(SNDPGMMSG MSG('not dropped'))",
            "DOWHILE COND(1 *EQ 0)\nSNDPGMMSG MSG('not dropped')\nENDDO",
        ] {
            let program = parse_file(&format!("PGM\n{commands}\nENDPGM\n")).unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "unsupported");
            let error = generator.generate_program(&program).unwrap_err();
            assert!(
                error.contains("LLVM lowering is not implemented"),
                "{error}"
            );
            assert!(generator.module.get_first_function().is_none());
        }
    }

    #[test]
    fn parameters_are_rejected_without_creating_an_entrypoint() {
        let mut program = parse_file("PGM\nENDPGM\n").unwrap();
        program.parameters.push("ARG".into());
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "parameters");
        let error = generator.generate_program(&program).unwrap_err();
        assert!(error.contains("parameter"), "{error}");
        assert!(generator.module.get_first_function().is_none());
    }

    #[test]
    fn statement_tree_is_never_silently_omitted() {
        let mut program = parse_file("PGM\nENDPGM\n").unwrap();
        program.statements.push(Statement::If {
            condition: Condition::Logical("FLAG".into()),
            then_branch: Vec::new(),
            else_branch: Vec::new(),
        });
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "statements");
        let error = generator.generate_program(&program).unwrap_err();
        assert!(
            error.contains("LLVM lowering is not implemented"),
            "{error}"
        );
        assert!(generator.module.get_first_function().is_none());
    }

    #[test]
    fn compiler_rejects_unsupported_code_before_touching_output() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("message.clp");
        fs::write(
            &source,
            "PGM\nSNDPGMMSG MSG('not dropped') MSGTYPE(*ESCAPE)\nENDPGM\n",
        )
        .unwrap();
        let object = dir.path().join("keep.o");
        fs::write(&object, b"preserve existing output").unwrap();
        let error =
            Compiler::compile(source.to_str().unwrap(), object.to_str().unwrap()).unwrap_err();
        assert!(
            error.contains("LLVM lowering is not implemented"),
            "{error}"
        );
        assert_eq!(fs::read(&object).unwrap(), b"preserve existing output");
    }

    #[test]
    fn literal_info_messages_generate_verified_calls_in_source_order() {
        let program = parse_file(
            "PGM\nSNDPGMMSG MSG('first')\nSNDPGMMSG MSG('') MSGTYPE(*INFO)\nSNDPGMMSG MSGTYPE('*info') MSG('last')\nENDPGM\n",
        )
        .unwrap();
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "messages");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        let runtime = generator.module.get_function("l400_sndpgmmsg").unwrap();
        assert!(runtime.get_type().get_return_type().is_none());
        assert_eq!(runtime.count_params(), 1);
        assert!(runtime.get_first_param().unwrap().is_pointer_value());
        assert!(!runtime.get_type().is_var_arg());
        let ir = generator.module.print_to_string().to_string();
        assert!(ir.contains("first\\00"), "{ir}");
        assert!(ir.contains("last\\00"), "{ir}");
        let calls = ir
            .lines()
            .filter(|line| line.contains("call void @l400_sndpgmmsg"))
            .collect::<Vec<_>>();
        assert_eq!(calls.len(), 3, "{ir}");
        for (index, call) in calls.iter().enumerate() {
            assert!(call.contains(&format!("@message.{index}")), "{ir}");
        }
    }

    #[test]
    fn positional_literals_share_the_named_message_abi_and_source_order() {
        let program =
            parse_file("PGM\nSNDPGMMSG 'first'\nSNDPGMMSG MSG('named')\nSNDPGMMSG ''\nENDPGM\n")
                .unwrap();
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "positional");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        let ir = generator.module.print_to_string().to_string();
        assert!(ir.contains("first\\00") && ir.contains("named\\00"), "{ir}");
        let calls = ir
            .lines()
            .filter(|line| line.contains("call void @l400_sndpgmmsg"))
            .collect::<Vec<_>>();
        assert_eq!(calls.len(), 3, "{ir}");
        for (index, call) in calls.iter().enumerate() {
            assert!(call.contains(&format!("@message.{index}")), "{ir}");
        }
    }

    #[test]
    fn compiler_emits_a_native_object_for_a_positional_literal() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("positional.clp");
        let object = dir.path().join("positional.o");
        fs::write(&source, "PGM\nSNDPGMMSG 'native literal'\nENDPGM\n").unwrap();
        Compiler::compile(source.to_str().unwrap(), object.to_str().unwrap()).unwrap();
        assert_eq!(&fs::read(object).unwrap()[..4], b"\x7fELF");
    }

    #[test]
    fn closed_char_defaults_and_initializers_follow_lexical_source_order() {
        let source = "PGM\nSNDPGMMSG MSG(&LATER)\nDCL VAR(&A) TYPE(*CHAR) VALUE('first')\nSNDPGMMSG MSG(&A)\nDCL VAR(&LATER) TYPE(*CHAR) VALUE('late')\nSNDPGMMSG &LATER\nDCL VAR(&EMPTY) TYPE(*CHAR)\nSNDPGMMSG MSG(&EMPTY)\nENDPGM\n";
        let program = parse_file(source).unwrap();
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "closed-char");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        let ir = generator.module.print_to_string().to_string();
        assert_eq!(ir.matches("call void @l400_sndpgmmsg").count(), 4, "{ir}");
        assert!(ir.contains("first\\00") && ir.contains("late\\00"), "{ir}");
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("closed.clp");
        let output = dir.path().join("closed.o");
        fs::write(&input, source).unwrap();
        Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).unwrap();
        assert_eq!(&fs::read(output).unwrap()[..4], b"\x7fELF");
    }

    #[test]
    fn closed_char_capacity_is_the_existing_legacy_utf8_byte_capacity() {
        for literal in ["x".repeat(1023), "é".repeat(511) + "X"] {
            assert_eq!(literal.len(), 1023);
            let program = parse_file(&format!(
                "PGM\nDCL VAR(&TEXT) TYPE(*CHAR) VALUE('{literal}')\nSNDPGMMSG MSG(&TEXT)\nENDPGM\n"
            ))
            .unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "capacity");
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
        }
        for literal in ["x".repeat(1024), "é".repeat(512)] {
            let program = parse_file(&format!(
                "PGM\nSNDPGMMSG MSG('before')\nDCL VAR(&TEXT) TYPE(*CHAR) VALUE('{literal}')\nENDPGM\n"
            )).unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "capacity-failure");
            assert!(generator.generate_program(&program).is_err());
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
    }

    #[test]
    fn closed_char_does_not_admit_numeric_types_expressions_or_control() {
        for unsupported in [
            "DCL VAR(&B) TYPE(*INT) LEN(4)",
            "DCL VAR(&B) TYPE(*DEC)",
            "DCL VAR(&B) TYPE(*INT)",
            "DCL VAR(&B) TYPE(*LGL)",
            "DCL VAR(&B)",
            "DCL VAR(&B) TYPE(*CHAR) VALUE(1 + 2)",
            "CHGVAR VAR(&A) VALUE(1 + 2)",
            "IF COND(1 *EQ 1) THEN(SNDPGMMSG MSG(&A))",
        ] {
            let program = parse_file(&format!(
                "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('first')\nSNDPGMMSG MSG(&A)\n{unsupported}\nENDPGM\n"
            )).unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "unsupported-char");
            assert!(
                generator.generate_program(&program).is_err(),
                "{unsupported}"
            );
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
    }

    #[test]
    fn closed_char_rejection_preserves_an_existing_output_object() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("too-long.clp");
        let output = dir.path().join("keep.o");
        fs::write(
            &input,
            format!(
                "PGM\nDCL VAR(&TEXT) TYPE(*CHAR) VALUE('{}')\nENDPGM\n",
                "x".repeat(1024)
            ),
        )
        .unwrap();
        fs::write(&output, b"preserve current object").unwrap();
        assert!(Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).is_err());
        assert_eq!(fs::read(output).unwrap(), b"preserve current object");
    }

    #[test]
    fn closed_char_raw_ast_cannot_bypass_declaration_preflight() {
        let var = Parameter::Named("VAR".into(), Value::Variable("A".into()));
        let kind = Parameter::Named("TYPE".into(), Value::Keyword("*CHAR".into()));
        let value = Parameter::Named("VALUE".into(), Value::StringLiteral("first".into()));
        for parameters in [
            vec![var.clone()],
            vec![var.clone(), kind.clone(), kind.clone()],
            vec![var.clone(), kind.clone(), value.clone(), value],
            vec![
                var.clone(),
                kind.clone(),
                Parameter::Named("VALUE".into(), Value::StringLiteral("a\0b".into())),
            ],
            vec![
                var.clone(),
                kind.clone(),
                Parameter::Named("VALUE".into(), Value::Variable("MISSING".into())),
            ],
            vec![
                var,
                kind,
                Parameter::Named("LEN".into(), Value::Identifier("2001".into())),
            ],
        ] {
            let mut program = parse_file(
                "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('first')\nSNDPGMMSG MSG(&A)\nENDPGM\n",
            )
            .unwrap();
            program.commands[1].parameters = parameters;
            program.statements[1] = Statement::Command(program.commands[1].clone());
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "raw-declaration");
            assert!(generator.generate_program(&program).is_err());
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
    }

    #[test]
    fn literal_changes_follow_source_order_alias_and_empty_default() {
        let source = "PGM\nCHGVAR VAR(&LATER) VALUE('before')\nSNDPGMMSG MSG(&LATER)\nDCL VAR(&LATER) TYPE(*CHAR) VALUE('init')\nSNDPGMMSG &LATER\nCHGVAR VAL(' after ') VAR(&LATER)\nSNDPGMMSG MSG(&LATER)\nCHGVAR VAR(&LATER)\nSNDPGMMSG &LATER\nCHGVAR VAR(&LATER) VALUE('')\nSNDPGMMSG MSG(&LATER)\nENDPGM\n";
        let program = parse_file(source).unwrap();
        assert_eq!(
            closed_char::messages(&program).unwrap(),
            ["before", "init", " after ", "", ""]
        );
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "literal-changes");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        assert_eq!(
            generator
                .module
                .print_to_string()
                .to_string()
                .matches("call void @l400_sndpgmmsg")
                .count(),
            5
        );
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("changes.clp");
        let output = dir.path().join("changes.o");
        fs::write(&input, source).unwrap();
        Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).unwrap();
        assert_eq!(&fs::read(output).unwrap()[..4], b"\x7fELF");
    }

    #[test]
    fn literal_change_capacity_counts_utf8_bytes_before_ir() {
        for literal in ["x".repeat(1023), "é".repeat(511) + "X"] {
            let program = parse_file(&format!(
                "PGM\nDCL VAR(&A) TYPE(*CHAR)\nCHGVAR VAR(&A) VALUE('{literal}')\nSNDPGMMSG &A\nENDPGM\n"
            )).unwrap();
            assert_eq!(closed_char::messages(&program).unwrap(), [literal.as_str()]);
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "change-byte-edge");
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
        }
        for literal in ["x".repeat(1024), "é".repeat(512)] {
            let program = parse_file(&format!(
                "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('first')\nSNDPGMMSG MSG(&A)\nCHGVAR VAR(&A) VAL('{literal}')\nENDPGM\n"
            )).unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "change-byte-overflow");
            assert!(generator.generate_program(&program).is_err());
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
    }

    #[test]
    fn known_change_raw_ast_rejects_invalid_or_unknown_assignments() {
        let var = Parameter::Named("VAR".into(), Value::Variable("A".into()));
        let value = Parameter::Named("VALUE".into(), Value::StringLiteral("new".into()));
        for parameters in [
            vec![],
            vec![value.clone()],
            vec![var.clone(), var.clone(), value.clone()],
            vec![var.clone(), value.clone(), value.clone()],
            vec![
                var.clone(),
                value,
                Parameter::Named("VAL".into(), Value::StringLiteral("other".into())),
            ],
            vec![
                var.clone(),
                Parameter::Named("VALUE".into(), Value::StringLiteral("a\0b".into())),
            ],
            vec![
                var.clone(),
                Parameter::Named("VALUE".into(), Value::Variable("MISSING".into())),
            ],
            vec![
                var.clone(),
                Parameter::Named("VALUE".into(), Value::Identifier("TEXT".into())),
            ],
            vec![
                var.clone(),
                Parameter::Named("OTHER".into(), Value::StringLiteral("text".into())),
            ],
            vec![
                var,
                Parameter::Positional(Value::StringLiteral("text".into())),
            ],
            vec![Parameter::Named(
                "VAR".into(),
                Value::Variable("MISSING".into()),
            )],
            vec![Parameter::Named("VAR".into(), Value::Variable("".into()))],
            vec![Parameter::Named(
                "VAR".into(),
                Value::Identifier("A".into()),
            )],
        ] {
            let mut program = parse_file(
                "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('first')\nSNDPGMMSG MSG(&A)\nENDPGM\n",
            )
            .unwrap();
            let command = Command {
                name: "CHGVAR".into(),
                parameters,
            };
            program.commands.insert(3, command.clone());
            program.statements.insert(3, Statement::Command(command));
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "raw-change");
            assert!(generator.generate_program(&program).is_err());
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
    }

    #[test]
    fn literal_change_overflow_preserves_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("change-too-long.clp");
        let output = dir.path().join("keep.o");
        fs::write(&input, format!("PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('first')\nSNDPGMMSG &A\nCHGVAR VAR(&A) VALUE('{}')\nENDPGM\n", "é".repeat(512))).unwrap();
        fs::write(&output, b"preserve current object").unwrap();
        assert!(Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).is_err());
        assert_eq!(fs::read(output).unwrap(), b"preserve current object");
    }

    #[test]
    fn known_char_copies_capture_values_in_lexical_order() {
        let source = "PGM\nDCL VAR(&COPY) TYPE(*CHAR) VALUE(&A)\nSNDPGMMSG &COPY\nDCL VAR(&A) TYPE(*CHAR) VALUE('first')\nCHGVAR VAR(&COPY) VAL(&A)\nCHGVAR VAR(&A) VALUE('second')\nSNDPGMMSG MSG(&COPY)\nDCL VAR(&SNAP) TYPE(*CHAR) VALUE(&A)\nSNDPGMMSG &SNAP\nCHGVAR VAR(&COPY) VALUE(&COPY)\nSNDPGMMSG &COPY\nCHGVAR VAR(&A) VALUE(&LATER)\nSNDPGMMSG &A\nDCL VAR(&LATER) TYPE(*CHAR) VALUE('last')\nSNDPGMMSG &LATER\nENDPGM\n";
        let program = parse_file(source).unwrap();
        assert_eq!(
            closed_char::messages(&program).unwrap(),
            ["", "first", "second", "first", "", "last"]
        );
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "known-copies");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("copies.clp");
        let output = dir.path().join("copies.o");
        fs::write(&input, source).unwrap();
        Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).unwrap();
        assert_eq!(&fs::read(output).unwrap()[..4], b"\x7fELF");
    }

    #[test]
    fn known_char_self_copy_and_uninitialized_declaration_preserve_current_value() {
        let program = parse_file("PGM\nDCL VAR(&SELF) TYPE(*CHAR) VALUE(&SELF)\nSNDPGMMSG &SELF\nCHGVAR VAR(&KEEP) VALUE('held')\nDCL VAR(&KEEP) TYPE(*CHAR)\nSNDPGMMSG &KEEP\nCHGVAR VAR(&SELF) VALUE(&KEEP)\nCHGVAR VAR(&KEEP)\nSNDPGMMSG &SELF\nSNDPGMMSG &KEEP\nENDPGM\n").unwrap();
        assert_eq!(
            closed_char::messages(&program).unwrap(),
            ["", "held", "held", ""]
        );
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "self-copy");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
    }

    #[test]
    fn explicit_char_capacity_uses_current_value_instead_of_source_descriptor() {
        let big = "é".repeat(1000);
        let source = format!(
            "PGM\nDCL VAR(&WIDE) TYPE(*CHAR) LEN(2000) VALUE('AB')\nDCL VAR(&NARROW) TYPE(*CHAR) LEN('02') VALUE(&WIDE)\nSNDPGMMSG &NARROW\nCHGVAR VAR(&NARROW) VALUE('é')\nSNDPGMMSG &NARROW\nCHGVAR VAR(&WIDE) VALUE('{big}')\nDCL VAR(&BIGCOPY) TYPE(*CHAR) LEN(2000) VALUE(&WIDE)\nSNDPGMMSG &BIGCOPY\nCHGVAR VAR(&NARROW)\nSNDPGMMSG &NARROW\nDCL VAR(&ONE) TYPE(*CHAR) LEN(1) VALUE('A')\nSNDPGMMSG &ONE\nENDPGM\n"
        );
        let program = parse_file(&source).unwrap();
        assert_eq!(
            closed_char::messages(&program).unwrap(),
            ["AB", "é", big.as_str(), "", "A"]
        );
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "typed-char-copies");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("typed.clp");
        let output = dir.path().join("typed.o");
        fs::write(&input, source).unwrap();
        Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).unwrap();
        assert_eq!(&fs::read(output).unwrap()[..4], b"\x7fELF");
    }

    #[test]
    fn explicit_char_byte_overflow_is_rejected_before_any_ir() {
        for commands in [
            "DCL VAR(&A) TYPE(*CHAR) LEN(1) VALUE('é')".into(),
            format!("DCL VAR(&A) TYPE(*CHAR) LEN(2000) VALUE('{}')", "x".repeat(2001)),
            "DCL VAR(&A) TYPE(*CHAR) LEN(2)\nCHGVAR VAR(&A) VAL('éX')".into(),
            "DCL VAR(&WIDE) TYPE(*CHAR) LEN(2000) VALUE('AB')\nDCL VAR(&A) TYPE(*CHAR) LEN(1) VALUE(&WIDE)".into(),
            "DCL VAR(&WIDE) TYPE(*CHAR) LEN(2000) VALUE('AB')\nDCL VAR(&A) TYPE(*CHAR) LEN(1)\nCHGVAR VAR(&A) VALUE(&WIDE)".into(),
            format!("DCL VAR(&WIDE) TYPE(*CHAR) LEN(2000) VALUE('{}')\nDCL VAR(&A) TYPE(*CHAR)\nCHGVAR VAR(&A) VALUE(&WIDE)", "x".repeat(1024)),
        ] {
            let program = parse_file(&format!("PGM\nSNDPGMMSG MSG('before')\n{commands}\nENDPGM\n")).unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "typed-overflow");
            assert!(generator.generate_program(&program).is_err(), "{commands}");
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
    }

    #[test]
    fn explicit_char_raw_length_cannot_bypass_shared_specification() {
        for length in [
            Value::Identifier("0".into()),
            Value::Identifier("2001".into()),
            Value::Identifier("-1".into()),
            Value::Variable("A".into()),
            Value::List(vec![
                Value::Identifier("1".into()),
                Value::Identifier("2".into()),
            ]),
        ] {
            let mut program =
                parse_file("PGM\nDCL VAR(&A) TYPE(*CHAR)\nSNDPGMMSG &A\nENDPGM\n").unwrap();
            program.commands[1]
                .parameters
                .push(Parameter::Named("LEN".into(), length));
            program.statements[1] = Statement::Command(program.commands[1].clone());
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "invalid-char-length");
            assert!(generator.generate_program(&program).is_err());
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
    }

    #[test]
    fn explicit_char_copy_overflow_preserves_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("copy-too-long.clp");
        let output = dir.path().join("keep.o");
        fs::write(&input, "PGM\nDCL VAR(&FROM) TYPE(*CHAR) LEN(4) VALUE('ABCD')\nDCL VAR(&TO) TYPE(*CHAR) LEN(2) VALUE('ok')\nSNDPGMMSG &TO\nCHGVAR VAR(&TO) VALUE(&FROM)\nENDPGM\n").unwrap();
        fs::write(&output, b"preserve current object").unwrap();
        assert!(Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).is_err());
        assert_eq!(fs::read(output).unwrap(), b"preserve current object");
    }

    #[test]
    fn compiler_keeps_noncharacter_descriptors_rejected_without_replacing_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("other-type.clp");
        let output = dir.path().join("keep.o");
        for declaration in [
            "DCL VAR(&A) TYPE(*INT) LEN(4)",
            "DCL VAR(&A) TYPE(*DEC) LEN(4 2)",
            "DCL VAR(&A) TYPE(*LGL) LEN(1)",
        ] {
            fs::write(
                &input,
                format!("PGM\n{declaration}\nSNDPGMMSG &A\nENDPGM\n"),
            )
            .unwrap();
            fs::write(&output, b"preserve current object").unwrap();
            let error =
                Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).unwrap_err();
            assert!(
                error.contains("LLVM lowering is not implemented"),
                "{error}"
            );
            assert_eq!(fs::read(&output).unwrap(), b"preserve current object");
        }
    }

    #[test]
    fn unsupported_message_forms_are_rejected_before_any_ir_or_partial_calls() {
        let message = Parameter::Named("MSG".into(), Value::StringLiteral("text".into()));
        for parameters in [
            vec![],
            vec![Parameter::Positional(Value::Variable("TEXT".into()))],
            vec![Parameter::Positional(Value::Identifier("TEXT".into()))],
            vec![Parameter::Positional(Value::StringLiteral("a\0b".into()))],
            vec![
                Parameter::Positional(Value::StringLiteral("first".into())),
                Parameter::Positional(Value::StringLiteral("second".into())),
            ],
            vec![
                Parameter::Positional(Value::StringLiteral("text".into())),
                message.clone(),
            ],
            vec![
                Parameter::Positional(Value::StringLiteral("text".into())),
                Parameter::Named("MSGTYPE".into(), Value::Keyword("*INFO".into())),
            ],
            vec![Parameter::Named(
                "MSG".into(),
                Value::Variable("TEXT".into()),
            )],
            vec![Parameter::Named(
                "MSG".into(),
                Value::Identifier("TEXT".into()),
            )],
            vec![Parameter::Named(
                "MSG".into(),
                Value::StringLiteral("a\0b".into()),
            )],
            vec![message.clone(), message.clone()],
            vec![
                message.clone(),
                Parameter::Named("MSGTYPE".into(), Value::Keyword("*ESCAPE".into())),
            ],
            vec![
                message.clone(),
                Parameter::Named("MSGTYPE".into(), Value::Keyword("*INQ".into())),
            ],
            vec![
                message.clone(),
                Parameter::Named("MSGTYPE".into(), Value::Variable("TYPE".into())),
            ],
            vec![
                message.clone(),
                Parameter::Named("MSGTYPE".into(), Value::Keyword("*INFO".into())),
                Parameter::Named("MSGTYPE".into(), Value::Keyword("*INFO".into())),
            ],
            vec![
                message.clone(),
                Parameter::Named("MSGF".into(), Value::Identifier("QGPL/NEVER".into())),
            ],
            vec![
                message.clone(),
                Parameter::Named("MSGID".into(), Value::Identifier("CPF9898".into())),
            ],
            vec![
                message.clone(),
                Parameter::Named("TOMSGQ".into(), Value::Identifier("QSYSOPR".into())),
            ],
        ] {
            let mut program = parse_file("PGM\nSNDPGMMSG MSG('first')\nENDPGM\n").unwrap();
            let unsupported = Command {
                name: "SNDPGMMSG".into(),
                parameters,
            };
            program.commands.insert(2, unsupported.clone());
            program
                .statements
                .insert(2, Statement::Command(unsupported));
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "unsupported-message");
            let error = generator.generate_program(&program).unwrap_err();
            assert!(
                error.contains("LLVM lowering is not implemented"),
                "{error}"
            );
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
    }

    #[test]
    fn command_and_statement_views_must_agree_before_emission() {
        for missing_commands in [true, false] {
            let mut program =
                parse_file("PGM\nSNDPGMMSG MSG('must not disappear')\nENDPGM\n").unwrap();
            if missing_commands {
                program.commands.remove(1);
            } else {
                program.statements.remove(1);
            }
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "inconsistent");
            let error = generator.generate_program(&program).unwrap_err();
            assert!(error.contains("inconsistent"), "{error}");
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
    }
}
