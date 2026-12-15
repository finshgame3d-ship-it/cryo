fn main() {
    // Clé KLIPY (recherche de GIF), la même pour tous les utilisateurs de cette
    // version. Elle n'est jamais dans le dépôt git : fichier `cle-klipy.txt` à
    // la racine du projet (ignoré par git) ou variable d'environnement.
    println!("cargo:rerun-if-env-changed=CRYO_CLE_KLIPY");
    let fichier = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cle-klipy.txt");
    println!("cargo:rerun-if-changed={}", fichier.display());
    let cle = std::env::var("CRYO_CLE_KLIPY").ok()
        .or_else(|| std::fs::read_to_string(&fichier).ok())
        .map(|c| c.trim().to_string())
        .unwrap_or_default();
    println!("cargo:rustc-env=CRYO_CLE_KLIPY={cle}");

    #[cfg(feature = "interface")]
    {
        let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
        slint_build::compile_with_config("ui/app.slint", config).expect("interface Slint");
    }
}
