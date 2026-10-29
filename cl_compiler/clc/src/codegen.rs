// Codegen de CL utilizando Inkwell (binding LLVM de Rust)
// Solo disponible con el feature `llvm-backend`.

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
        let is_frame = |command: &Command| {
            matches!(command.name.as_str(), "PGM" | "ENDPGM") && command.parameters.is_empty()
        };
        if let Some(command) = program.commands.iter().find(|command| !is_frame(command)) {
            return Err(format!(
                "LLVM lowering is not implemented for {}; use the C backend",
                command.name
            ));
        }
        if program
            .statements
            .iter()
            .any(|statement| !matches!(statement, Statement::Command(command) if is_frame(command)))
        {
            return Err(
                "LLVM lowering is not implemented for CL statements; use the C backend".into(),
            );
        }

        let i32_type = self.context.i32_type();
        let main_type = i32_type.fn_type(&[], false);
        let main_fn = self.module.add_function("main", main_type, None);

        let basic_block = self.context.append_basic_block(main_fn, "entry");
        self.builder.position_at_end(basic_block);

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
            "SNDPGMMSG MSG('not dropped')",
            "CALL PGM(QGPL/NEVER)",
            "DCL VAR(&TEXT) TYPE(*CHAR)\nCHGVAR VAR(&TEXT) VALUE('new')",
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
        fs::write(&source, "PGM\nSNDPGMMSG MSG('not dropped')\nENDPGM\n").unwrap();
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
}
