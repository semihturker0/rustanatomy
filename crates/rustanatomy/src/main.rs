//! rustanatomy: 3D anatomi atlası.
//! Bevy ve bevy_egui eklenince bu dosya uygulama kurulumuna dönüşecek (bkz. ../README.md).

use anatomy_core::{Lang, System};

fn main() {
    println!("rustanatomy taslak");
    println!(
        "diller: {}",
        Lang::ALL.map(|l| l.code()).join(", ")
    );
    println!("açılışta yüklenecek: assets/models/{}.glb", System::Skeletal.file_stem());
}
