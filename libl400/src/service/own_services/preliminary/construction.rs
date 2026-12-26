use super::*;
#[derive(Clone)]
pub struct Prepared {
    pub(super) step: catalog::Pin,
    pub(super) c: build::Config,
    pub(super) rpg: build::rpg::Config,
    pub(super) cobol: build::cobol::Config,
}
impl Prepared {
    /// Trusted host metadata capture with existing read authorities. The exact
    /// STEP declaration must already be cataloged; no arbitrary OBJID/hash input.
    pub fn capture(root: &Path, identity: &L400Identity) -> Result<Self, Error> {
        let step = catalog::Pin::capture(root, identity, STEP, &step_artifact()?)?;
        let import = Import {
            alias: "STEP".into(),
            service: STEP.into(),
            object_id: step.object_id.clone(),
            artifact_sha256: crate::spool::digest(&step.artifact),
            export: step_export(),
        };
        let profile = resources::profile(vec![import]);
        let exports = root_exports();
        let c = build::Config {
            config_version: 1,
            language: "c".into(),
            descriptor: resources::descriptor(
                "PRELIMC".into(),
                "linux400-preliminary-v1".into(),
                exports.clone(),
            ),
            profile: profile.clone(),
            requirements: requirements(),
            state: compiler::image::Plan {
                state_bytes: 4,
                state_alignment: 4,
            },
        };
        let rpg = build::rpg::Config {
            config_version: 1,
            language: "rpg".into(),
            descriptor: resources::descriptor(
                "PRELIMRPG".into(),
                "linux400-preliminary-v1".into(),
                exports.clone(),
            ),
            profile: profile.clone(),
            requirements: requirements(),
        };
        let mut field = vec![b' '; 44];
        field[5] = b'A';
        field[18..23].copy_from_slice(b"COUNT");
        field[29..34].copy_from_slice(b"    5");
        field[34] = b'S';
        field[35..37].copy_from_slice(b" 0");
        field[37] = b'O';
        field[38..41].copy_from_slice(b"  1");
        field[41..44].copy_from_slice(b"  1");
        let cobol = build::cobol::Config {
            config_version: 1,
            language: "cobol".into(),
            descriptor: resources::descriptor(
                "PRELIMCOBOL".into(),
                "linux400-preliminary-v1".into(),
                exports,
            ),
            profile,
            requirements: requirements(),
            bindings: compiler::CobolBindings {
                state_source: format!(
                    "     A          R STATE\n{}\n",
                    String::from_utf8(field).map_err(|_| Error::Unavailable)?
                ),
                state_format: "STATE".into(),
                state_prefix: "SSTATE".into(),
                initial: [("COUNT".into(), "0".into())].into(),
                exports: vec![
                    compiler::CobolExport {
                        name: "RUN".into(),
                        prefix: "CRUN".into(),
                        module: "LP1RUN".into(),
                    },
                    compiler::CobolExport {
                        name: "COUNT".into(),
                        prefix: "CCOUNT".into(),
                        module: "LP1COUNT".into(),
                    },
                ],
            },
            imports: vec![build::cobol::ImportBinding {
                alias: "STEP".into(),
                prefix: "ISTEP".into(),
            }],
        };
        c.bytes()?;
        rpg.bytes()?;
        cobol.bytes()?;
        Ok(Self {
            step,
            c,
            rpg,
            cobol,
        })
    }
    pub fn c(&self) -> &build::Config {
        &self.c
    }
    pub fn rpg(&self) -> &build::rpg::Config {
        &self.rpg
    }
    pub fn cobol(&self) -> &build::cobol::Config {
        &self.cobol
    }
    /// Own fixed sources, existing producers and supplied existing tools. All
    /// temporary staging is exclusive and removed normally; no native execution.
    pub fn compile(
        &self,
        workspace: &Path,
        tools: &build::tool::Tools<'_>,
    ) -> Result<Built, Error> {
        self.step.verify()?;
        let private = tempfile::Builder::new()
            .prefix("preliminary-build-")
            .tempdir_in(workspace)?;
        let mut images = vec![];
        for (language, config, source) in [
            (
                "c",
                build::tool::Config::C(Box::new(self.c.clone())),
                C_SOURCE,
            ),
            (
                "rpg",
                build::tool::Config::Rpg(Box::new(self.rpg.clone())),
                RPG_SOURCE,
            ),
            (
                "cobol",
                build::tool::Config::Cobol(Box::new(self.cobol.clone())),
                COBOL_SOURCE,
            ),
        ] {
            let dir = private.path().join(language);
            std::fs::create_dir(&dir)?;
            let input = dir.join("own-source");
            std::fs::write(&input, source)?;
            let compile = dir.join("compile");
            let image = dir.join("image");
            std::fs::create_dir(&compile)?;
            std::fs::create_dir(&image)?;
            let phase = build::tool::Tools {
                includes: &[],
                native: if language == "rpg" {
                    tools
                        .native
                        .as_ref()
                        .map(|t| compiler::image::RpgImageTools {
                            rustc: t.rustc,
                            frontend: t.frontend,
                            dependencies: t.dependencies,
                            frontend_sha256: t.frontend_sha256,
                        })
                } else {
                    None
                },
                cobc: if language == "cobol" {
                    tools.cobc
                } else {
                    None
                },
            };
            let package = config.compile(&input, &compile, &phase)?;
            let image_phase = build::tool::Tools {
                includes: &[],
                native: phase.native,
                cobc: None,
            };
            let bytes = config.build_image(&package, &image, &image_phase)?;
            config.inspect_image(&bytes)?;
            images.push(bytes);
        }
        self.step.verify()?;
        Ok(Built {
            prepared: self.clone(),
            c: build::native_image::Bundle::decode(&images[0])?,
            rpg: build::rpg::image::Bundle::decode(&images[1])?,
            cobol: build::cobol::Bundle::decode(&images[2])?,
        })
    }
}
pub struct Built {
    pub(super) prepared: Prepared,
    pub(super) c: build::native_image::Bundle,
    pub(super) rpg: build::rpg::image::Bundle,
    pub(super) cobol: build::cobol::Bundle,
}
impl Built {
    pub fn prepared(&self) -> &Prepared {
        &self.prepared
    }
    pub fn c(&self) -> &build::native_image::Bundle {
        &self.c
    }
    pub fn rpg(&self) -> &build::rpg::image::Bundle {
        &self.rpg
    }
    pub fn cobol(&self) -> &build::cobol::Bundle {
        &self.cobol
    }
    pub fn report(&self) -> serde_json::Value {
        serde_json::json!({"candidate":"linux400-preliminary-v1","native_abi":3,"step_reference":STEP,"step_object_id":self.prepared.step.object_id,"step_sha256":crate::spool::digest(&self.prepared.step.artifact),"sources":{"c":crate::spool::digest(C_SOURCE.as_bytes()),"rpg":crate::spool::digest(RPG_SOURCE.as_bytes()),"cobol":crate::spool::digest(COBOL_SOURCE.as_bytes())},"c_receipt":self.c.receipt(),"rpg_receipt":self.rpg.receipt(),"cobol_receipt":self.cobol.receipt(),"pins_hardcoded":false,"pins_captured_from_catalog":true,"installed_namespace_verified":false,"image_loaded":false,"native_review_issued":false,"admitted":false,"runtime_activated":false,"cobol_declaration":"requires the exact live Runtime generation; not simulated"})
    }
}
