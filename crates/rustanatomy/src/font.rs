//! Japonca font: anatomy-prep'in yazdığı `assets/fonts/ja.otf` (Noto Sans JP alt kümesi, SIL OFL 1.1;
//! lisans `assets/fonts/OFL.txt`). Varlık olarak yüklenir (web'de HTTP), gelince egui'ye yedek font olarak
//! eklenir: Latin harfler varsayılan fontla kalır, Japonca karakterler bundan gelir.

use bevy::asset::{io::Reader, AssetLoader, LoadContext};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};

#[derive(Asset, TypePath)]
struct FontFile(Vec<u8>);

#[derive(TypePath, Default)]
struct FontLoader;

impl AssetLoader for FontLoader {
    type Asset = FontFile;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &(),
        _ctx: &mut LoadContext<'_>,
    ) -> Result<FontFile, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        Ok(FontFile(bytes))
    }

    fn extensions(&self) -> &[&str] {
        &["otf"]
    }
}

/// Yüklenmekte olan font; eklenince kaldırılır.
#[derive(Resource)]
pub struct PendingFont(Handle<FontFile>);

/// Japonca font yüklendi mi (yüklenmediyse dil düğmesi Latin harfle yazılır).
#[derive(Resource, Default)]
pub struct JaFont(pub bool);

pub struct FontPlugin;

impl Plugin for FontPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<FontFile>()
            .register_asset_loader(FontLoader)
            .init_resource::<JaFont>()
            .add_systems(
                Startup,
                |mut commands: Commands, assets: Res<AssetServer>| {
                    commands.insert_resource(PendingFont(assets.load("fonts/ja.otf")));
                },
            )
            .add_systems(
                EguiPrimaryContextPass,
                install.run_if(resource_exists::<PendingFont>),
            );
    }
}

fn install(
    mut commands: Commands,
    pending: Res<PendingFont>,
    mut files: ResMut<Assets<FontFile>>,
    assets: Res<AssetServer>,
    mut contexts: EguiContexts,
    mut ja: ResMut<JaFont>,
) -> Result {
    if let Some(file) = files.remove(&pending.0) {
        let families = [egui::FontFamily::Proportional, egui::FontFamily::Monospace]
            .into_iter()
            .map(|family| egui::epaint::text::InsertFontFamily {
                family,
                priority: egui::epaint::text::FontPriority::Lowest,
            })
            .collect();
        contexts
            .ctx_mut()?
            .add_font(egui::epaint::text::FontInsert::new(
                "noto-sans-jp-subset",
                egui::FontData::from_owned(file.0),
                families,
            ));
        ja.0 = true;
        commands.remove_resource::<PendingFont>();
        info!("Japonca font yüklendi");
    } else if assets.load_state(&pending.0).is_failed() {
        warn!("fonts/ja.otf yüklenemedi; Japonca adlar kare kutu görünür");
        commands.remove_resource::<PendingFont>();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use bevy_egui::egui;

    /// anatomy-prep'in yazdığı fontla: `cargo test -p rustanatomy -- --ignored font`.
    #[test]
    #[ignore]
    fn egui_reads_subset_font() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/ja.otf");
        let bytes = std::fs::read(path).unwrap();
        let ctx = egui::Context::default();
        let id = egui::FontId::proportional(14.0);
        let text = "舌骨 日本語 だいたいこつ";
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        assert!(!ctx.fonts_mut(|f| f.has_glyphs(&id, "舌骨")));
        ctx.add_font(egui::epaint::text::FontInsert::new(
            "ja",
            egui::FontData::from_owned(bytes),
            vec![egui::epaint::text::InsertFontFamily {
                family: egui::FontFamily::Proportional,
                priority: egui::epaint::text::FontPriority::Lowest,
            }],
        ));
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        assert!(ctx.fonts_mut(|f| f.has_glyphs(&id, text)));
        // Latin harfler hâlâ varsayılan fonttan; Japonca glifin genişliği var.
        let w = ctx.fonts_mut(|f| f.glyph_width(&id, '舌'));
        assert!(w > 5.0, "genişlik {w}");
    }
}
