//! Les morceaux du monde (les « chunks ») : 32 × 32 × 32 blocs, générés depuis un `Univers`, et leur maillage (les faces visibles
//! seulement, fusionnées en grands rectangles : la fusion gloutonne). Sans Bevy : le jeu transforme un `Maillage` en `Mesh`.
//!
//! Un morceau garde ses blocs avec une bordure d'un bloc de chaque côté (34³) : le maillage sait si la face du bord est visible sans
//! attendre ses voisins, et un morceau se maille seul, dans un fil à part.

use crate::univers::{Bloc, Univers};

/// le côté d'un morceau, en blocs
pub const TAILLE: i64 = 32;
const T: usize = TAILLE as usize;
/// le côté avec la bordure
const P: usize = T + 2;

/// la clé du morceau qui contient le bloc (x, y, z)
pub fn cle_de(x: i64, y: i64, z: i64) -> [i64; 3] { [x.div_euclid(TAILLE), y.div_euclid(TAILLE), z.div_euclid(TAILLE)] }

pub struct Morceau {
    pub cle: [i64; 3],
    /// les blocs, bordure comprise (34³, x d'abord, puis y, puis z) ; None : tout est vide
    blocs: Option<Box<[u8]>>,
}

fn index(x: i64, y: i64, z: i64) -> usize { ((x + 1) as usize) + ((y + 1) as usize) * P + ((z + 1) as usize) * P * P }

impl Morceau {
    /// le coin du morceau (son bloc de plus petites coordonnées), dans le monde
    pub fn coin(&self) -> [i64; 3] { [self.cle[0] * TAILLE, self.cle[1] * TAILLE, self.cle[2] * TAILLE] }

    pub fn vide(&self) -> bool { self.blocs.is_none() }

    /// un morceau depuis une fonction du monde (x, y, z) → bloc ; `colonne` reçoit (x, z) une fois par colonne
    pub fn depuis_fn<C>(cle: [i64; 3], colonne: impl Fn(i64, i64) -> C, bloc: impl Fn(&C, i64, i64, i64) -> Bloc, plage_y: (i64, i64)) -> Morceau {
        let coin = [cle[0] * TAILLE, cle[1] * TAILLE, cle[2] * TAILLE];
        let (bas, haut) = plage_y;
        if coin[1] - 1 > haut || coin[1] + TAILLE < bas { return Morceau { cle, blocs: None }; }
        let mut v = vec![0u8; P * P * P];
        let mut quelque = false;
        for lz in -1..=TAILLE {
            for lx in -1..=TAILLE {
                let (x, z) = (coin[0] + lx, coin[2] + lz);
                let col = colonne(x, z);
                for ly in -1..=TAILLE {
                    let y = coin[1] + ly;
                    if y > haut || y < bas { continue; }
                    let b = bloc(&col, x, y, z);
                    if b != Bloc::Vide { v[index(lx, ly, lz)] = b as u8; quelque = true; }
                }
            }
        }
        Morceau { cle, blocs: if quelque { Some(v.into_boxed_slice()) } else { None } }
    }

    /// le morceau `cle` de l'univers `u`
    pub fn generer(u: &Univers, cle: [i64; 3]) -> Morceau {
        Morceau::depuis_fn(cle, |x, z| u.colonne(x, z), |c, x, y, z| u.bloc_colonne(c, x, y, z), u.plage_y())
    }

    /// le bloc en coordonnées locales (-1 à 32 : la bordure comprise)
    pub fn bloc_local(&self, x: i64, y: i64, z: i64) -> Bloc {
        if !(-1..=TAILLE).contains(&x) || !(-1..=TAILLE).contains(&y) || !(-1..=TAILLE).contains(&z) { return Bloc::Vide; }
        match &self.blocs { Some(v) => Bloc::depuis_u8(v[index(x, y, z)]), None => Bloc::Vide }
    }

    /// le bloc en coordonnées du monde (s'il est dans ce morceau)
    pub fn bloc(&self, x: i64, y: i64, z: i64) -> Bloc {
        let c = self.coin();
        self.bloc_local(x - c[0], y - c[1], z - c[2])
    }

    /// le maillage : les faces visibles seulement, fusionnées (fusion gloutonne), en deux parts : l'opaque et le translucide
    pub fn mailler(&self) -> Maillages {
        let mut m = Maillages::default();
        if self.blocs.is_none() { return m; }
        let mut op = Maillage::default();
        let mut tr = Maillage::default();
        let mut masque = vec![0u8; T * T];
        for d in 0..3usize {
            let (du, dv) = ((d + 1) % 3, (d + 2) % 3);
            for s in [1i64, -1] {
                for i in 0..TAILLE {
                    /* le masque de la tranche i : le bloc dont la face (d, s) se voit, sinon 0 */
                    for b in 0..TAILLE {
                        for a in 0..TAILLE {
                            let mut p = [0i64; 3];
                            p[d] = i; p[du] = a; p[dv] = b;
                            let ici = self.bloc_local(p[0], p[1], p[2]);
                            let mut q = p;
                            q[d] += s;
                            let la = self.bloc_local(q[0], q[1], q[2]);
                            let voit = if ici.opaque() { !la.opaque() } else if ici.translucide() { la == Bloc::Vide } else { false };
                            masque[(b as usize) * T + a as usize] = if voit { ici as u8 } else { 0 };
                        }
                    }
                    /* la fusion gloutonne : le plus long rectangle d'un même bloc, ligne après ligne */
                    for b in 0..T {
                        let mut a = 0;
                        while a < T {
                            let k = masque[b * T + a];
                            if k == 0 { a += 1; continue; }
                            let mut w = 1;
                            while a + w < T && masque[b * T + a + w] == k { w += 1; }
                            let mut h = 1;
                            'lignes: while b + h < T {
                                for x in 0..w { if masque[(b + h) * T + a + x] != k { break 'lignes; } }
                                h += 1;
                            }
                            for y in 0..h { for x in 0..w { masque[(b + y) * T + a + x] = 0; } }
                            let bloc = Bloc::depuis_u8(k);
                            let cible = if bloc.translucide() { &mut tr } else { &mut op };
                            cible.quad(d, s, i, a, b, w, h, bloc);
                            a += w;
                        }
                    }
                }
            }
        }
        if !op.indices.is_empty() { m.opaque = Some(op); }
        if !tr.indices.is_empty() { m.translucide = Some(tr); }
        m
    }
}

/// un maillage sans Bevy : positions (locales au morceau, 0 à 32), normales, uv (en blocs : la texture se répète à chaque bloc),
/// couleurs (la teinte du bloc × l'ombre de la face), triangles
#[derive(Default, Clone, Debug)]
pub struct Maillage {
    pub positions: Vec<[f32; 3]>,
    pub normales: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub couleurs: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

#[derive(Default, Clone, Debug)]
pub struct Maillages {
    pub opaque: Option<Maillage>,
    pub translucide: Option<Maillage>,
}

/// l'ombre d'une face (comme Minecraft : le dessus clair, le dessous sombre), pour lire le relief sans lumière
fn ombre(d: usize, s: i64) -> f32 {
    match (d, s > 0) { (1, true) => 1.0, (1, false) => 0.5, (0, _) => 0.8, _ => 0.66 }
}

impl Maillage {
    pub fn quads(&self) -> usize { self.indices.len() / 6 }

    #[allow(clippy::too_many_arguments)]
    fn quad(&mut self, d: usize, s: i64, i: i64, a: usize, b: usize, w: usize, h: usize, bloc: Bloc) {
        let (du, dv) = ((d + 1) % 3, (d + 2) % 3);
        let plan = (i + if s > 0 { 1 } else { 0 }) as f32;
        let base = self.positions.len() as u32;
        for (ua, vb) in [(a, b), (a + w, b), (a + w, b + h), (a, b + h)] {
            let mut p = [0f32; 3];
            p[d] = plan; p[du] = ua as f32; p[dv] = vb as f32;
            self.positions.push(p);
            let mut n = [0f32; 3];
            n[d] = s as f32;
            self.normales.push(n);
            self.uvs.push([(ua - a) as f32, (vb - b) as f32]);
            let t = bloc.teinte();
            let o = ombre(d, s);
            self.couleurs.push([t[0] * o, t[1] * o, t[2] * o, t[3]]);
        }
        /* les sommets tournent dans le sens direct vu de dehors (e_u × e_v = e_d) ; à l'envers pour la face de dessous */
        let tri: [u32; 6] = if s > 0 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
        self.indices.extend(tri.iter().map(|k| base + k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fait(f: impl Fn(i64, i64, i64) -> Bloc) -> Morceau {
        Morceau::depuis_fn([0, 0, 0], |_, _| (), |_, x, y, z| f(x, y, z), (i64::MIN, i64::MAX))
    }

    #[test]
    fn un_bloc_seul_six_faces() {
        let m = fait(|x, y, z| if (x, y, z) == (3, 4, 5) { Bloc::Roche } else { Bloc::Vide });
        let mm = m.mailler();
        assert_eq!(mm.opaque.as_ref().unwrap().quads(), 6);
        assert!(mm.translucide.is_none());
    }

    #[test]
    fn une_barre_se_fusionne() {
        let m = fait(|x, y, z| if y == 0 && z == 0 && (0..10).contains(&x) { Bloc::Herbe } else { Bloc::Vide });
        assert_eq!(m.mailler().opaque.unwrap().quads(), 6);
        /* deux blocs différents côte à côte : pas de fusion entre eux, pas de face entre eux */
        let m = fait(|x, y, z| if y == 0 && z == 0 && x == 0 { Bloc::Herbe } else if y == 0 && z == 0 && x == 1 { Bloc::Roche } else { Bloc::Vide });
        assert_eq!(m.mailler().opaque.unwrap().quads(), 10);
    }

    #[test]
    fn plein_sans_face_et_sol_plat_un_seul_dessus() {
        let m = fait(|_, _, _| Bloc::Roche);
        assert!(m.mailler().opaque.is_none(), "un morceau plein entouré de plein : rien à voir");
        /* un sol plat à y = 10 qui continue chez les voisins : un seul grand rectangle dessus */
        let m = fait(|_, y, _| if y <= 10 { Bloc::Roche } else { Bloc::Vide });
        let o = m.mailler().opaque.unwrap();
        assert_eq!(o.quads(), 1);
        assert_eq!(o.normales[0], [0.0, 1.0, 0.0]);
        assert_eq!(o.uvs[2], [32.0, 32.0]);
    }

    #[test]
    fn l_eau_a_part() {
        let m = fait(|_, y, _| if y < 5 { Bloc::Roche } else if y < 8 { Bloc::Eau } else { Bloc::Vide });
        let mm = m.mailler();
        assert_eq!(mm.translucide.unwrap().quads(), 1, "la surface de l'eau");
        assert_eq!(mm.opaque.unwrap().quads(), 1, "le fond se voit à travers l'eau");
    }

    #[test]
    fn les_triangles_regardent_dehors() {
        let m = fait(|x, y, z| if (x, y, z) == (0, 0, 0) { Bloc::Roche } else { Bloc::Vide });
        let o = m.mailler().opaque.unwrap();
        for t in o.indices.chunks(3) {
            let p = |k: u32| o.positions[k as usize];
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let attendu = o.normales[t[0] as usize];
            let dot = n[0] * attendu[0] + n[1] * attendu[1] + n[2] * attendu[2];
            assert!(dot > 0.0, "triangle {:?} : normale {:?}, attendue {:?}", t, n, attendu);
        }
    }

    #[test]
    fn generer_est_deterministe_et_colle_a_l_univers() {
        let u = Univers::nous();
        let [x, y, z] = u.point_de_depart();
        let cle = cle_de(x.floor() as i64, y.floor() as i64 - 1, z.floor() as i64);
        let (a, b) = (Morceau::generer(&u, cle), Morceau::generer(&u, cle));
        assert!(!a.vide());
        let c = a.coin();
        for k in 0..2000i64 {
            let (lx, ly, lz) = (k % 34 - 1, (k / 34) % 34 - 1, (k * 7) % 34 - 1);
            assert_eq!(a.bloc_local(lx, ly, lz), b.bloc_local(lx, ly, lz));
            assert_eq!(a.bloc_local(lx, ly, lz), u.bloc(c[0] + lx, c[1] + ly, c[2] + lz));
        }
        assert!(a.mailler().opaque.is_some());
        assert_eq!(cle_de(-1, 0, 31), [-1, 0, 0]);
        assert_eq!(cle_de(32, -33, 0), [1, -2, 0]);
    }
}
