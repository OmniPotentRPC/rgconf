// Copyright 2023--present rgconf developers

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(feature = "capnp-wire")]
    {
        use std::env;
        use std::fmt::Write;
        use std::path::PathBuf;

        println!("cargo:rerun-if-changed=schema");
        let mut schemas = Vec::new();
        for entry in std::fs::read_dir("schema")? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "capnp") {
                schemas.push(path);
            }
        }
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
        let mut modules = String::new();
        for path in &schemas {
            let stem = path
                .file_stem()
                .and_then(|name| name.to_str())
                .ok_or("schema name must be UTF-8")?
                .replace('-', "_");
            if !stem.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
                || !stem.bytes().all(|c| c == b'_' || c.is_ascii_alphanumeric())
            {
                return Err(format!("invalid schema module name: {}", path.display()).into());
            }
            cmd.file(path);
            writeln!(
                modules,
                "#[allow(dead_code, unused_imports, unused_parens, clippy::all)]\n\
                 pub mod {stem}_capnp {{ include!(\"{stem}_capnp.rs\"); }}"
            )?;
        }
        cmd.run()?;
        let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?);
        std::fs::write(out.join("schema_modules.rs"), modules)?;
    }
    Ok(())
}
