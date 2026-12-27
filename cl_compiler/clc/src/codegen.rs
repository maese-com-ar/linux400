// CL code generation using Inkwell (Rust bindings for LLVM)
// Available only with the llvm-backend feature.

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

/// The old numeric gate can admit only a program validated by the complete
/// closed planner. No independent broad exemption for numeric conditions.
#[cfg(feature = "llvm-backend")]
pub(crate) fn validate_closed_program(program: &Program) -> Result<(), String> {
    closed_char::plan(program).map(|_| ())
}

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

    /// Generate code for the program.
    pub fn generate_program(&self, program: &Program) -> Result<(), String> {
        if !program.parameters.is_empty() {
            return Err(
                "LLVM lowering is not implemented for CL parameters; use the C backend".into(),
            );
        }
        // Preflight both AST views, all handlers and forms before creating IR.
        let actions = closed_char::plan(program)?;

        let i32_type = self.context.i32_type();
        let main_type = i32_type.fn_type(&[], false);
        let main_fn = self.module.add_function("main", main_type, None);

        let basic_block = self.context.append_basic_block(main_fn, "entry");
        self.builder.position_at_end(basic_block);

        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let status_used = actions.iter().any(|action| {
            matches!(
                action,
                closed_char::Action::Cpf0006 | closed_char::Action::ClearStatus
            )
        });
        let status = if status_used {
            let setter = self.module.add_function(
                "l400_set_status_cpf",
                self.context.void_type().fn_type(&[pointer.into()], false),
                None,
            );
            let clearer = self.module.add_function(
                "l400_clear_status",
                self.context.void_type().fn_type(&[], false),
                None,
            );
            let finish =
                self.module
                    .add_function("l400_finish_program", i32_type.fn_type(&[], false), None);
            let cpf = self
                .builder
                .build_global_string_ptr("CPF0006", "cpf.0006")
                .map_err(|e| e.to_string())?;
            Some((setter, clearer, finish, cpf))
        } else {
            None
        };
        let finish = if let Some((_, _, finish, _)) = status.as_ref() {
            Some(*finish)
        } else if actions
            .iter()
            .any(|action| matches!(action, closed_char::Action::Return))
        {
            Some(self.module.add_function(
                "l400_finish_program",
                i32_type.fn_type(&[], false),
                None,
            ))
        } else {
            None
        };
        let mut message_index = 0;
        for action in actions {
            match action {
                closed_char::Action::Message(text) => {
                    let runtime = self
                        .module
                        .get_function("l400_sndpgmmsg")
                        .unwrap_or_else(|| {
                            self.module.add_function(
                                "l400_sndpgmmsg",
                                self.context.void_type().fn_type(&[pointer.into()], false),
                                None,
                            )
                        });
                    let string = self
                        .builder
                        .build_global_string_ptr(text, &format!("message.{message_index}"))
                        .map_err(|e| e.to_string())?;
                    self.builder
                        .build_call(runtime, &[string.as_pointer_value().into()], "")
                        .map_err(|e| e.to_string())?;
                    message_index += 1;
                }
                closed_char::Action::Cpf0006 => {
                    let (setter, _, _, cpf) = status.as_ref().ok_or("Missing status plan")?;
                    self.builder
                        .build_call(*setter, &[cpf.as_pointer_value().into()], "")
                        .map_err(|e| e.to_string())?;
                }
                closed_char::Action::Return => {} // Terminal in the prevalidated plan; finish below.
                closed_char::Action::ClearStatus => {
                    let (_, clearer, _, _) = status.as_ref().ok_or("Missing status plan")?;
                    self.builder
                        .build_call(*clearer, &[], "")
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        let exit = if let Some(finish) = finish {
            self.builder
                .build_call(finish, &[], "finish")
                .map_err(|e| e.to_string())?
                .try_as_basic_value()
                .basic()
                .ok_or("Missing finish result")?
                .into_int_value()
        } else {
            i32_type.const_int(0, false)
        };
        self.builder
            .build_return(Some(&exit))
            .map_err(|e| e.to_string())?;

        Ok(())
    }

    // Write LLVM output to a native object file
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
            .ok_or("Could not create TargetMachine")?;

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
        assert_eq!((major, minor), (23, 1));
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
            "IF COND(1 *EQ 1 *AND 1.0 *EQ 1) THEN(DO)\nSNDPGMMSG MSG('not dropped')\nENDDO",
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
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
            assert!(
                generator
                    .module
                    .get_function("l400_set_status_cpf")
                    .is_some()
            );
            assert!(
                generator
                    .module
                    .get_function("l400_finish_program")
                    .is_some()
            );
        }
    }

    #[test]
    fn closed_char_does_not_admit_numeric_types_expressions_or_dynamic_control() {
        for unsupported in [
            "DCL VAR(&B) TYPE(*INT) LEN(4)",
            "DCL VAR(&B) TYPE(*DEC)",
            "DCL VAR(&B) TYPE(*INT)",
            "DCL VAR(&B) TYPE(*LGL)",
            "DCL VAR(&B)",
            "DCL VAR(&B) TYPE(*CHAR) VALUE(1 + 2)",
            "CHGVAR VAR(&A) VALUE(1 + 2)",
            "IF COND(&A *EQ 'first') THEN(SNDPGMMSG MSG(&A))",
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
            "PGM\nDCL VAR(&TEXT) TYPE(*CHAR)\nCHGVAR VAR(&TEXT) VALUE(1 + 2)\nENDPGM\n",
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
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
            assert!(
                generator
                    .module
                    .get_function("l400_set_status_cpf")
                    .is_some()
            );
            assert!(
                generator
                    .module
                    .get_function("l400_finish_program")
                    .is_some()
            );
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
    fn unsupported_change_preserves_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("change-too-long.clp");
        let output = dir.path().join("keep.o");
        fs::write(&input, "PGM\nDCL VAR(&A) TYPE(*CHAR)\nCHGVAR VAR(&A) VALUE('new') EXTRA('not ignored')\nENDPGM\n").unwrap();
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
    fn explicit_char_byte_overflow_plans_runtime_cpf() {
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
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
            assert!(generator.module.get_function("l400_set_status_cpf").is_some());
            assert!(generator.module.get_function("l400_finish_program").is_some());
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
    fn unsupported_handler_preserves_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("copy-too-long.clp");
        let output = dir.path().join("keep.o");
        fs::write(
            &input,
            include_str!("../tests/fixtures/cpf-monmsg/CM11.clp"),
        )
        .unwrap();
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
    fn closed_char_monitors_follow_the_c_cases_and_keep_prior_values() {
        for (source, expected) in [
            (
                include_str!("../tests/fixtures/cpf-monmsg/CM01.clp"),
                vec!["HANDLED", "ok"],
            ),
            (
                include_str!("../tests/fixtures/cpf-monmsg/CM03.clp"),
                vec!["DECL", ""],
            ),
            (
                include_str!("../tests/fixtures/cpf-monmsg/CM04.clp"),
                vec!["GENERIC", "ok"],
            ),
            (
                include_str!("../tests/fixtures/cpf-monmsg/CM05.clp"),
                vec!["BEGIN", "PROGRAM", "ok"],
            ),
            (
                include_str!("../tests/fixtures/cpf-monmsg/CM06.clp"),
                vec!["FIRST", "ok"],
            ),
            (
                include_str!("../tests/fixtures/cpf-monmsg/CM07.clp"),
                vec!["FIRST_GENERIC", "ok"],
            ),
            (
                include_str!("../tests/fixtures/cpf-monmsg/CM09.clp"),
                vec!["ok"],
            ),
            (
                include_str!("../tests/fixtures/cpf-monmsg/CM10.clp"),
                vec!["X"],
            ),
        ] {
            let program = parse_file(source).unwrap();
            assert_eq!(
                closed_char::messages(&program).unwrap(),
                expected,
                "{source}"
            );
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "closed-monitors");
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join("monitor.clp");
            let output = dir.path().join("monitor.o");
            fs::write(&input, source).unwrap();
            Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).unwrap();
            assert_eq!(&fs::read(output).unwrap()[..4], b"\x7fELF");
        }
    }

    #[test]
    fn unhandled_and_handler_failure_stop_before_later_messages() {
        for source in [
            include_str!("../tests/fixtures/cpf-monmsg/CM02.clp"),
            include_str!("../tests/fixtures/cpf-monmsg/CM08.clp"),
        ] {
            let program = parse_file(source).unwrap();
            assert!(closed_char::messages(&program).unwrap().is_empty());
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "uncaught");
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
            let ir = generator.module.print_to_string().to_string();
            assert!(ir.contains("call i32 @l400_finish_program"), "{ir}");
            assert!(!ir.contains("AFTER") && !ir.contains("SECOND"), "{ir}");
        }
    }

    #[test]
    fn monitor_views_and_unknown_raw_keywords_cannot_bypass_preflight() {
        for change_statement in [true, false] {
            let mut program =
                parse_file(include_str!("../tests/fixtures/cpf-monmsg/CM01.clp")).unwrap();
            if change_statement {
                let Statement::MonMsg { msgid, .. } = &mut program.statements[3] else {
                    panic!("fixture changed")
                };
                *msgid = "CPF1234".into();
            } else {
                let monitor = program
                    .commands
                    .iter_mut()
                    .find(|c| c.name == "MONMSG")
                    .unwrap();
                monitor.parameters.push(Parameter::Named(
                    "OTHER".into(),
                    Value::StringLiteral("not dropped".into()),
                ));
            }
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "bad-monitor-view");
            assert!(generator.generate_program(&program).is_err());
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
    }

    #[test]
    fn unused_program_monitor_keeps_empty_program_linkable_without_runtime() {
        let program = parse_file("PGM\nMONMSG MSGID(CPF0006)\nENDPGM\n").unwrap();
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "unused-monitor");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let object = dir.path().join("empty.o");
        let binary = dir.path().join("empty");
        generator
            .emit_object_file(object.to_str().unwrap())
            .unwrap();
        let link = ProcessCommand::new("cc")
            .arg(&object)
            .arg("-Wl,--no-undefined")
            .arg("-o")
            .arg(&binary)
            .output()
            .unwrap();
        assert!(link.status.success(), "{link:?}");
        let run = ProcessCommand::new(binary).output().unwrap();
        assert_eq!(run.status.code(), Some(0));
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
    fn closed_return_ends_the_pgm_with_finish_without_failure_state() {
        let program = parse_file(include_str!("../tests/fixtures/closed-return/R01.clp")).unwrap();
        assert_eq!(closed_char::messages(&program).unwrap(), ["BEFORE"]);
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "return-pgm");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        let ir = generator.module.print_to_string().to_string();
        assert!(ir.contains("call i32 @l400_finish_program"), "{ir}");
        assert!(!ir.contains("AFTER"), "{ir}");
        assert!(
            generator
                .module
                .get_function("l400_set_status_cpf")
                .is_none()
        );
        let empty = parse_file("PGM\nRETURN\nDCL VAR(&A) TYPE(*CHAR) LEN(1) VALUE('AB')\nENDPGM\n")
            .unwrap();
        let empty_context = Context::create();
        let empty_generator = CodeGenerator::new(&empty_context, "return-empty");
        empty_generator.generate_program(&empty).unwrap();
        empty_generator.module.verify().unwrap();
        assert!(
            empty_generator
                .module
                .get_function("l400_finish_program")
                .is_some()
        );
    }

    #[test]
    fn return_from_command_or_program_monitor_ends_the_whole_pgm() {
        for (source, expected) in [
            (
                include_str!("../tests/fixtures/closed-return/R02.clp"),
                vec!["BEFORE"],
            ),
            (
                include_str!("../tests/fixtures/closed-return/R03.clp"),
                vec![],
            ),
        ] {
            let program = parse_file(source).unwrap();
            assert_eq!(closed_char::messages(&program).unwrap(), expected);
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "return-handler");
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
            let ir = generator.module.print_to_string().to_string();
            assert!(!ir.contains("AFTER"), "{ir}");
            assert_eq!(
                ir.matches("call void @l400_clear_status").count(),
                1,
                "{ir}"
            );
            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join("return.clp");
            let output = dir.path().join("return.o");
            fs::write(&input, source).unwrap();
            Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).unwrap();
            assert_eq!(&fs::read(output).unwrap()[..4], b"\x7fELF");
        }
    }

    #[test]
    fn unreachable_return_does_not_clear_an_unhandled_error() {
        let program = parse_file(include_str!("../tests/fixtures/closed-return/R04.clp")).unwrap();
        assert_eq!(closed_char::messages(&program).unwrap(), ["BEFORE"]);
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "unreached-return");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        let ir = generator.module.print_to_string().to_string();
        assert_eq!(
            ir.matches("call void @l400_set_status_cpf").count(),
            1,
            "{ir}"
        );
        assert!(
            !ir.contains("call void @l400_clear_status") && !ir.contains("AFTER"),
            "{ir}"
        );
    }

    #[test]
    fn unsupported_unreachable_code_after_return_keeps_output_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("unreachable.clp");
        let output = dir.path().join("keep.o");
        for source in [
            "PGM\nRETURN\nCALL PGM(QGPL/NEVER)\nENDPGM\n",
            "PGM\nRETURN\nMONMSG MSGID(CPF0006) EXEC(CALL PGM(QGPL/NEVER))\nENDPGM\n",
        ] {
            let program = parse_file(source).unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "unreached-unsupported");
            assert!(generator.generate_program(&program).is_err());
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
            fs::write(&input, source).unwrap();
            fs::write(&output, b"keep old object").unwrap();
            assert!(Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).is_err());
            assert_eq!(fs::read(&output).unwrap(), b"keep old object");
        }
    }

    #[test]
    fn raw_return_operands_cannot_bypass_the_no_value_contract() {
        for parameters in [
            vec![Parameter::Positional(Value::Identifier("0".into()))],
            vec![Parameter::Named(
                "RTNVAL".into(),
                Value::Identifier("0".into()),
            )],
        ] {
            let mut program = parse_file("PGM\nRETURN\nENDPGM\n").unwrap();
            program.commands[1].parameters = parameters;
            program.statements[1] = Statement::Command(program.commands[1].clone());
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "raw-return");
            assert!(generator.generate_program(&program).is_err());
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
    }

    #[test]
    fn closed_inline_integer_if_preserves_all_relational_aliases_and_signs() {
        let program = parse_file(include_str!("../tests/fixtures/closed-if/I01.clp")).unwrap();
        let mut expected: Vec<String> = (0..18).map(|i| format!("TRUE{i}")).collect();
        expected.extend(["SIGNED".into(), "ZERO".into()]);
        assert_eq!(closed_char::messages(&program).unwrap(), expected);
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "closed-if");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        assert!(
            !generator
                .module
                .print_to_string()
                .to_string()
                .contains("BAD_FALSE")
        );
    }

    #[test]
    fn closed_inline_if_then_return_and_capacity_error_preserve_whole_pgm_flow() {
        for (source, expected) in [
            (
                include_str!("../tests/fixtures/closed-if/I02.clp"),
                vec!["BEFORE"],
            ),
            (
                include_str!("../tests/fixtures/closed-if/I03.clp"),
                vec!["OK"],
            ),
            (
                include_str!("../tests/fixtures/closed-if/I04.clp"),
                vec!["BEFORE"],
            ),
        ] {
            let program = parse_file(source).unwrap();
            assert_eq!(closed_char::messages(&program).unwrap(), expected);
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "if-control");
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
            assert!(
                !generator
                    .module
                    .print_to_string()
                    .to_string()
                    .contains("AFTER")
            );
            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join("if.clp");
            let output = dir.path().join("if.o");
            fs::write(&input, source).unwrap();
            Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).unwrap();
            assert_eq!(&fs::read(output).unwrap()[..4], b"\x7fELF");
        }
        let program = parse_file("PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(2) VALUE('ok')\nIF COND(1 *EQ 1) THEN(CHGVAR VAR(&A) VALUE('new'))\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG(&A))\nSNDPGMMSG MSG('END')\nENDPGM\n").unwrap();
        assert_eq!(closed_char::messages(&program).unwrap(), ["ok", "END"]);
    }

    #[test]
    fn closed_inline_if_then_assignments_follow_lexical_path() {
        let program = parse_file("PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('first')\nIF COND(0 *EQ 1) THEN(CHGVAR VAR(&A) VALUE('skipped'))\nSNDPGMMSG MSG(&A)\nIF COND(-1 *LT 0) THEN(CHGVAR VAR(&A) VALUE('chosen'))\nSNDPGMMSG MSG(&A)\nENDPGM\n").unwrap();
        assert_eq!(
            closed_char::messages(&program).unwrap(),
            ["first", "chosen"]
        );
    }

    #[test]
    fn closed_inline_if_rejects_hidden_effects_and_unknown_predicates_before_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("if.clp");
        let output = dir.path().join("keep.o");
        for commands in [
            "IF COND(0 *EQ 1) THEN(CALL PGM(QGPL/NEVER))",
            "IF COND(0 *EQ 1) THEN(IF COND(&A *EQ 1) THEN(RETURN))",
            "IF COND(&A *EQ 1) THEN(RETURN)",
            "RETURN\nIF COND(&A *EQ 1) THEN(RETURN)",
            "IF COND(&A *EQ 1) THEN(DO)\nRETURN\nENDDO",
            "MONMSG MSGID(CPF0006) EXEC(IF COND(1 *EQ 1 *AND 1.0 *EQ 1) THEN(RETURN))",
            "IF COND(1 *EQ 1 *AND 1.0 *EQ 1) THEN(RETURN)",
        ] {
            let source = format!("PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('1')\n{commands}\nENDPGM\n");
            let program = parse_file(&source).unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "hidden-if");
            assert!(generator.generate_program(&program).is_err(), "{source}");
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
            fs::write(&input, source).unwrap();
            fs::write(&output, b"preserve object").unwrap();
            assert!(Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).is_err());
            assert_eq!(fs::read(&output).unwrap(), b"preserve object");
        }
    }

    #[test]
    fn closed_inline_if_requires_matching_predicate_child_and_raw_parameters() {
        let original = parse_file("PGM\nIF COND(1 *EQ 1) THEN(RETURN)\nENDPGM\n").unwrap();
        for change in 0..5 {
            let mut program = original.clone();
            match change {
                0 => {
                    if let Statement::If { condition, .. } = &mut program.statements[1] {
                        *condition = crate::conditions::parse(&Value::List(vec![
                            Value::Identifier("0".into()),
                            Value::Keyword("*EQ".into()),
                            Value::Identifier("1".into()),
                        ]))
                        .unwrap();
                    }
                }
                1 => {
                    if let Statement::If { then_branch, .. } = &mut program.statements[1] {
                        *then_branch = vec![Statement::Command(Command {
                            name: "SNDPGMMSG".into(),
                            parameters: vec![Parameter::Named(
                                "MSG".into(),
                                Value::StringLiteral("hidden".into()),
                            )],
                        })];
                    }
                }
                2 => program.commands[2].parameters.push(Parameter::Named(
                    "OTHER".into(),
                    Value::Identifier("1".into()),
                )),
                3 => {
                    program.commands.remove(1);
                }
                _ => {
                    if let Statement::If { else_branch, .. } = &mut program.statements[1] {
                        *else_branch = vec![Statement::Command(program.commands[1].clone())];
                    }
                }
            }
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "inconsistent-if");
            assert!(generator.generate_program(&program).is_err(), "{program:?}");
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
    }

    #[test]
    fn closed_inline_if_rejects_noninteger_or_out_of_subset_literals() {
        for operand in [
            "1.0",
            "1e1",
            "1000000000000000",
            "-1000000000000000",
            "'1'",
            "bad",
        ] {
            let program = parse_file(&format!(
                "PGM\nIF COND({operand} *EQ 1) THEN(RETURN)\nENDPGM\n"
            ))
            .unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "unsupported-integer");
            assert!(generator.generate_program(&program).is_err(), "{operand}");
            assert!(generator.module.get_first_function().is_none());
        }
    }

    #[test]
    fn conditional_monitor_false_true_assignment_and_program_return_follow_c_flow() {
        for (source, expected) in [
            (
                include_str!("../tests/fixtures/handler-if/H01.clp"),
                vec!["OK"],
            ),
            (include_str!("../tests/fixtures/handler-if/H02.clp"), vec![]),
            (
                include_str!("../tests/fixtures/handler-if/H03.clp"),
                vec!["FIX", "END"],
            ),
        ] {
            let program = parse_file(source).unwrap();
            assert_eq!(closed_char::messages(&program).unwrap(), expected);
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "conditional-handler");
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
            let ir = generator.module.print_to_string().to_string();
            assert!(!ir.contains("BAD_"), "{ir}");
            assert_eq!(
                ir.matches("call void @l400_clear_status").count(),
                1,
                "{ir}"
            );
            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join("handler.clp");
            let output = dir.path().join("handler.o");
            fs::write(&input, source).unwrap();
            Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).unwrap();
            assert_eq!(&fs::read(output).unwrap()[..4], b"\x7fELF");
        }
    }

    #[test]
    fn conditional_monitor_failed_then_propagates_once_without_next_handler() {
        let program = parse_file(include_str!("../tests/fixtures/handler-if/H04.clp")).unwrap();
        assert_eq!(closed_char::messages(&program).unwrap(), ["BEFORE"]);
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "failed-handler-if");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        let ir = generator.module.print_to_string().to_string();
        assert_eq!(
            ir.matches("call void @l400_set_status_cpf").count(),
            2,
            "{ir}"
        );
        assert_eq!(
            ir.matches("call void @l400_clear_status").count(),
            1,
            "{ir}"
        );
        assert!(!ir.contains("BAD_"), "{ir}");
    }

    #[test]
    fn conditional_monitor_requires_exact_flattened_descendant_view() {
        let original =
            parse_file("PGM\nMONMSG MSGID(CPF0006) EXEC(IF COND(1 *EQ 1) THEN(RETURN))\nENDPGM\n")
                .unwrap();
        for change in 0..3 {
            let mut program = original.clone();
            match change {
                0 => {
                    program.commands.remove(2);
                }
                1 => {
                    program.commands[2] = Command {
                        name: "SNDPGMMSG".into(),
                        parameters: vec![Parameter::Named(
                            "MSG".into(),
                            Value::StringLiteral("hidden".into()),
                        )],
                    }
                }
                _ => {
                    if let Statement::MonMsg {
                        exec: Some(command),
                        ..
                    } = &mut program.statements[1]
                    {
                        command.parameters.push(Parameter::Named(
                            "OTHER".into(),
                            Value::Identifier("1".into()),
                        ));
                    }
                }
            }
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "mismatch-handler-if");
            assert!(generator.generate_program(&program).is_err(), "{program:?}");
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
    }

    #[test]
    fn conditional_monitor_unreached_then_still_validates_supported_source() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("handler.clp");
        let output = dir.path().join("keep.o");
        for then in [
            "CALL PGM(QGPL/NEVER)",
            "SNDPGMMSG MSG('x') OTHER(1)",
            "IF COND(1 *EQ 1 *AND 1.0 *EQ 1) THEN(RETURN)",
        ] {
            let source =
                format!("PGM\nMONMSG MSGID(CPF0006) EXEC(IF COND(0 *EQ 1) THEN({then}))\nENDPGM\n");
            let program = parse_file(&source).unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "hidden-handler-effect");
            assert!(generator.generate_program(&program).is_err());
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
            fs::write(&input, source).unwrap();
            fs::write(&output, b"preserve object").unwrap();
            assert!(Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).is_err());
            assert_eq!(fs::read(&output).unwrap(), b"preserve object");
        }
    }

    #[test]
    fn nested_closed_inline_if_preserves_selection_return_and_failed_handler() {
        for (source, expected) in [
            (
                include_str!("../tests/fixtures/nested-if/N01.clp"),
                vec!["new", "DEPTH32"],
            ),
            (
                include_str!("../tests/fixtures/nested-if/N02.clp"),
                vec!["BEFORE"],
            ),
        ] {
            let program = parse_file(source).unwrap();
            assert_eq!(closed_char::messages(&program).unwrap(), expected);
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "nested-closed-if");
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
            assert!(
                !generator
                    .module
                    .print_to_string()
                    .to_string()
                    .contains("BAD_")
            );
            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join("nested.clp");
            let output = dir.path().join("nested.o");
            fs::write(&input, source).unwrap();
            Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).unwrap();
            assert_eq!(&fs::read(output).unwrap()[..4], b"\x7fELF");
        }
    }

    #[test]
    fn nested_closed_inline_if_retains_shared_parser_embedding_boundary() {
        let wrap = |n: usize| {
            let mut leaf = "RETURN".to_string();
            for _ in 0..n {
                leaf = format!("IF COND(1 *EQ 1) THEN({leaf})");
            }
            leaf
        };
        for (handler, allowed) in [(false, 32), (true, 31)] {
            let source = |n| {
                let body = if handler {
                    format!("MONMSG MSGID(CPF0006) EXEC({})", wrap(n))
                } else {
                    wrap(n)
                };
                format!("PGM\n{body}\nENDPGM\n")
            };
            let program = parse_file(&source(allowed)).unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "bounded-closed-if");
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
            assert!(parse_file(&source(allowed + 1)).is_err());
        }
    }

    #[test]
    fn nested_closed_if_preflight_checks_hidden_commands_and_complete_views() {
        let source = "PGM\nIF COND(0 *EQ 1) THEN(IF COND(1 *EQ 1) THEN(RETURN))\nENDPGM\n";
        let original = parse_file(source).unwrap();
        for change in 0..3 {
            let mut program = original.clone();
            match change {
                0 => {
                    program.commands.remove(2);
                }
                1 => program.commands[2].name = "CALL".into(),
                _ => {
                    program.commands[1].parameters.push(Parameter::Named(
                        "OTHER".into(),
                        Value::Identifier("1".into()),
                    ));
                    if let Statement::If { then_branch, .. } = &mut program.statements[1] {
                        then_branch[0] = Statement::Command(program.commands[1].clone());
                    }
                }
            }
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "hidden-nested-view");
            assert!(generator.generate_program(&program).is_err());
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
        }
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("nested.clp");
        let output = dir.path().join("keep.o");
        let source =
            "PGM\nIF COND(0 *EQ 1) THEN(IF COND(1 *EQ 1) THEN(CALL PGM(QGPL/NEVER)))\nENDPGM\n";
        let program = parse_file(source).unwrap();
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "hidden-nested-call");
        assert!(generator.generate_program(&program).is_err());
        assert!(generator.module.get_first_function().is_none());
        fs::write(&input, source).unwrap();
        fs::write(&output, b"preserve object").unwrap();
        assert!(Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).is_err());
        assert_eq!(fs::read(output).unwrap(), b"preserve object");
    }

    #[test]
    fn identical_nested_if_views_resolve_the_current_known_variable_value() {
        let source = "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('A')\nDCL VAR(&B) TYPE(*CHAR) VALUE('B')\nIF COND(1 *EQ 1) THEN(IF COND(1 *EQ 1) THEN(CHGVAR VAR(&A) VALUE(&B)))\nSNDPGMMSG MSG(&A)\nCHGVAR VAR(&B) VALUE('C')\nIF COND(1 *EQ 1) THEN(IF COND(1 *EQ 1) THEN(CHGVAR VAR(&A) VALUE(&B)))\nSNDPGMMSG MSG(&A)\nENDPGM\n";
        assert_eq!(
            closed_char::messages(&parse_file(source).unwrap()).unwrap(),
            ["B", "C"]
        );
    }

    #[test]
    fn raw_command_if_cannot_hide_an_unflattened_false_descendant() {
        let parsed = parse_file(
            "PGM\nIF COND(0 *EQ 1) THEN(IF COND(1 *EQ 1) THEN(CALL PGM(QGPL/NEVER)))\nENDPGM\n",
        )
        .unwrap();
        let commands = vec![
            parsed.commands[0].clone(),
            parsed.commands[3].clone(),
            parsed.commands[4].clone(),
        ];
        assert_eq!(commands[1].name, "IF");
        let program = Program {
            statements: commands.iter().cloned().map(Statement::Command).collect(),
            commands,
            parameters: vec![],
        };
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "unflattened-if");
        assert!(generator.generate_program(&program).is_err());
        assert!(generator.module.get_first_function().is_none());
        assert!(generator.module.get_first_global().is_none());
    }

    #[test]
    fn closed_block_else_selects_values_monitors_and_pgm_return_in_c_order() {
        let source = include_str!("../tests/fixtures/block-else/B01.clp");
        let program = parse_file(source).unwrap();
        assert_eq!(
            closed_char::messages(&program).unwrap(),
            ["THEN", "new", "HANDLED", "new", "fix", "RETURN"]
        );
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "block-else");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        assert!(
            !generator
                .module
                .print_to_string()
                .to_string()
                .contains("BAD_")
        );
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("block.clp");
        let output = dir.path().join("block.o");
        fs::write(&input, source).unwrap();
        Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).unwrap();
        assert_eq!(&fs::read(output).unwrap()[..4], b"\x7fELF");
    }

    #[test]
    fn closed_block_failed_outer_handler_never_falls_through_or_replays() {
        let program = parse_file(include_str!("../tests/fixtures/block-else/B02.clp")).unwrap();
        assert_eq!(closed_char::messages(&program).unwrap(), ["BEFORE"]);
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "block-failure");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        let ir = generator.module.print_to_string().to_string();
        assert_eq!(ir.matches("call void @l400_set_status_cpf").count(), 2);
        assert_eq!(ir.matches("call void @l400_clear_status").count(), 1);
        assert!(!ir.contains("BAD_"));
    }

    #[test]
    fn closed_block_program_and_compound_monitor_scopes_match_c() {
        for (outer, expected) in [
            ("", vec!["PROGRAM", "INNER_AFTER", "TOP"]),
            (
                "MONMSG MSGID(CPF0010) EXEC(SNDPGMMSG MSG('BAD_LOCAL'))\n",
                vec!["PROGRAM", "TOP"],
            ),
        ] {
            let source = format!(
                "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(2) VALUE('OK')\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('PROGRAM'))\nIF COND(1 *EQ 1) THEN(DO)\nCHGVAR VAR(&A) VALUE('ABC')\nSNDPGMMSG MSG('INNER_AFTER')\nENDDO\n{outer}SNDPGMMSG MSG('TOP')\nENDPGM\n"
            );
            assert_eq!(
                closed_char::messages(&parse_file(&source).unwrap()).unwrap(),
                expected
            );
        }
        let source = "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(2) VALUE('OK')\nIF COND(1 *EQ 1) THEN(DO)\nCHGVAR VAR(&A) VALUE('ABC')\nMONMSG MSGID(CPF0006) EXEC(CHGVAR VAR(&A) VALUE('XYZ'))\nSNDPGMMSG MSG('BAD_INNER')\nENDDO\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('OUTER'))\nSNDPGMMSG MSG('TOP')\nENDPGM\n";
        assert_eq!(
            closed_char::messages(&parse_file(source).unwrap()).unwrap(),
            ["OUTER", "TOP"]
        );
    }

    #[test]
    fn closed_block_return_exits_the_whole_pgm_from_either_selected_branch() {
        for condition in ["1 *EQ 1", "0 *EQ 1"] {
            let source = format!(
                "PGM\nSNDPGMMSG MSG('BEFORE')\nIF COND({condition}) THEN(DO)\nRETURN\nSNDPGMMSG MSG('BAD_THEN')\nELSE\nRETURN\nSNDPGMMSG MSG('BAD_ELSE')\nENDDO\nSNDPGMMSG MSG('BAD_AFTER')\nENDPGM\n"
            );
            let program = parse_file(&source).unwrap();
            assert_eq!(closed_char::messages(&program).unwrap(), ["BEFORE"]);
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "block-return");
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
            let ir = generator.module.print_to_string().to_string();
            assert!(!ir.contains("BAD_"));
            assert!(ir.contains("call i32 @l400_finish_program"));
        }
    }

    #[test]
    fn closed_block_preflight_validates_both_branches_raw_predicate_and_inventory() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("block.clp");
        let output = dir.path().join("keep.o");
        for body in [
            "IF COND(0 *EQ 1) THEN(DO)\nCALL PGM(QGPL/NEVER)\nENDDO",
            "IF COND(1 *EQ 1) THEN(DO)\nRETURN\nELSE\nCALL PGM(QGPL/NEVER)\nENDDO",
            "IF COND(0 *EQ 1) THEN(DO)\nDCL VAR(&N) TYPE(*INT) LEN(4)\nENDDO",
        ] {
            let source = format!("PGM\n{body}\nENDPGM\n");
            let program = parse_file(&source).unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "block-hidden");
            assert!(generator.generate_program(&program).is_err());
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
            fs::write(&input, source).unwrap();
            fs::write(&output, b"preserve object").unwrap();
            assert!(Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).is_err());
            assert_eq!(fs::read(&output).unwrap(), b"preserve object");
        }
        let original = parse_file("PGM\nIF COND(1 *EQ 1) THEN(DO)\nSNDPGMMSG MSG('then')\nELSE\nSNDPGMMSG MSG('else')\nENDDO\nENDPGM\n").unwrap();
        for change in 0..3 {
            let mut program = original.clone();
            if change == 0 {
                program.commands.remove(2);
            } else if change == 2 {
                program.commands[1].parameters.push(Parameter::Named(
                    "OTHER".into(),
                    Value::Identifier("1".into()),
                ));
            } else if let Statement::If { condition, .. } = &mut program.statements[1] {
                *condition = crate::conditions::parse(&Value::List(vec![
                    Value::Identifier("0".into()),
                    Value::Keyword("*EQ".into()),
                    Value::Identifier("1".into()),
                ]))
                .unwrap();
            }
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "block-mismatch");
            assert!(generator.generate_program(&program).is_err());
            assert!(generator.module.get_first_function().is_none());
        }
    }

    #[test]
    fn closed_structured_block_depth_is_bounded_without_changing_the_parser() {
        for depth in [32, 33] {
            let source = format!(
                "PGM\n{}SNDPGMMSG MSG('LEAF')\n{}ENDPGM\n",
                "IF COND(1 *EQ 1) THEN(DO)\n".repeat(depth),
                "ENDDO\n".repeat(depth)
            );
            let program = parse_file(&source).unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "block-depth");
            if depth == 32 {
                generator.generate_program(&program).unwrap();
                generator.module.verify().unwrap();
            } else {
                assert!(generator.generate_program(&program).is_err());
                assert!(generator.module.get_first_function().is_none());
            }
        }
    }

    #[test]
    fn closed_block_failed_program_handler_is_not_retried_by_unmonitored_parents() {
        for depth in [1, 3] {
            let source = format!(
                "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(2) VALUE('OK')\nMONMSG MSGID(CPF0006) EXEC(CHGVAR VAR(&A) VALUE('XYZ'))\nSNDPGMMSG MSG('BEFORE')\n{}CHGVAR VAR(&A) VALUE('ABC')\n{}SNDPGMMSG MSG('BAD_AFTER')\nENDPGM\n",
                "IF COND(1 *EQ 1) THEN(DO)\n".repeat(depth),
                "ENDDO\n".repeat(depth)
            );
            let program = parse_file(&source).unwrap();
            assert_eq!(closed_char::messages(&program).unwrap(), ["BEFORE"]);
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "no-program-handler-retry");
            generator.generate_program(&program).unwrap();
            generator.module.verify().unwrap();
            let ir = generator.module.print_to_string().to_string();
            assert_eq!(
                ir.matches("call void @l400_set_status_cpf").count(),
                2,
                "{ir}"
            );
            assert_eq!(
                ir.matches("call void @l400_clear_status").count(),
                1,
                "{ir}"
            );
        }
    }

    #[test]
    fn closed_logical_truth_values_branches_and_effects_match_c() {
        let program = parse_file(include_str!("../tests/fixtures/known-logical/G01.clp")).unwrap();
        assert_eq!(
            closed_char::messages(&program).unwrap(),
            [
                "NOT_0_TRUE",
                "NOT_1_FALSE",
                "AND_00_FALSE",
                "AND_01_FALSE",
                "AND_10_FALSE",
                "AND_11_TRUE",
                "OR_00_FALSE",
                "OR_01_TRUE",
                "OR_10_TRUE",
                "OR_11_TRUE",
                "PRECEDENCE_TRUE",
                "GROUP_FALSE",
                "NOT_BINDING_FALSE",
                "NOT_GROUP_TRUE",
                "SIGNED_BOUNDARY_TRUE",
                "ALIASES_TRUE",
                "UNARY_32_TRUE",
                "LEAVES_64_TRUE",
                "hi",
                "HANDLED",
                "hi",
            ]
        );
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "known-logical");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        assert!(
            !generator
                .module
                .print_to_string()
                .to_string()
                .contains("BAD_")
        );
    }

    #[test]
    fn closed_logical_compiler_gate_accepts_only_the_closed_plan() {
        let dir = tempfile::tempdir().unwrap();
        for (i, condition) in [
            "*NOT (1 *EQ 0)",
            "1 *EQ 1 *AND 2 *GT 1",
            "1 *EQ 0 *OR 2 *GT 1",
        ]
        .iter()
        .enumerate()
        {
            let input = dir.path().join(format!("logic{i}.clp"));
            let output = dir.path().join(format!("logic{i}.o"));
            fs::write(
                &input,
                format!("PGM\nIF COND({condition}) THEN(RETURN)\nENDPGM\n"),
            )
            .unwrap();
            Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).unwrap();
            assert_eq!(&fs::read(output).unwrap()[..4], b"\x7fELF");
        }
    }

    #[test]
    fn closed_logical_preflight_checks_skipped_operands_and_hidden_effects() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("hidden.clp");
        let output = dir.path().join("keep.o");
        for body in [
            "IF COND(1 *EQ 0 *AND &A *EQ 1) THEN(RETURN)",
            "IF COND(1 *EQ 1 *OR &A *EQ 1) THEN(RETURN)",
            "IF COND(1 *EQ 0 *AND 1000000000000000 *EQ 1) THEN(RETURN)",
            "IF COND(1 *EQ 1 *OR 1.0 *EQ 1) THEN(RETURN)",
            "IF COND(*NOT (&A *EQ 1)) THEN(RETURN)",
            "IF COND(1 *EQ 0 *AND 1 *EQ 1) THEN(CALL PGM(QGPL/NEVER))",
            "RETURN\nIF COND(1 *EQ 1 *OR 1 *EQ 0) THEN(SNDPGMMSG MSG('x') OTHER(1))",
        ] {
            let source = format!("PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('1')\n{body}\nENDPGM\n");
            let program = parse_file(&source).unwrap();
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "logical-hidden");
            assert!(generator.generate_program(&program).is_err(), "{source}");
            assert!(generator.module.get_first_function().is_none());
            assert!(generator.module.get_first_global().is_none());
            fs::write(&input, source).unwrap();
            fs::write(&output, b"keep object").unwrap();
            assert!(Compiler::compile(input.to_str().unwrap(), output.to_str().unwrap()).is_err());
            assert_eq!(fs::read(&output).unwrap(), b"keep object");
        }
    }

    #[test]
    fn closed_logical_failed_handler_is_not_retried_or_cleared_twice() {
        let program = parse_file(include_str!("../tests/fixtures/known-logical/G02.clp")).unwrap();
        assert_eq!(closed_char::messages(&program).unwrap(), ["BEFORE"]);
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "logical-handler-failure");
        generator.generate_program(&program).unwrap();
        generator.module.verify().unwrap();
        let ir = generator.module.print_to_string().to_string();
        assert_eq!(ir.matches("call void @l400_set_status_cpf").count(), 2);
        assert_eq!(ir.matches("call void @l400_clear_status").count(), 1);
        assert!(!ir.contains("BAD_"));
    }

    #[test]
    fn closed_logical_raw_predicates_keep_the_existing_token_bound() {
        for leaves in [64, 65] {
            let mut program = parse_file("PGM\nIF COND(1 *EQ 1) THEN(RETURN)\nENDPGM\n").unwrap();
            let mut raw = Vec::new();
            for index in 0..leaves {
                if index > 0 {
                    raw.push(Value::Keyword("*AND".into()));
                }
                raw.extend([
                    Value::Identifier("1".into()),
                    Value::Keyword("*EQ".into()),
                    Value::Identifier("1".into()),
                ]);
            }
            let value = Value::List(raw);
            let condition = crate::conditions::parse(&value).unwrap();
            let command = program
                .commands
                .iter_mut()
                .find(|c| c.name == "IF")
                .unwrap();
            *command
                .parameters
                .iter_mut()
                .find(|p| matches!(p, Parameter::Named(n, _) if n == "COND"))
                .unwrap() = Parameter::Named("COND".into(), value);
            if let Statement::If { condition: c, .. } = &mut program.statements[1] {
                *c = condition;
            }
            let context = Context::create();
            let generator = CodeGenerator::new(&context, "raw-logical-bound");
            if leaves == 64 {
                generator.generate_program(&program).unwrap();
                generator.module.verify().unwrap();
            } else {
                assert!(
                    generator
                        .generate_program(&program)
                        .unwrap_err()
                        .contains("256")
                );
                assert!(generator.module.get_first_function().is_none());
            }
        }
    }

    #[test]
    fn closed_logical_views_must_match_and_parser_bounds_stay_unchanged() {
        let mut program =
            parse_file("PGM\nIF COND(1 *EQ 1 *AND 2 *GT 1) THEN(RETURN)\nENDPGM\n").unwrap();
        if let Statement::If { condition, .. } = &mut program.statements[1] {
            *condition = crate::conditions::parse(&Value::List(vec![
                Value::Identifier("0".into()),
                Value::Keyword("*EQ".into()),
                Value::Identifier("1".into()),
            ]))
            .unwrap();
        }
        let context = Context::create();
        let generator = CodeGenerator::new(&context, "logical-view-mismatch");
        assert!(generator.generate_program(&program).is_err());
        assert!(generator.module.get_first_function().is_none());
        for condition in [
            format!("{}1 *EQ 1", "*NOT ".repeat(33)),
            vec!["1 *EQ 1"; 65].join(" *AND "),
        ] {
            assert!(
                parse_file(&format!("PGM\nIF COND({condition}) THEN(RETURN)\nENDPGM\n")).is_err()
            );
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
