use std::path::{Path, PathBuf};

fn main() {
    tauri_build::build();
    copy_mpv_libs();
}

/// Copia las DLL de `src-tauri/lib/` junto al ejecutable:
/// `<target>/<profile>/` y `<target>/<profile>/lib/`.
///
/// El plugin `tauri-plugin-libmpv` busca `libmpv-wrapper.dll` en el directorio
/// del exe y en su subcarpeta `lib/`, así que cubrimos ambos casos.
fn copy_mpv_libs() {
    let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") else {
        return;
    };
    let Ok(out_dir) = std::env::var("OUT_DIR") else {
        return;
    };

    println!("cargo:rerun-if-changed=lib");

    let lib_dir = Path::new(&manifest_dir).join("lib");
    let sources: Vec<PathBuf> = std::fs::read_dir(&lib_dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| matches!(ext, "dll" | "so" | "dylib"))
                })
                .collect()
        })
        .unwrap_or_default();

    if sources.is_empty() {
        println!("cargo:warning=no hay librerias mpv en {}", lib_dir.display());
        return;
    }

    // OUT_DIR = <target>/<profile>/build/<pkg>-<hash>/out
    // Subimos hasta el directorio del perfil (debug/release).
    let profile_dir = PathBuf::from(&out_dir).ancestors().find_map(|dir| {
        dir.file_name()
            .and_then(|name| name.to_str())
            .filter(|name| matches!(*name, "debug" | "release"))
            .map(|_| dir.to_path_buf())
    });

    let Some(profile_dir) = profile_dir else {
        println!("cargo:warning=no se encontro el perfil de compilacion en {out_dir}");
        return;
    };

    for dest_dir in [profile_dir.clone(), profile_dir.join("lib")] {
        if std::fs::create_dir_all(&dest_dir).is_err() {
            continue;
        }
        for src in &sources {
            if let Some(name) = src.file_name() {
                let _ = std::fs::copy(src, dest_dir.join(name));
            }
        }
    }

    println!(
        "cargo:warning=librerias mpv copiadas a {}",
        profile_dir.display()
    );
}
