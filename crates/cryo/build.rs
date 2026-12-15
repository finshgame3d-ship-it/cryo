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

    // Logo de Cryo dans cryo.exe (Explorateur, barre des tâches, raccourcis)
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let ico = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/cryo.ico");
        println!("cargo:rerun-if-changed={}", ico.display());
        let mut r = winresource::WindowsResource::new();
        r.set_icon(&ico.to_string_lossy())
            .set("ProductName", "Cryo")
            .set("FileDescription", "Cryo")
            .set("CompanyName", "hexa_dev")
            .set("LegalCopyright", "GPL-3.0-or-later");
        // Sans le compilateur de ressources (SDK Windows), Cryo se compile quand
        // même, simplement sans logo dans le .exe.
        if let Err(e) = r.compile() {
            println!("cargo:warning=logo non intégré à cryo.exe ({e}) : installe le SDK Windows (Visual Studio Build Tools)");
        }
    }

    #[cfg(feature = "interface")]
    {
        // Textes en français dans les .slint ; traduction anglaise dans
        // translations/en/LC_MESSAGES/cryo.po, intégrée au programme
        println!("cargo:rerun-if-changed=translations");
        let config = slint_build::CompilerConfiguration::new().with_style("fluent".into())
            .with_bundled_translations("translations")
            .with_default_translation_context(slint_build::DefaultTranslationContext::None);
        slint_build::compile_with_config("ui/app.slint", config).expect("interface Slint");
    }
}
