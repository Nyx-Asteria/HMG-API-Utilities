fn main() {
    // Temporary original lightning icon, generated as an ICO for Windows resources.
    let mut ico = vec![0,0,1,0,1,0,32,32,0,0,1,0,32,0];
    ico.extend_from_slice(&4264u32.to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    for n in [40i32,32,64] { ico.extend_from_slice(&n.to_le_bytes()); }
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    for n in [0u32,4096,0,0,0,0] { ico.extend_from_slice(&n.to_le_bytes()); }
    for y in (0..32).rev() {
        for x in 0..32 {
            let bolt = (y >= 4 && y < 17 && x >= 17-y/2 && x <= 23-y/3)
                || (y >= 14 && y < 28 && x >= 9+(y-14)/3 && x <= 22-(y-14)/2);
            ico.extend_from_slice(if bolt { &[240,190,120,255] } else { &[35,28,25,255] });
        }
    }
    ico.extend_from_slice(&[0;128]);
    std::fs::create_dir_all("icons").expect("icon directory");
    std::fs::write("icons/icon.ico", ico).expect("icon file");
    tauri_build::build()
}
