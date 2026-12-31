//! Pencere açmadan ekran görüntüsü (yalnız masaüstü derlemesi). Görsel değişiklikleri geliştirme
//! sunucusunda (ekran/GPU yok, yazılımsal Vulkan ile) denetlemek için.
//!
//! Kullanım:
//! ```text
//! rustanatomy --snapshot out.png [--layers skeletal,integumentary] [--female] [--yaw 0.6]
//!             [--pitch 0.1] [--select FMA24474] [--mode normal|isolate|xray] [--shadows] [--skin-xray]
//!             [--size 900x1200] [--focus FMA54241] [--no-hair] [--pubic-hair]
//! ```
//! `--focus` parçayı seçmeden (vurgusuz) çerçeveler. İstenen katmanlar yüklenip birkaç kare çizildikten sonra PNG kaydedilir ve program kapanır.
//! egui paneli çizilmez (yalnız 3B sahne).

use crate::camera::OrbitCamera;
use crate::data::Parts;
use crate::hair::{Hair, HairView};
use crate::layers::{LayerState, Layers};
use crate::picking::{Selection, SkinXRay, ViewMode};
use crate::Shadows;
use anatomy_core::{Body, System};
use bevy::app::AppExit;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::render::view::screenshot::{save_to_disk, Screenshot, ScreenshotCaptured};
use std::path::PathBuf;

#[derive(Resource, Clone)]
pub struct SnapshotArgs {
    pub out: PathBuf,
    pub layers: Vec<System>,
    pub female: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub select: Option<String>,
    pub focus: Option<String>,
    pub hair: HairView,
    pub mode: ViewMode,
    pub shadows: bool,
    pub skin_xray: bool,
    pub width: u32,
    pub height: u32,
}

/// Komut satırında `--snapshot` varsa ayarları döndürür; hatalı argümanda açıklamayla çıkar.
pub fn parse() -> Option<SnapshotArgs> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let i = args.iter().position(|a| a == "--snapshot")?;
    let mut s = SnapshotArgs {
        out: PathBuf::from(
            args.get(i + 1)
                .cloned()
                .unwrap_or_else(|| fail("--snapshot <dosya.png>")),
        ),
        layers: vec![System::Skeletal],
        female: false,
        yaw: 0.0,
        pitch: 0.0,
        select: None,
        focus: None,
        hair: HairView::default(),
        mode: ViewMode::Normal,
        shadows: false,
        skin_xray: false,
        width: 900,
        height: 1200,
    };
    let mut it = args.iter().skip(i + 2);
    while let Some(a) = it.next() {
        let mut val = || {
            it.next()
                .cloned()
                .unwrap_or_else(|| fail(&format!("{a} için değer yok")))
        };
        match a.as_str() {
            "--layers" => {
                s.layers = val()
                    .split(',')
                    .map(|x| {
                        System::from_stem(x)
                            .unwrap_or_else(|| fail(&format!("bilinmeyen sistem: {x}")))
                    })
                    .collect()
            }
            "--female" => s.female = true,
            "--shadows" => s.shadows = true,
            "--skin-xray" => s.skin_xray = true,
            "--yaw" => s.yaw = val().parse().unwrap_or_else(|_| fail("--yaw sayı")),
            "--pitch" => s.pitch = val().parse().unwrap_or_else(|_| fail("--pitch sayı")),
            "--no-hair" => s.hair.set(Hair::Head, false),
            "--pubic-hair" => s.hair.set(Hair::Pubic, true),
            "--focus" => s.focus = Some(val()),
            "--select" => s.select = Some(val()),
            "--mode" => {
                s.mode = match val().as_str() {
                    "normal" => ViewMode::Normal,
                    "isolate" => ViewMode::Isolate,
                    "xray" => ViewMode::XRay,
                    m => fail(&format!("bilinmeyen mod: {m}")),
                }
            }
            "--size" => {
                let v = val();
                let (w, h) = v.split_once('x').unwrap_or_else(|| fail("--size GxY"));
                s.width = w.parse().unwrap_or_else(|_| fail("--size GxY"));
                s.height = h.parse().unwrap_or_else(|_| fail("--size GxY"));
            }
            other => fail(&format!("bilinmeyen argüman: {other}")),
        }
    }
    Some(s)
}

fn fail(msg: &str) -> ! {
    eprintln!("snapshot: {msg}");
    std::process::exit(2);
}

/// Resim hedefi: kamera buraya çizer, ekran görüntüsü buradan alınır.
pub fn target(images: &mut Assets<Image>, args: &SnapshotArgs) -> (RenderTarget, Handle<Image>) {
    let mut img =
        Image::new_target_texture(args.width, args.height, TextureFormat::Rgba8UnormSrgb, None);
    img.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let handle = images.add(img);
    (RenderTarget::Image(handle.clone().into()), handle)
}

#[derive(Resource)]
pub struct SnapshotImage(pub Handle<Image>);

#[derive(Resource, Default)]
struct Progress {
    configured: bool,
    ready_frames: u32,
    shot_requested: bool,
    saved_frames: Option<u32>,
    total_frames: u32,
}

/// Hazır olduktan sonra çizilecek kare sayısı (materyaller, görünürlük, gölge yerleşsin).
const SETTLE_FRAMES: u32 = 90; // yazılımsal sürücüde ilk karelerde çizim hattı henüz derlenmemiş olabiliyor (boş görüntü)
/// Bu kadar karede hazır olmazsa hata ile çık.
const TIMEOUT_FRAMES: u32 = 6000;

pub struct SnapshotPlugin;

impl Plugin for SnapshotPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Progress>()
            .add_systems(Update, drive)
            .add_observer(on_captured);
    }
}

#[allow(clippy::too_many_arguments)]
fn drive(
    mut commands: Commands,
    args: Res<SnapshotArgs>,
    image: Res<SnapshotImage>,
    parts: Res<Parts>,
    assets: Res<AssetServer>,
    mut layers: ResMut<Layers>,
    mut selection: ResMut<Selection>,
    mut mode: ResMut<ViewMode>,
    mut shadows: ResMut<Shadows>,
    mut skin: ResMut<SkinXRay>,
    mut hair: ResMut<HairView>,
    mut cams: Query<&mut OrbitCamera>,
    mut progress: ResMut<Progress>,
    mut exit: MessageWriter<AppExit>,
) {
    progress.total_frames += 1;
    if progress.total_frames > TIMEOUT_FRAMES {
        error!("snapshot: zaman aşımı (katmanlar yüklenmedi)");
        exit.write(AppExit::error());
        return;
    }
    if parts.is_empty() {
        return; // parts.json henüz yüklenmedi
    }
    if !progress.configured {
        progress.configured = true;
        // --layers seçilen bedene uygulanır (--female ile kadın).
        layers.set_body(if args.female {
            Body::Female
        } else {
            Body::Male
        });
        for s in System::ALL {
            layers.set(s, args.layers.contains(&s));
        }
        selection.0 = args.select.clone();
        *mode = args.mode;
        shadows.0 = args.shadows;
        skin.0 = args.skin_xray;
        *hair = args.hair;
        if let Ok(mut cam) = cams.single_mut() {
            let focus = args
                .focus
                .as_ref()
                .or(args.select.as_ref())
                .and_then(|f| parts.get(f))
                .map(|p| (Vec3::from(p.min), Vec3::from(p.max)));
            let female_box = parts.bounds(Body::Female);
            match (focus, args.female, female_box) {
                (Some((a, b)), _, _) => cam.focus(a, b),
                (None, true, Some((a, b))) => cam.show_body(a, b),
                _ => {}
            }
            cam.yaw = args.yaw;
            cam.pitch = args.pitch;
        }
        return;
    }
    let all_ready = System::ALL
        .iter()
        .filter(|s| layers.is_visible(**s))
        .all(|s| layers.state(*s, &assets) == LayerState::Ready);
    if !all_ready {
        return;
    }
    progress.ready_frames += 1;
    if progress.ready_frames == SETTLE_FRAMES && !progress.shot_requested {
        progress.shot_requested = true;
        commands
            .spawn(Screenshot::image(image.0.clone()))
            .observe(save_to_disk(args.out.clone()));
    }
    if let Some(n) = progress.saved_frames.as_mut() {
        *n += 1;
        if *n > 3 {
            info!("snapshot: kaydedildi {}", args.out.display());
            exit.write(AppExit::Success);
        }
    }
}

fn on_captured(_: On<ScreenshotCaptured>, mut progress: ResMut<Progress>) {
    progress.saved_frames.get_or_insert(0);
}
