// Copyright 2023--present rgconf developers

fn main() {
    #[cfg(feature = "capnp-wire")]
    {
        use std::env;
        use std::path::PathBuf;

        println!("cargo:rerun-if-changed=schema");
        let mut schemas: Vec<PathBuf> = std::fs::read_dir("schema")
            .expect("rgconf has its schemas in schema/")
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.extension().is_some_and(|ext| ext == "capnp"))
            .collect();
        schemas.sort();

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
