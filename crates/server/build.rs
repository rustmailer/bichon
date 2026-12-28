use std::path::Path;

fn main() {
    if cfg!(target_os = "windows") {
        println!("cargo:rustc-link-lib=Rstrtmgr");
    }

    // The commit hash comes from the release workflow (GIT_HASH); a local
    // build without it reports `unknown`.
    println!("cargo:rerun-if-env-changed=GIT_HASH");
    let git_hash = std::env::var("GIT_HASH").unwrap_or_else(|_| "unknown".to_string());
    println!("cargo:rustc-env=GIT_HASH={}", git_hash.trim());

    // The web frontend is built before cargo (in CI and locally):
    // `cd web && pnpm install && pnpm run build`.
    if std::env::var_os("CARGO_FEATURE_EMBED_WEB").is_some() {
        let dist = Path::new("../../web/dist");
        println!("cargo:rerun-if-changed={}", dist.display());
        assert!(
            dist.join("index.html").exists(),
            "web/dist/index.html is missing: run `pnpm install && pnpm run build` in web/ first"
        );
    }
}
