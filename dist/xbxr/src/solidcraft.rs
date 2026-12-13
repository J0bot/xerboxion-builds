//! ◱ L'export SolidCraft (10.12.2026). RS-7 : « on n'exporte pas un OpenSCAD : on veut utiliser SolidCraft, parce qu'on veut du Rust ; que ce
//! soit fluide, magnifique, parfait ». Ce qu'on a modélisé avec les mains (des bions, des cubions sur la grille) devient un document SolidCraft
//! (.sc) : un zip qui contient document.json (une boîte par cube : son centre, ses cotes, en paramètres) et container.json. SolidCraft le
//! reconstruit à l'ouverture, et de là : le STEP, le STL, la file d'impression.

/// un cube à exporter : son centre en mm (Z vers le haut, comme dans SolidCraft) et son côté en mm
#[derive(Clone, Copy, Debug)]
pub struct Cube { pub centre: [f32; 3], pub cote: f32 }

fn crc32(d: &[u8]) -> u32 {
    let mut t = [0u32; 256];
    for i in 0..256u32 { let mut c = i; for _ in 0..8 { c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }; } t[i as usize] = c; }
    let mut c = 0xFFFF_FFFFu32;
    for b in d { c = t[((c ^ *b as u32) & 0xFF) as usize] ^ (c >> 8); }
    c ^ 0xFFFF_FFFF
}

/// un zip sans compression (« stored ») : assez pour SolidCraft, sans dépendance
fn zip(fichiers: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut o: Vec<u8> = vec![]; let mut central: Vec<u8> = vec![];
    let le16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
    let le32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
    for (nom, data) in fichiers {
        let (crc, n, decalage) = (crc32(data), data.len() as u32, o.len() as u32);
        le32(&mut o, 0x0403_4b50); le16(&mut o, 20); le16(&mut o, 0); le16(&mut o, 0); le16(&mut o, 0); le16(&mut o, 0x21);
        le32(&mut o, crc); le32(&mut o, n); le32(&mut o, n); le16(&mut o, nom.len() as u16); le16(&mut o, 0);
        o.extend_from_slice(nom.as_bytes()); o.extend_from_slice(data);
        le32(&mut central, 0x0201_4b50); le16(&mut central, 20); le16(&mut central, 20); le16(&mut central, 0); le16(&mut central, 0); le16(&mut central, 0); le16(&mut central, 0x21);
        le32(&mut central, crc); le32(&mut central, n); le32(&mut central, n); le16(&mut central, nom.len() as u16); le16(&mut central, 0); le16(&mut central, 0);
        le16(&mut central, 0); le16(&mut central, 0); le32(&mut central, 0); le32(&mut central, decalage); central.extend_from_slice(nom.as_bytes());
    }
    let (debut, taille) = (o.len() as u32, central.len() as u32);
    o.extend_from_slice(&central);
    le32(&mut o, 0x0605_4b50); le16(&mut o, 0); le16(&mut o, 0); le16(&mut o, fichiers.len() as u16); le16(&mut o, fichiers.len() as u16);
    le32(&mut o, taille); le32(&mut o, debut); le16(&mut o, 0);
    o
}

fn mm(v: f32) -> String { if (v - v.round()).abs() < 1e-4 { format!("{} mm", v.round() as i64) } else { format!("{v:.3} mm") } }

/// le document SolidCraft : un paramètre BION (16 mm), une boîte par cube (un corps chacun), centrée sur son centre
pub fn document(nom: &str, cubes: &[Cube]) -> String {
    let mut features = vec![]; let mut id = 1u32; let mut d = 1u32;
    for (i, c) in cubes.iter().enumerate() {
        let n = (c.cote / 16.0).round().max(1.0) as i64;
        let cote = if (c.cote - n as f32 * 16.0).abs() < 1e-3 { if n == 1 { "BION".to_string() } else { format!("{n} * BION") } } else { mm(c.cote) };
        features.push(serde_json::json!({
            "body_names": [format!("cube-{}", i + 1)], "centred": true, "corner": [c.centre[0], c.centre[1], c.centre[2]],
            "height": cote, "length": cote, "width": cote, "id": id, "name": format!("cube {} ({} mm)", i + 1, c.cote.round()),
            "operation": "new_body", "param_names": [format!("d{d}"), format!("d{}", d + 1), format!("d{}", d + 2)], "suppressed": false, "type": "box" }));
        id += 1; d += 3;
    }
    serde_json::json!({
        "features": features, "format": "solidcraft/69", "name": nom, "next_component_color_index": 0, "next_id": id,
        "params": [{ "comment": "le bion : la maille de la grille (modélisé avec les mains, xbxr)", "expr": "16 mm", "model": false, "name": "BION", "unit": "mm" }],
        "units": "mm" }).to_string()
}

/// le fichier .sc entier
pub fn fichier_sc(nom: &str, cubes: &[Cube]) -> Vec<u8> {
    zip(&[("document.json", document(nom, cubes).into_bytes()), ("container.json", br#"{"format":"solidcraft-container/1"}"#.to_vec())])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn crc_connu() { assert_eq!(crc32(b"123456789"), 0xCBF4_3926); }
    #[test] fn un_document() { let d = document("t", &[Cube { centre: [0.0, 0.0, 8.0], cote: 16.0 }, Cube { centre: [24.0, 0.0, 24.0], cote: 48.0 }]);
        assert!(d.contains("\"3 * BION\"") && d.contains("solidcraft/69")); }
}
