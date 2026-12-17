// Copyright 2023--present rgconf developers

fn main() {
    #[cfg(feature = "capnp-wire")]
    {
        use std::env;
        use std::path::PathBuf;

        let schemas = [
            "schema/common.capnp",
            "schema/convergence.capnp",
            "schema/optimizer.capnp",
            "schema/refine.capnp",
            "schema/band.capnp",
            "schema/minmode.capnp",
            "schema/surrogate.capnp",
            "schema/potential.capnp",
            "schema/dynamics.capnp",
            "schema/rate.capnp",
            "schema/provenance.capnp",
            "schema/eon.capnp",
            "schema/rgconf.capnp",
            "schema/gpridge.capnp",
            "schema/descriptor.capnp",
        ];
        for s in &schemas {
            println!("cargo:rerun-if-changed={s}");
        }

        if env::var_os("CAPNP").is_none() {
            let mut entries: Vec<PathBuf> = env::var_os("PATH")
                .map(|p| env::split_paths(&p).collect())
                .unwrap_or_default();
            if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
                for rel in [".pixi/bin", ".local/bin"] {
                    let dir = home.join(rel);
                    if dir.join("capnp").is_file() && !entries.contains(&dir) {
                        entries.push(dir);
                    }
                }
            }
            if let Ok(joined) = env::join_paths(&entries) {
                env::set_var("PATH", joined);
            }
        }

        let mut cmd = capnpc::CompilerCommand::new();
        cmd.src_prefix("schema").import_path("schema");
        for s in &schemas {
            cmd.file(s);
        }
        cmd.run()
            .expect("capnpc failed to compile rgconf Cap'n Proto schemas");
    }
}
